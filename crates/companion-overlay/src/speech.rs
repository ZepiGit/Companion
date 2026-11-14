//! The engine that speaks the jungle tracker's callouts: `speechSynthesis`
//! of the WebView page, here a [`Speaker`].
//!
//! What is said, when and in which language is decided in
//! `companion_core::overlay::callouts`; a speaker only takes an utterance and
//! queues it behind the ones still speaking, as `speechSynthesis.speak` does.
//! Nothing is cancelled. On Windows the speaker synthesizes through
//! `Windows.Media.SpeechSynthesis` and plays through
//! `Windows.Media.Playback.MediaPlayer` on a thread of its own; elsewhere
//! there is no engine.

use std::fmt;
use std::sync::Arc;

/// `speechSynthesis`.
pub trait Speaker: Send + Sync {
    /// `speechSynthesis.speak(utterance)`: `text` in the voice that suits
    /// `lang` (a BCP 47 tag), at `volume` in 0..=1. The utterance waits for
    /// the ones before it. An error is what `speak` throws; an engine that
    /// fails later reports through the sink it was built with.
    fn say(&self, text: &str, lang: &str, volume: f32) -> Result<(), String>;
}

/// A speaker that takes every utterance and says nothing: the preview and the
/// tests that do not listen. The page's state stays "ready" with it, as with
/// an engine that speaks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Silent;

impl Speaker for Silent {
    fn say(&self, _text: &str, _lang: &str, _volume: f32) -> Result<(), String> {
        Ok(())
    }
}

/// Where a speaker reports an utterance that failed after it was taken
/// (`utterance.onerror`), with the reason (`event.error`).
pub type ErrorSink = Arc<dyn Fn(String) + Send + Sync>;

/// The store's handle on its speaker.
#[derive(Clone)]
pub struct SpeakerHandle(pub Arc<dyn Speaker>);

impl fmt::Debug for SpeakerHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Speaker")
    }
}

/// The reasons an engine reports, in the words of the Web Speech API
/// (`SpeechSynthesisErrorCode`), which the card shows as they came.
pub mod reason {
    /// The engine could not make the speech.
    pub const SYNTHESIS_FAILED: &str = "synthesis-failed";
    /// The speech could not be played.
    pub const AUDIO_HARDWARE: &str = "audio-hardware";
}

/// The system's speaker: Windows speech synthesis, or `None` where the
/// system has none (the engine could not be created, or the platform is not
/// Windows). `errors` hears every utterance that fails after it was taken.
#[cfg(windows)]
pub fn system(errors: ErrorSink) -> Option<Arc<dyn Speaker>> {
    match winrt::WinRtSpeaker::start(errors) {
        Ok(speaker) => Some(Arc::new(speaker)),
        Err(error) => {
            eprintln!("speech synthesis unavailable: {error}");
            None
        }
    }
}

#[cfg(not(windows))]
pub fn system(_errors: ErrorSink) -> Option<Arc<dyn Speaker>> {
    None
}

/// What `--selftest-speech` found: the voices, the one an English callout
/// gets, and the speech it synthesized (never played).
#[derive(Clone, Debug, PartialEq)]
pub struct SelftestReport {
    pub voices: Vec<String>,
    pub voice: Option<String>,
    pub text: String,
    pub content_type: String,
    pub bytes: u64,
}

/// Synthesizes one callout to a stream and drops it unplayed.
#[cfg(windows)]
pub fn selftest() -> Result<SelftestReport, String> {
    winrt::selftest()
}

#[cfg(not(windows))]
pub fn selftest() -> Result<SelftestReport, String> {
    Err("speech selftest requires Windows".to_owned())
}

#[cfg(windows)]
mod winrt {
    use std::sync::mpsc;
    use std::time::Duration;

    use companion_core::overlay::callouts::{lang_tag, matching_voice, speech_text};
    use windows::core::{IInspectable, HSTRING};
    use windows::Foundation::TypedEventHandler;
    use windows::Globalization::ApplicationLanguages;
    use windows::Media::Core::MediaSource;
    use windows::Media::Playback::{MediaPlayer, MediaPlayerFailedEventArgs};
    use windows::Media::SpeechSynthesis::{
        SpeechSynthesisStream, SpeechSynthesizer, VoiceInformation,
    };

    use super::{reason, ErrorSink, SelftestReport, Speaker};

    /// Longer than any callout takes; a player that reports neither the end
    /// nor a failure by then has failed.
    const PLAYBACK_LIMIT: Duration = Duration::from_secs(30);

    struct Job {
        text: String,
        lang: String,
        volume: f32,
    }

    /// The queue in front of the speech thread.
    pub struct WinRtSpeaker {
        queue: mpsc::Sender<Job>,
    }

    impl WinRtSpeaker {
        /// Starts the speech thread and waits until its engine exists.
        pub fn start(errors: ErrorSink) -> Result<Self, String> {
            let (queue, jobs) = mpsc::channel::<Job>();
            let (ready, started) = mpsc::sync_channel::<Result<(), String>>(1);
            std::thread::Builder::new()
                .name("speech".to_owned())
                .spawn(move || {
                    let engine = match Engine::new() {
                        Ok(engine) => {
                            let _ = ready.send(Ok(()));
                            engine
                        }
                        Err(error) => {
                            let _ = ready.send(Err(error.message()));
                            return;
                        }
                    };
                    // One utterance after the other, in the order they came.
                    for job in jobs {
                        if let Err(reason) = engine.speak(&job) {
                            errors(reason);
                        }
                    }
                })
                .map_err(|error| error.to_string())?;
            started
                .recv()
                .map_err(|_| "the speech thread ended".to_owned())??;
            Ok(Self { queue })
        }
    }

