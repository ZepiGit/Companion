//! The engine that speaks the jungle tracker's callouts: `speechSynthesis`
//! of the WebView page, here a [`Speaker`].
//!
//! What is said, when and in which language is decided in
//! `companion_core::overlay::callouts`; a speaker only takes an utterance and
//! queues it behind the ones still speaking, as `speechSynthesis.speak` does.
//! Nothing is cancelled. On Windows the speaker synthesizes through
//! `Windows.Media.SpeechSynthesis` and plays each utterance on a
//! `Windows.Media.Playback.MediaPlayer` of its own, on a thread of its own,
//! in the order of [`playback::Queue`]; elsewhere there is no engine.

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

/// The order of the speech thread: one utterance at a time, each on a player
/// of its own, each player's reports tagged with the generation it was
/// started under. A report that is not the current generation's (a player
/// that ended or failed after it was given up) changes nothing, so it can
/// neither end nor fail the utterance after it. Pure: the thread feeds it what
/// arrives and carries out what it answers.
pub mod playback {
    use std::collections::VecDeque;
    use std::time::Duration;

    use super::reason;

    /// One utterance as `say` took it.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Job {
        pub text: String,
        pub lang: String,
        pub volume: f32,
    }

    /// What reaches the speech thread, in the order it arrives.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Input {
        /// `say` queued an utterance.
        Say(Job),
        /// The player of this generation reached the end of its speech.
        Ended(u64),
        /// The speech of this generation could not be made or played, with
        /// the reason the card shows.
        Failed(u64, String),
        /// The clock moved; a player past its limit is given up.
        Tick,
    }

    /// What the speech thread does in answer, in this order.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Command {
        /// Synthesize the job and play it on a new player that reports under
        /// this generation.
        Start { generation: u64, job: Job },
        /// Stop the player of this generation and let it go.
        Close(u64),
        /// `utterance.onerror` with this reason.
        Report(String),
    }

    /// The utterances waiting and the one playing.
    #[derive(Clone, Debug)]
    pub struct Queue {
        waiting: VecDeque<Job>,
        /// The generation playing and the moment it is given up.
        current: Option<(u64, Duration)>,
        generation: u64,
        limit: Duration,
    }

    impl Queue {
        /// A queue that gives a player up `limit` after it started.
        pub fn new(limit: Duration) -> Self {
            Self {
                waiting: VecDeque::new(),
                current: None,
                generation: 0,
                limit,
            }
        }

        /// The generation playing.
        pub fn current(&self) -> Option<u64> {
            self.current.map(|(generation, _)| generation)
        }

        /// When the playing one is given up without a report.
        pub fn deadline(&self) -> Option<Duration> {
            self.current.map(|(_, deadline)| deadline)
        }

        /// One input at `now` on the thread's monotonic clock.
        pub fn handle(&mut self, input: Input, now: Duration) -> Vec<Command> {
            let mut out = Vec::new();
            match input {
                Input::Say(job) => self.waiting.push_back(job),
                Input::Ended(generation) => {
                    if self.current() == Some(generation) {
                        self.current = None;
                        out.push(Command::Close(generation));
                    }
                }
                Input::Failed(generation, why) => {
                    if self.current() == Some(generation) {
                        self.current = None;
                        out.push(Command::Close(generation));
                        out.push(Command::Report(why));
                    }
                }
                Input::Tick => {
                    if let Some((generation, deadline)) = self.current {
                        if now >= deadline {
                            // Given up: its player stops before the next one
                            // starts, and whatever it reports later is a
                            // stale generation's.
                            self.current = None;
                            out.push(Command::Close(generation));
                            out.push(Command::Report(reason::AUDIO_HARDWARE.to_owned()));
                        }
                    }
                }
            }
            if self.current.is_none() {
                if let Some(job) = self.waiting.pop_front() {
                    self.generation += 1;
                    self.current = Some((self.generation, now + self.limit));
                    out.push(Command::Start {
                        generation: self.generation,
                        job,
                    });
                }
            }
            out
        }
    }
}

/// A locale name as `LCIDToLocaleName` wrote it: `written` UTF-16 units
/// including the terminating null, 0 when the call failed.
pub fn locale_name(buffer: &[u16], written: i32) -> Option<String> {
    let length = usize::try_from(written).ok()?.checked_sub(1)?;
    let name = String::from_utf16(buffer.get(..length)?).ok()?;
    (!name.is_empty()).then_some(name)
}

/// What `--selftest-speech` found.
#[derive(Clone, Debug, PartialEq)]
pub enum Selftest {
    /// A callout was synthesized.
    Synthesized(SelftestReport),
    /// The engine started and reported that no voice is installed; there is
    /// nothing to synthesize with.
    NoVoices,
}

/// The self-test's decision. The engine must start and list its voices; an
/// empty list, and only that, skips the synthesis. Every error fails.
pub fn selftest_with<E, V>(
    start: impl FnOnce() -> Result<E, String>,
    voices: impl FnOnce(&E) -> Result<Vec<V>, String>,
    synthesize: impl FnOnce(E, Vec<V>) -> Result<SelftestReport, String>,
) -> Result<Selftest, String> {
    let engine = start()?;
    let voices = voices(&engine)?;
    if voices.is_empty() {
        return Ok(Selftest::NoVoices);
    }
    let report = synthesize(engine, voices)?;
    if report.bytes == 0 {
        return Err("the synthesized speech is empty".to_owned());
    }
    Ok(Selftest::Synthesized(report))
}

/// What `--selftest-speech` prints, line by line, and its exit code: a JSON
/// report, with a plain `skipped: no voices installed` line before it when the
/// engine has no voice. Exit 0 for a synthesized callout and for the skip, 1
/// for every error.
pub fn selftest_output(result: Result<Selftest, String>) -> (Vec<String>, i32) {
    match result {
        Ok(Selftest::Synthesized(report)) => (
            vec![serde_json::json!({
                "ok": true,
                "voices": report.voices,
                "voice": report.voice,
                "appLocale": report.app_locale,
                "text": report.text,
                "contentType": report.content_type,
                "bytes": report.bytes,
            })
            .to_string()],
            0,
        ),
        Ok(Selftest::NoVoices) => (
            vec![
                "skipped: no voices installed".to_owned(),
                serde_json::json!({ "ok": true, "skipped": "no voices installed", "voices": [] })
                    .to_string(),
            ],
            0,
        ),
        Err(error) => (
            vec![serde_json::json!({ "ok": false, "error": error }).to_string()],
            1,
        ),
    }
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
    /// The application locale the voice was scored with.
    pub app_locale: String,
    pub text: String,
    pub content_type: String,
    pub bytes: u64,
}

/// Synthesizes one callout to a stream and drops it unplayed.
#[cfg(windows)]
pub fn selftest() -> Result<Selftest, String> {
    winrt::selftest()
}

#[cfg(not(windows))]
pub fn selftest() -> Result<Selftest, String> {
    Err("speech selftest requires Windows".to_owned())
}

#[cfg(windows)]
mod winrt {
    use std::collections::VecDeque;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use companion_core::overlay::callouts::{app_locale, lang_tag, matching_voice, speech_text};
    use windows::core::{IInspectable, HSTRING};
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Core::MediaSource;
    use windows::Media::Playback::{MediaPlayer, MediaPlayerFailedEventArgs};
    use windows::Media::SpeechSynthesis::{
        SpeechSynthesisStream, SpeechSynthesizer, VoiceInformation,
    };
    use windows::Win32::Globalization::{
        GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, MAX_LOCALE_NAME,
    };

    use super::playback::{Command, Input, Job, Queue};
    use super::{locale_name, reason, ErrorSink, Selftest, SelftestReport, Speaker};

    /// Longer than any callout takes; a player that reports neither the end
    /// nor a failure by then is given up.
    const PLAYBACK_LIMIT: Duration = Duration::from_secs(30);

    /// The queue in front of the speech thread.
    pub struct WinRtSpeaker {
        inputs: mpsc::Sender<Input>,
    }