    impl Speaker for WinRtSpeaker {
        fn say(&self, text: &str, lang: &str, volume: f32) -> Result<(), String> {
            self.queue
                .send(Job {
                    text: text.to_owned(),
                    lang: lang.to_owned(),
                    volume,
                })
                .map_err(|_| "the speech thread ended".to_owned())
        }
    }

    /// The synthesizer, the installed voices with their languages, and the
    /// player with the end of its current utterance.
    struct Engine {
        synthesizer: SpeechSynthesizer,
        voices: Vec<(VoiceInformation, String)>,
        app_locale: Option<String>,
        player: MediaPlayer,
        finished: mpsc::Receiver<Result<(), String>>,
    }

    impl Engine {
        fn new() -> windows::core::Result<Self> {
            let synthesizer = SpeechSynthesizer::new()?;
            let player = MediaPlayer::new()?;
            // The page's speech never showed up in the system's media
            // controls; the player's commands stay off.
            player.CommandManager()?.SetIsEnabled(false)?;
            let (done, finished) = mpsc::channel();
            let ended = done.clone();
            player.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
                move |_, _| {
                    let _ = ended.send(Ok(()));
                    Ok(())
                },
            ))?;
            player.MediaFailed(
                &TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(
                    move |_, args| {
                        let message = args
                            .as_ref()
                            .and_then(|args| args.ErrorMessage().ok())
                            .map(|message| message.to_string())
                            .unwrap_or_default();
                        let _ = done.send(Err(message));
                        Ok(())
                    },
                ),
            )?;
            Ok(Self {
                synthesizer,
                voices: installed_voices(),
                app_locale: app_locale(),
                player,
                finished,
            })
        }

        /// Synthesizes the job in its voice and plays it to the end.
        fn speak(&self, job: &Job) -> Result<(), String> {
            let stream = synthesize(
                &self.synthesizer,
                &self.voices,
                self.app_locale.as_deref(),
                &job.text,
                &job.lang,
                job.volume,
            )
            .map_err(|_| reason::SYNTHESIS_FAILED.to_owned())?;
            // A late report of an earlier utterance is not this one's.
            while self.finished.try_recv().is_ok() {}
            self.play(&stream)
                .map_err(|_| reason::AUDIO_HARDWARE.to_owned())?;
            match self.finished.recv_timeout(PLAYBACK_LIMIT) {
                Ok(Ok(())) => Ok(()),
                Ok(Err(_)) | Err(_) => Err(reason::AUDIO_HARDWARE.to_owned()),
            }
        }

        fn play(&self, stream: &SpeechSynthesisStream) -> windows::core::Result<()> {
            let source = MediaSource::CreateFromStream(stream, &stream.ContentType()?)?;
            self.player.SetSource(&source)?;
            self.player.Play()
        }
    }

    /// Every installed voice with its language tag, in the system's order.
    fn installed_voices() -> Vec<(VoiceInformation, String)> {
        let Ok(all) = SpeechSynthesizer::AllVoices() else {
            return Vec::new();
        };
        all.into_iter()
            .filter_map(|voice| {
                let lang = voice.Language().ok()?.to_string();
                Some((voice, lang))
            })
            .collect()
    }

    /// The application's language: the first of the user's languages.
    fn app_locale() -> Option<String> {
        let languages = ApplicationLanguages::Languages().ok()?;
        languages
            .into_iter()
            .next()
            .map(|language| language.to_string())
    }

    /// The speech of `text` in the voice the WebView would have picked for
    /// `lang`; with no voice installed the synthesizer keeps its default.
    fn synthesize(
        synthesizer: &SpeechSynthesizer,
        voices: &[(VoiceInformation, String)],
        app_locale: Option<&str>,
        text: &str,
        lang: &str,
        volume: f32,
    ) -> windows::core::Result<SpeechSynthesisStream> {
        let tags: Vec<&str> = voices.iter().map(|(_, tag)| tag.as_str()).collect();
        if let Some(index) = matching_voice(lang, app_locale, &tags) {
            synthesizer.SetVoice(&voices[index].0)?;
        }
        synthesizer.Options()?.SetAudioVolume(f64::from(volume))?;
        synthesizer
            .SynthesizeTextToStreamAsync(&HSTRING::from(text))?
            .get()
    }

    pub fn selftest() -> Result<SelftestReport, String> {
        let synthesizer = SpeechSynthesizer::new().map_err(|error| error.message())?;
        let voices = installed_voices();
        let app_locale = app_locale();
        let lang = lang_tag("en");
        let tags: Vec<&str> = voices.iter().map(|(_, tag)| tag.as_str()).collect();
        let voice = matching_voice(lang, app_locale.as_deref(), &tags)
            .and_then(|index| voices[index].0.DisplayName().ok())
            .map(|name| name.to_string());
        let text = speech_text("Dragon Pit", "en");
        let stream = synthesize(
            &synthesizer,
            &voices,
            app_locale.as_deref(),
            &text,
            lang,
            companion_core::overlay::callouts::VOLUME,
        )
        .map_err(|error| error.message())?;
        Ok(SelftestReport {
            voices: voices
                .iter()
                .map(|(voice, tag)| {
                    let name = voice
                        .DisplayName()
                        .map(|name| name.to_string())
                        .unwrap_or_default();
                    format!("{name} ({tag})")
                })
                .collect(),
            voice,
            text,
            content_type: stream
                .ContentType()
                .map(|content| content.to_string())
                .unwrap_or_default(),
            bytes: stream.Size().map_err(|error| error.message())?,
        })
    }
}