    impl WinRtSpeaker {
        /// Starts the speech thread and waits until its engine exists.
        pub fn start(errors: ErrorSink) -> Result<Self, String> {
            let (inputs, received) = mpsc::channel::<Input>();
            let reports = inputs.clone();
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
                    run(&engine, &received, &reports, &errors);
                })
                .map_err(|error| error.to_string())?;
            started
                .recv()
                .map_err(|_| "the speech thread ended".to_owned())??;
            Ok(Self { inputs })
        }
    }

    impl Speaker for WinRtSpeaker {
        fn say(&self, text: &str, lang: &str, volume: f32) -> Result<(), String> {
            self.inputs
                .send(Input::Say(Job {
                    text: text.to_owned(),
                    lang: lang.to_owned(),
                    volume,
                }))
                .map_err(|_| "the speech thread ended".to_owned())
        }
    }

    /// The speech thread: every input through the queue, every answer
    /// carried out. A player that cannot start reports back as its own
    /// generation's failure.
    fn run(
        engine: &Engine,
        received: &mpsc::Receiver<Input>,
        reports: &mpsc::Sender<Input>,
        errors: &ErrorSink,
    ) {
        let start = Instant::now();
        let mut queue = Queue::new(PLAYBACK_LIMIT);
        let mut playing: Option<(u64, MediaPlayer)> = None;
        loop {
            let input = match queue.deadline() {
                Some(deadline) => {
                    let wait = deadline.saturating_sub(start.elapsed());
                    match received.recv_timeout(wait) {
                        Ok(input) => input,
                        Err(mpsc::RecvTimeoutError::Timeout) => Input::Tick,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
                None => match received.recv() {
                    Ok(input) => input,
                    Err(_) => return,
                },
            };
            let mut inputs = VecDeque::from([input]);
            while let Some(input) = inputs.pop_front() {
                for command in queue.handle(input, start.elapsed()) {
                    match command {
                        Command::Start { generation, job } => {
                            match engine.start(generation, &job, reports) {
                                Ok(player) => playing = Some((generation, player)),
                                Err(why) => inputs.push_back(Input::Failed(generation, why)),
                            }
                        }
                        Command::Close(generation) => {
                            if playing.as_ref().is_some_and(|(at, _)| *at == generation) {
                                if let Some((_, player)) = playing.take() {
                                    // Stops a speech that is still running.
                                    let _ = player.Pause();
                                    let _ = player.Close();
                                }
                            }
                        }
                        Command::Report(why) => errors(why),
                    }
                }
            }
        }
    }

    /// The synthesizer, the installed voices with their languages and the
    /// application locale the voice is scored with.
    struct Engine {
        synthesizer: SpeechSynthesizer,
        voices: Vec<(VoiceInformation, String)>,
        app_locale: String,
    }

    impl Engine {
        fn new() -> windows::core::Result<Self> {
            Ok(Self {
                synthesizer: SpeechSynthesizer::new()?,
                voices: installed_voices().unwrap_or_default(),
                app_locale: app_locale(user_ui_language().as_deref()),
            })
        }

        /// Synthesizes the job in its voice and starts it on a player of its
        /// own, whose end and failure report under `generation`.
        fn start(
            &self,
            generation: u64,
            job: &Job,
            reports: &mpsc::Sender<Input>,
        ) -> Result<MediaPlayer, String> {
            let stream = synthesize(
                &self.synthesizer,
                &self.voices,
                &self.app_locale,
                &job.text,
                &job.lang,
                job.volume,
            )
            .map_err(|_| reason::SYNTHESIS_FAILED.to_owned())?;
            play(&stream, generation, reports).map_err(|_| reason::AUDIO_HARDWARE.to_owned())
        }
    }

    fn play(
        stream: &SpeechSynthesisStream,
        generation: u64,
        reports: &mpsc::Sender<Input>,
    ) -> windows::core::Result<MediaPlayer> {
        let player = MediaPlayer::new()?;
        // The page's speech never showed up in the system's media controls;
        // the player's commands stay off.
        player.CommandManager()?.SetIsEnabled(false)?;
        let ended = reports.clone();
        player.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
            move |_, _| {
                let _ = ended.send(Input::Ended(generation));
                Ok(())
            },
        ))?;
        let failed = reports.clone();
        player.MediaFailed(
            &TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(move |_, _| {
                let _ = failed.send(Input::Failed(generation, reason::AUDIO_HARDWARE.to_owned()));
                Ok(())
            }),
        )?;
        let source = MediaSource::CreateFromStream(stream, &stream.ContentType()?)?;
        player.SetSource(&source)?;
        player.Play()?;
        Ok(player)
    }

    /// Every installed voice with its language tag, in the system's order.
    fn installed_voices() -> windows::core::Result<Vec<(VoiceInformation, String)>> {
        Ok(SpeechSynthesizer::AllVoices()?
            .into_iter()
            .filter_map(|voice| {
                let lang = voice.Language().ok()?.to_string();
                Some((voice, lang))
            })
            .collect())
    }

    /// The user's default UI language as a locale name, the way the shell
    /// handed it to WebView2 (wry: `LCIDToLocaleName(GetUserDefaultUILanguage(),
    /// LOCALE_ALLOW_NEUTRAL_NAMES)`). Plain Win32, so it needs no package
    /// identity; `None` when the conversion fails.
    fn user_ui_language() -> Option<String> {
        let mut buffer = [0u16; MAX_LOCALE_NAME as usize];
        // SAFETY: the buffer outlives the call and its length is passed with it.
        let written = unsafe {
            LCIDToLocaleName(
                u32::from(GetUserDefaultUILanguage()),
                Some(&mut buffer),
                LOCALE_ALLOW_NEUTRAL_NAMES,
            )
        };
        locale_name(&buffer, written)
    }

    /// The speech of `text` in the voice the WebView would have picked for
    /// `lang`; with no voice installed the synthesizer keeps its default.
    fn synthesize(
        synthesizer: &SpeechSynthesizer,
        voices: &[(VoiceInformation, String)],
        app_locale: &str,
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

    pub fn selftest() -> Result<Selftest, String> {
        let message = |error: windows::core::Error| error.message();
        super::selftest_with(
            || SpeechSynthesizer::new().map_err(message),
            |_| installed_voices().map_err(message),
            |synthesizer, voices| {
                let app_locale = app_locale(user_ui_language().as_deref());
                let lang = lang_tag("en");
                let tags: Vec<&str> = voices.iter().map(|(_, tag)| tag.as_str()).collect();
                let voice = matching_voice(lang, &app_locale, &tags)
                    .and_then(|index| voices[index].0.DisplayName().ok())
                    .map(|name| name.to_string());
                let text = speech_text("Dragon Pit", "en");
                let stream = synthesize(
                    &synthesizer,
                    &voices,
                    &app_locale,
                    &text,
                    lang,
                    companion_core::overlay::callouts::VOLUME,
                )
                .map_err(message)?;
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
                    app_locale,
                    text,
                    content_type: stream
                        .ContentType()
                        .map(|content| content.to_string())
                        .unwrap_or_default(),
                    bytes: stream.Size().map_err(message)?,
                })
            },
        )
    }
}
