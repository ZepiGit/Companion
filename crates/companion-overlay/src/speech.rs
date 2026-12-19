//! The engine that speaks the jungle tracker's callouts: `speechSynthesis`
//! of the WebView page, here a [`Speaker`].
//!
//! What is said, when and in which language is decided in
//! `companion_core::overlay::callouts`; a speaker only takes an utterance and
//! queues it behind the ones still speaking, as `speechSynthesis.speak` does.
//! Nothing is cancelled. On Windows the speaker is SAPI 5 (`ISpVoice`) on a
//! thread of its own, set up the way the WebView's own engine was
//! (Chromium content/browser/speech/tts_win.cc, see [`sapi`]), in the order
//! of [`playback::Queue`]; elsewhere there is no engine. SAPI needs no
//! package identity, which the WinRT speech classes do and this unpackaged
//! process does not have.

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

/// A renderer can spend a whole game without an announcement. Do not start
/// SAPI or scan the recordings until a fresh sighting actually needs a voice.
#[cfg(any(windows, test))]
pub(crate) struct Deferred<F> {
    start: std::sync::Mutex<Option<F>>,
    speaker: std::sync::OnceLock<Option<Arc<dyn Speaker>>>,
}

#[cfg(any(windows, test))]
impl<F> Deferred<F> {
    pub(crate) fn new(start: F) -> Self {
        Self {
            start: std::sync::Mutex::new(Some(start)),
            speaker: std::sync::OnceLock::new(),
        }
    }
}

#[cfg(any(windows, test))]
impl<F: FnOnce() -> Option<Arc<dyn Speaker>> + Send> Speaker for Deferred<F> {
    fn say(&self, text: &str, lang: &str, volume: f32) -> Result<(), String> {
        let speaker = self.speaker.get_or_init(|| {
            let start = self
                .start
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()?;
            start()
        });
        speaker
            .as_ref()
            .ok_or_else(|| "speechSynthesis unavailable".to_owned())?
            .say(text, lang, volume)
    }
}

#[cfg(test)]
#[test]
fn a_silent_session_starts_no_engine_and_disabling_releases_the_active_one() {
    let engine = Arc::new(Silent);
    let start = || Some(Arc::clone(&engine) as Arc<dyn Speaker>);
    let voice = Deferred::new(start);
    assert_eq!(Arc::strong_count(&engine), 1);
    voice.say("top", "en", 1.0).unwrap();
    voice.say("bot", "en", 1.0).unwrap();
    assert_eq!(Arc::strong_count(&engine), 2);
    drop(voice);
    assert_eq!(Arc::strong_count(&engine), 1);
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
}

/// The order of the speech thread: one utterance at a time, each spoken
/// under a generation of its own, every report of the engine tagged with the
/// generation it belongs to. An utterance runs until the engine reports its
/// end or a failure, however long that takes: the page never cancels one and
/// reacts only to the engine (ui/jungle-tracker.js `consider`, `onerror`), and
/// Web Speech gives up on none. A report that is not the current generation's
/// changes nothing, so it can neither end nor fail the utterance after it.
/// Pure: the thread feeds it what arrives and carries out what it answers.
pub mod playback {
    use std::collections::VecDeque;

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
        /// The engine reached the end of this generation's speech.
        Ended(u64),
        /// The engine could not speak this generation, with the reason the
        /// card shows.
        Failed(u64, String),
    }

    /// What the speech thread does in answer, in this order.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Command {
        /// Speak the job; whatever the engine reports about it reports under
        /// this generation.
        Start { generation: u64, job: Job },
        /// `utterance.onerror` with this reason.
        Report(String),
    }

    /// The utterances waiting and the one speaking.
    #[derive(Clone, Debug, Default)]
    pub struct Queue {
        waiting: VecDeque<Job>,
        current: Option<u64>,
        generation: u64,
    }

    impl Queue {
        pub fn new() -> Self {
            Self::default()
        }

        /// The generation speaking.
        pub fn current(&self) -> Option<u64> {
            self.current
        }

        /// One input.
        pub fn handle(&mut self, input: Input) -> Vec<Command> {
            let mut out = Vec::new();
            match input {
                Input::Say(job) => self.waiting.push_back(job),
                Input::Ended(generation) => {
                    if self.current == Some(generation) {
                        self.current = None;
                    }
                }
                Input::Failed(generation, why) => {
                    if self.current == Some(generation) {
                        self.current = None;
                        out.push(Command::Report(why));
                    }
                }
            }
            if self.current.is_none() {
                if let Some(job) = self.waiting.pop_front() {
                    self.generation += 1;
                    self.current = Some(self.generation);
                    out.push(Command::Start {
                        generation: self.generation,
                        job,
                    });
                }
            }
            out
        }
    }

    /// How many streams the map remembers; older ones are forgotten, and a
    /// report about one of them maps to no generation at all.
    const REMEMBERED: usize = 16;

    /// SAPI numbers every `Speak` with a stream; its events carry that
    /// number. The map turns a stream back into the generation that spoke
    /// it, so a late event of an earlier stream is that earlier generation's.
    #[derive(Clone, Debug, Default)]
    pub struct Streams {
        /// Generation and stream, newest last.
        known: VecDeque<(u64, u32)>,
    }

    impl Streams {
        /// `Speak` of `generation` returned `stream`.
        pub fn started(&mut self, generation: u64, stream: u32) {
            self.known.retain(|(_, known)| *known != stream);
            self.known.push_back((generation, stream));
            if self.known.len() > REMEMBERED {
                self.known.pop_front();
            }
        }

        /// The generation `stream` belongs to (`SPEI_END_INPUT_STREAM` names
        /// the stream).
        pub fn generation(&self, stream: u32) -> Option<u64> {
            self.known
                .iter()
                .find(|(_, known)| *known == stream)
                .map(|(generation, _)| *generation)
        }
    }
}

/// Reading a SAPI token enumeration (`IEnumSpObjectTokens`), apart from COM so
/// that its end and its failures can be told apart in tests.
pub mod tokens {
    /// One enumeration: its count and the tokens one by one.
    pub trait Enumeration {
        type Token;
        /// `GetCount`.
        fn count(&mut self) -> Result<u32, String>;
        /// `Next(1, …)`: a token, `None` once the enumeration is exhausted
        /// (`S_FALSE`, nothing fetched), or the failure.
        fn next(&mut self) -> Result<Option<Self::Token>, String>;
    }

    /// The tokens read and, if reading stopped on a failure, that failure.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Read<T> {
        pub tokens: Vec<T>,
        pub error: Option<String>,
    }

    impl<T> Read<T> {
        /// Every token, or the failure that cut the list short.
        pub fn complete(self) -> Result<Vec<T>, String> {
            match self.error {
                None => Ok(self.tokens),
                Some(error) => Err(error),
            }
        }
    }

    /// Chromium's `GetVoices` loop: `GetCount`, then `Next` that many times,
    /// stopping early when the enumeration is exhausted. A failure stops the
    /// reading and is kept with the tokens read before it.
    pub fn read<E: Enumeration>(enumeration: &mut E) -> Read<E::Token> {
        let count = match enumeration.count() {
            Ok(count) => count,
            Err(error) => {
                return Read {
                    tokens: Vec::new(),
                    error: Some(error),
                }
            }
        };
        let mut tokens = Vec::new();
        for _ in 0..count {
            match enumeration.next() {
                Ok(Some(token)) => tokens.push(token),
                Ok(None) => break,
                Err(error) => {
                    return Read {
                        tokens,
                        error: Some(error),
                    }
                }
            }
        }
        Read {
            tokens,
            error: None,
        }
    }

    /// The listing as the engine keeps it: a total failure (neither token
    /// category opened) becomes an empty list. The returned note is what
    /// the caller reports — the total failure, a list cut short, or
    /// nothing for a clean listing — so no failure is swallowed silently.
    pub fn or_empty<T>(result: Result<Read<T>, String>) -> (Read<T>, Option<String>) {
        match result {
            Ok(read) => {
                let note = read
                    .error
                    .as_ref()
                    .map(|error| format!("speech voices listed in part: {error}"));
                (read, note)
            }
            Err(error) => (
                Read {
                    tokens: Vec::new(),
                    error: None,
                },
                Some(format!("speech voices could not be listed: {error}")),
            ),
        }
    }
}

#[cfg(test)]
mod voice_failure_tests {
    use super::tokens::{or_empty, Read};

    #[test]
    fn a_total_voice_listing_failure_is_reported_not_swallowed() {
        let (read, note) = or_empty::<u32>(Err("boom".to_owned()));
        assert!(read.tokens.is_empty());
        assert_eq!(
            note.as_deref(),
            Some("speech voices could not be listed: boom")
        );
    }

    #[test]
    fn a_partial_voice_listing_keeps_its_tokens_and_reports_the_cut() {
        let (read, note) = or_empty(Ok(Read {
            tokens: vec![3],
            error: Some("cut".to_owned()),
        }));
        assert_eq!(read.tokens, vec![3]);
        assert_eq!(note.as_deref(), Some("speech voices listed in part: cut"));
    }
}

/// What the WebView's SAPI engine made of an utterance, as pure functions
/// (Chromium content/browser/speech/tts_win.cc, `ProcessSpeech`, `GetVoices`,
/// `SpGetDescription`, `SetVoiceFromName`; tts_win_utils.cc `RemoveXml`).
pub mod sapi {
    /// The Web Speech defaults of the parameters the page never sets
    /// (`SpeechSynthesisUtterance.rate` and `.pitch`); Chromium hands every
    /// one of them to the engine (speech_synthesis_impl.cc,
    /// `SetContinuousParameters(utterance->rate, utterance->pitch,
    /// utterance->volume)`).
    pub const RATE: f64 = 1.0;
    pub const PITCH: f64 = 1.0;

    /// What `ISpVoice` is given for one utterance.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Speech {
        /// The text with its pitch markup, for `Speak(text, SPF_ASYNC)`.
        pub text: String,
        /// `SetRate`, -10..=10; `None` leaves the voice's rate as it is.
        pub rate: Option<i32>,
        /// `SetVolume`, 0..=100; `None` leaves the volume as it is.
        pub volume: Option<u16>,
    }

    /// `ProcessSpeech`: the rate on SAPI's linear scale
    /// (`static_cast<int32_t>(10 * log10(rate))`), the pitch as
    /// `<pitch absmiddle="…">` around the text (`params.pitch * 10 - 10`,
    /// clamped to -10..=10, cast to int), the volume in percent
    /// (`static_cast<uint16_t>(volume * 100)`). Each only when it is not
    /// negative. The text's own `<` and `>` become spaces (`RemoveXml`).
    pub fn speech(text: &str, rate: f64, pitch: f64, volume: f64) -> Speech {
        let (prefix, suffix) = if pitch >= 0.0 {
            let adjusted = (pitch * 10.0 - 10.0).clamp(-10.0, 10.0) as i32;
            (
                format!("<pitch absmiddle=\"{adjusted}\">"),
                "</pitch>".to_owned(),
            )
        } else {
            (String::new(), String::new())
        };
        let utterance: String = text
            .chars()
            .map(|c| if c == '<' || c == '>' { ' ' } else { c })
            .collect();
        Speech {
            text: format!("{prefix}{utterance}{suffix}"),
            rate: (rate >= 0.0).then(|| (10.0 * rate.log10()) as i32),
            volume: (volume >= 0.0).then_some((volume * 100.0) as u16),
        }
    }

    /// The registry value a voice token is described under in the user's UI
    /// language (`SpGetDescription`: `StringPrintf("%04X", lang_id)`); the
    /// token's default value is the fallback.
    pub fn description_value(ui_language: u16) -> String {
        format!("{ui_language:04X}")
    }

    /// The LCID of a voice's `Language` attribute: `base::HexStringToInt`
    /// (best effort, the digits before the first other character, `0x`
    /// allowed; `"409;9"` reads as 0x409), then `MAKELCID(…, SORT_DEFAULT)`,
    /// which keeps the low 16 bits.
    pub fn language_lcid(attribute: &str) -> u32 {
        let text = attribute.trim_start();
        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let text = text
            .strip_prefix("0x")
            .or_else(|| text.strip_prefix("0X"))
            .unwrap_or(text);
        let mut value: i64 = 0;
        for digit in text.chars().map_while(|c| c.to_digit(16)) {
            value = (value * 16 + i64::from(digit)).min(i64::from(i32::MAX) + 1);
        }
        let value = if negative { -value } else { value };
        let value = value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        u32::from(value as u16)
    }

    /// A voice token as SAPI listed it.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Token {
        /// `SpGetDescription`; `None` when it failed.
        pub description: Option<String>,
        /// The `Attributes` key: `None` when the token has none, else its
        /// `Language` value (`None` without one).
        pub language: Option<Option<String>>,
    }

    /// A voice the WebView offered: its name, its language tag (empty when
    /// it has none) and the token it came from.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Voice {
        pub name: String,
        pub lang: String,
        pub token: usize,
    }

    /// `GetVoices`: every token with a description and an `Attributes` key,
    /// in the system's order; the language through `locale(lcid)`
    /// (`LCIDToLocaleName(lcid, …, 0)`), empty when that fails.
    pub fn voices(tokens: &[Token], locale: impl Fn(u32) -> Option<String>) -> Vec<Voice> {
        tokens
            .iter()
            .enumerate()
            .filter_map(|(index, token)| {
                let name = token.description.clone()?;
                let language = token.language.as_ref()?;
                let lang = language
                    .as_deref()
                    .and_then(|attribute| locale(language_lcid(attribute)))
                    .unwrap_or_default();
                Some(Voice {
                    name,
                    lang,
                    token: index,
                })
            })
            .collect()
    }

    /// `SetVoiceFromName`: the first token described with `name`, whether or
    /// not it is among the voices.
    pub fn token_named(tokens: &[Token], name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        tokens
            .iter()
            .position(|token| token.description.as_deref() == Some(name))
    }
}

/// Prerecorded callouts on this machine: a `voice` folder with a
/// `manifest.json` that maps the exact text the page speaks to a WAV file
/// next to it. The folder is never shipped; a user who records clips puts it
/// into the app's data directory. An utterance without a clip, a missing
/// folder and a broken manifest all fall back to the system voice, so the
/// callouts never go silent because of this.
pub mod clips {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    /// The folder under the app's data directory.
    pub const FOLDER: &str = "voice";
    const MANIFEST: &str = "manifest.json";

    /// Text → clip path, read once when the overlay starts.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Clips {
        by_text: HashMap<String, PathBuf>,
    }

    impl Clips {
        /// The clips of `folder`. Entries are `{ "<key>": { "text": …,
        /// "file": … } }`; an entry without both, or whose file is not a
        /// plain name inside the folder, is skipped, so a manifest can never
        /// point the player outside it.
        pub fn read(folder: &Path) -> Self {
            let Ok(raw) = std::fs::read_to_string(folder.join(MANIFEST)) else {
                return Self::default();
            };
            Self::parse(folder, &raw)
        }

        /// [`Clips::read`] on a manifest already in memory.
        pub fn parse(folder: &Path, manifest: &str) -> Self {
            let Ok(serde_json::Value::Object(entries)) = serde_json::from_str(manifest) else {
                return Self::default();
            };
            let by_text = entries
                .values()
                .filter_map(|entry| {
                    let text = entry.get("text")?.as_str()?;
                    let file = entry.get("file")?.as_str()?;
                    let plain = Path::new(file)
                        .file_name()
                        .is_some_and(|name| name == std::ffi::OsStr::new(file));
                    (plain && file.ends_with(".wav")).then(|| (text.to_owned(), folder.join(file)))
                })
                .collect();
            Self { by_text }
        }

        /// The clip for exactly this text, if one was recorded.
        pub fn clip(&self, text: &str) -> Option<&Path> {
            self.by_text.get(text).map(PathBuf::as_path)
        }

        pub fn is_empty(&self) -> bool {
            self.by_text.is_empty()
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
pub fn selftest_with<E>(
    start: impl FnOnce() -> Result<E, String>,
    voices: impl FnOnce(&mut E) -> Result<usize, String>,
    synthesize: impl FnOnce(E) -> Result<SelftestReport, String>,
) -> Result<Selftest, String> {
    let mut engine = start()?;
    if voices(&mut engine)? == 0 {
        return Ok(Selftest::NoVoices);
    }
    let report = synthesize(engine)?;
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
/// A recorded clip folder in front of it ([`clips`]) speaks the texts it has
/// a clip for and leaves the rest to the system voice.
#[cfg(windows)]
pub fn system(
    errors: ErrorSink,
    clip_folder: Option<&std::path::Path>,
) -> Option<Arc<dyn Speaker>> {
    let sapi: Option<Arc<dyn Speaker>> = match win::SapiSpeaker::start(Arc::clone(&errors)) {
        Ok(speaker) => Some(Arc::new(speaker)),
        Err(error) => {
            eprintln!("speech synthesis unavailable: {error}");
            None
        }
    };
    let clips = clip_folder.map(clips::Clips::read).unwrap_or_default();
    if clips.is_empty() {
        return sapi;
    }
    Some(Arc::new(win::ClipSpeaker::start(clips, sapi, errors)))
}

#[cfg(not(windows))]
pub fn system(
    _errors: ErrorSink,
    _clip_folder: Option<&std::path::Path>,
) -> Option<Arc<dyn Speaker>> {
    None
}

/// What `--selftest-speech` found: the voices, the one an English callout
/// gets, and the speech it synthesized (never played).
#[derive(Clone, Debug, PartialEq)]
pub struct SelftestReport {
    pub voices: Vec<String>,
    pub voice: Option<String>,
    /// The UI language the voice was picked with (`callouts::app_locale`).
    pub app_locale: String,
    pub text: String,
    pub content_type: String,
    pub bytes: u64,
}

/// Synthesizes one callout to a stream and drops it unplayed.
#[cfg(windows)]
pub fn selftest() -> Result<Selftest, String> {
    win::selftest()
}

#[cfg(windows)]
mod win {
    use std::collections::VecDeque;
    use std::sync::mpsc;

    use companion_core::overlay::callouts::{app_locale, lang_tag, matching_voice, speech_text};
    use windows::core::{w, GUID, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::Globalization::{
        GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, MAX_LOCALE_NAME,
    };
    use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVE_FORMAT_PCM};
    use windows::Win32::Media::Speech::{
        IEnumSpObjectTokens, ISpObjectToken, ISpObjectTokenCategory, ISpStream, ISpVoice,
        SpObjectTokenCategory, SpStream, SpVoice, SPCAT_VOICES, SPEI_END_INPUT_STREAM,
        SPEI_RESERVED1, SPEI_RESERVED2, SPEVENT, SPF_ASYNC, SPF_DEFAULT,
    };
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STREAM_SEEK_END,
    };
    use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};

    use super::playback::{Command, Input, Job, Queue, Streams};
    use super::sapi::{self, Token, Voice};
    use super::tokens::{self, Enumeration, Read};
    use super::{locale_name, reason, ErrorSink, Selftest, SelftestReport, Speaker};

    /// COM on this thread, in the multithreaded apartment as Chromium keeps
    /// its ISpVoice ("lives within the COM MTA apartment"). Every successful
    /// `CoInitializeEx`, `S_FALSE` included, is balanced by one
    /// `CoUninitialize` when the guard drops; whatever holds a COM interface
    /// must drop before it (the guard is the last field of its owner and the
    /// first local of its function).
    struct Com(std::marker::PhantomData<*const ()>);

    impl Com {
        fn init() -> windows::core::Result<Self> {
            // SAFETY: plain COM initialization of the calling thread.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
            Ok(Self(std::marker::PhantomData))
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: balances the successful CoInitializeEx of `init`; the
            // guard is not Send, so this runs on the same thread.
            unsafe { CoUninitialize() };
        }
    }

    /// The voice tokens of the OneCore voices, which Chromium lists in
    /// place of the classic SAPI ones whenever this category opens
    /// (tts_win.cc, `kSPCategoryOneCoreVoices`, `GetVoiceTokens`).
    const ONECORE_VOICES: PCWSTR =
        w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices");

    /// `SPDFID_WaveFormatEx` of sapi.h, which the bindings do not carry.
    const SPDFID_WAVE_FORMAT_EX: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);

    /// `SPFEI(event)` of sapi.h: the event's bit and the two reserved check
    /// bits SAPI expects in every interest mask.
    fn spfei(event: i32) -> u64 {
        (1u64 << event) | (1u64 << SPEI_RESERVED1.0) | (1u64 << SPEI_RESERVED2.0)
    }

    /// The queue in front of the speech thread.
    pub struct SapiSpeaker {
        inputs: mpsc::Sender<Input>,
    }

    impl SapiSpeaker {
        /// Starts the speech thread and waits until its engine exists.
        pub fn start(errors: ErrorSink) -> Result<Self, String> {
            let (inputs, received) = mpsc::channel::<Input>();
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
                    run(engine, &received, &errors);
                })
                .map_err(|error| error.to_string())?;
            started
                .recv()
                .map_err(|_| "the speech thread ended".to_owned())??;
            Ok(Self { inputs })
        }
    }

    impl Speaker for SapiSpeaker {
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

    /// Plays recorded clips on a thread of its own, one after the other and
    /// never cancelled, like the SAPI queue. A text without a clip goes to
    /// the system voice unchanged, so the order between a clip and a spoken
    /// fallback is only kept within each engine; callouts are seconds apart,
    /// which makes that harmless.
    pub struct ClipSpeaker {
        clips: super::clips::Clips,
        fallback: Option<std::sync::Arc<dyn Speaker>>,
        queue: mpsc::Sender<std::path::PathBuf>,
    }

    impl ClipSpeaker {
        pub fn start(
            clips: super::clips::Clips,
            fallback: Option<std::sync::Arc<dyn Speaker>>,
            errors: ErrorSink,
        ) -> Self {
            let (queue, clips_in) = mpsc::channel::<std::path::PathBuf>();
            let spawned = std::thread::Builder::new()
                .name("speech-clips".to_owned())
                .spawn(move || {
                    while let Ok(path) = clips_in.recv() {
                        let wide = HSTRING::from(path.as_os_str());
                        // SAFETY: a NUL-terminated path that outlives the
                        // synchronous call; no module handle is needed for a
                        // file name.
                        let played = unsafe {
                            windows::Win32::Media::Audio::PlaySoundW(
                                &wide,
                                None,
                                windows::Win32::Media::Audio::SND_FILENAME
                                    | windows::Win32::Media::Audio::SND_SYNC
                                    | windows::Win32::Media::Audio::SND_NODEFAULT,
                            )
                        };
                        if !played.as_bool() {
                            errors(reason::SYNTHESIS_FAILED.to_owned());
                        }
                    }
                });
            if let Err(error) = spawned {
                eprintln!("clip playback unavailable: {error}");
            }
            Self {
                clips,
                fallback,
                queue,
            }
        }
    }

    impl Speaker for ClipSpeaker {
        fn say(&self, text: &str, lang: &str, volume: f32) -> Result<(), String> {
            if let Some(path) = self.clips.clip(text) {
                if self.queue.send(path.to_path_buf()).is_ok() {
                    return Ok(());
                }
            }
            match &self.fallback {
                Some(speaker) => speaker.say(text, lang, volume),
                None => Err("speechSynthesis unavailable".to_owned()),
            }
        }
    }

    /// The speech thread. Idle, it sleeps until `say` queues something.
    /// While an utterance speaks it waits on SAPI's Win32 notify event (set
    /// when an event is queued; no window and no message pump needed) for as
    /// long as it takes, then hands the queue the ends SAPI reported, mapped
    /// from stream to generation, and everything `say` queued meanwhile.
    fn run(mut engine: Engine, received: &mpsc::Receiver<Input>, errors: &ErrorSink) {
        let mut queue = Queue::new();
        let mut streams = Streams::default();
        loop {
            let mut inputs = VecDeque::new();
            if queue.current().is_none() {
                match received.recv() {
                    Ok(input) => inputs.push_back(input),
                    Err(_) => return,
                }
            } else {
                // SAFETY: the handle belongs to the voice, which outlives the wait.
                unsafe { WaitForSingleObject(engine.notify, INFINITE) };
                for stream in engine.ended_streams() {
                    if let Some(generation) = streams.generation(stream) {
                        inputs.push_back(Input::Ended(generation));
                    }
                }
                loop {
                    match received.try_recv() {
                        Ok(input) => inputs.push_back(input),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => return,
                    }
                }
            }
            while let Some(input) = inputs.pop_front() {
                for command in queue.handle(input) {
                    match command {
                        Command::Start { generation, job } => match engine.speak(&job) {
                            Ok(stream) => streams.started(generation, stream),
                            Err(()) => inputs.push_back(Input::Failed(
                                generation,
                                reason::SYNTHESIS_FAILED.to_owned(),
                            )),
                        },
                        Command::Report(why) => errors(why),
                    }
                }
            }
        }
    }

    /// The voice in the multithreaded apartment, its notify event, the
    /// voices and their tokens, and the user's UI language.
    struct Engine {
        voice: ISpVoice,
        notify: windows::Win32::Foundation::HANDLE,
        tokens: Vec<ISpObjectToken>,
        listed: Vec<Token>,
        voices: Vec<Voice>,
        app_locale: String,
        /// The voice set last (`last_voice_name_`).
        last_voice: String,
        /// Last: the interfaces above are released before COM is.
        _com: Com,
    }

    impl Engine {
        fn new() -> windows::core::Result<Self> {
            let com = Com::init()?;
            let voice = create_voice()?;
            let end = spfei(SPEI_END_INPUT_STREAM.0);
            // SAFETY: plain COM calls on the voice this thread created.
            let notify = unsafe {
                voice.SetInterest(end, end)?;
                voice.SetNotifyWin32Event()?;
                voice.GetNotifyEventHandle()
            };
            // Chromium's GetVoices keeps the voices read before a failing
            // `Next`; so does the speaker (the self-test does not).
            let (read, note) = tokens::or_empty(voice_tokens());
            if let Some(note) = note {
                eprintln!("{note}");
            }
            let VoiceSet {
                tokens,
                listed,
                voices,
            } = VoiceSet::from_pairs(read.tokens);
            Ok(Self {
                voice,
                notify,
                tokens,
                listed,
                voices,
                app_locale: app_locale(user_ui_language().as_deref()),
                last_voice: String::new(),
                _com: com,
            })
        }

        /// `ProcessSpeech`: the voice `callouts::matching_voice` picks, rate,
        /// volume and the text with its pitch, spoken asynchronously; the
        /// stream SAPI numbered it with.
        fn speak(&mut self, job: &Job) -> Result<u32, ()> {
            let speech = prepare(
                &self.voice,
                &self.tokens,
                &self.listed,
                &self.voices,
                &self.app_locale,
                &mut self.last_voice,
                &job.text,
                &job.lang,
                job.volume,
            );
            let mut stream = 0u32;
            // SAFETY: the text outlives the call; the stream number is written once.
            unsafe {
                self.voice.Speak(
                    &HSTRING::from(speech.as_str()),
                    SPF_ASYNC.0 as u32,
                    Some(&raw mut stream),
                )
            }
            .map(|()| stream)
            .map_err(|_| ())
        }

        /// The streams whose end SAPI queued since the last call.
        fn ended_streams(&self) -> Vec<u32> {
            let mut ended = Vec::new();
            loop {
                let mut event = SPEVENT::default();
                let mut fetched = 0u32;
                // SAFETY: one event into one slot.
                let got = unsafe { self.voice.GetEvents(1, &mut event, &mut fetched) };
                if got.is_err() || fetched == 0 {
                    break;
                }
                // `eEventId` is the low 16 bits of the bitfield.
                if (event._bitfield & 0xFFFF) == SPEI_END_INPUT_STREAM.0 {
                    ended.push(event.ulStreamNum);
                }
            }
            ended
        }
    }

    fn create_voice() -> windows::core::Result<ISpVoice> {
        // SAFETY: COM is initialized on this thread.
        unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL) }
    }

    /// The voice, rate and volume for one utterance, set on `voice`; the text
    /// to speak.
    #[allow(clippy::too_many_arguments)]
    fn prepare(
        voice: &ISpVoice,
        tokens: &[ISpObjectToken],
        listed: &[Token],
        voices: &[Voice],
        app_locale: &str,
        last_voice: &mut String,
        text: &str,
        lang: &str,
        volume: f32,
    ) -> String {
        let tags: Vec<&str> = voices.iter().map(|voice| voice.lang.as_str()).collect();
        let name = matching_voice(lang, app_locale, &tags)
            .map(|index| voices[index].name.clone())
            .unwrap_or_default();
        // `SetVoiceFromName`: only a new name changes the voice.
        if !name.is_empty() && name != *last_voice {
            *last_voice = name.clone();
            if let Some(token) = sapi::token_named(listed, &name) {
                // SAFETY: the token came from this thread's enumeration.
                let _ = unsafe { voice.SetVoice(&tokens[token]) };
            }
        }
        let speech = sapi::speech(text, sapi::RATE, sapi::PITCH, f64::from(volume));
        // SAFETY: plain setters on this thread's voice.
        unsafe {
            if let Some(rate) = speech.rate {
                let _ = voice.SetRate(rate);
            }
            if let Some(volume) = speech.volume {
                let _ = voice.SetVolume(volume);
            }
        }
        speech.text
    }

    /// `IEnumSpObjectTokens` as a [`tokens::Enumeration`].
    struct SapiTokens(IEnumSpObjectTokens);

    impl Enumeration for SapiTokens {
        type Token = ISpObjectToken;

        fn count(&mut self) -> Result<u32, String> {
            let mut count = 0u32;
            // SAFETY: the count is written once.
            unsafe { self.0.GetCount(&mut count) }.map_err(|error| error.message())?;
            Ok(count)
        }

        fn next(&mut self) -> Result<Option<ISpObjectToken>, String> {
            let mut token = None;
            let mut fetched = 0u32;
            // SAFETY: one token into one slot; `S_FALSE` (exhausted) is a
            // success with nothing fetched, every failure an error.
            unsafe { self.0.Next(1, &mut token, Some(&raw mut fetched)) }
                .map_err(|error| error.message())?;
            Ok(token.filter(|_| fetched == 1))
        }
    }

    /// The tokens of one enumeration, split into the COM tokens, their
    /// listed descriptions and the voices built from them: the shape both
    /// the engine and the self-test probe hold.
    struct VoiceSet {
        tokens: Vec<ISpObjectToken>,
        listed: Vec<Token>,
        voices: Vec<Voice>,
    }

    impl VoiceSet {
        fn from_pairs(pairs: Vec<(ISpObjectToken, Token)>) -> Self {
            let (tokens, listed): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
            let voices = sapi::voices(&listed, locale_of);
            Self {
                tokens,
                listed,
                voices,
            }
        }
    }

    /// `GetVoiceTokens`: the OneCore category if it opens, else
    /// `SPCAT_VOICES`; every token read with what `GetVoices` reads of it.
    /// `Err` when neither category opens.
    fn voice_tokens() -> Result<Read<(ISpObjectToken, Token)>, String> {
        let all = enum_tokens(ONECORE_VOICES)
            .or_else(|_| enum_tokens(SPCAT_VOICES))
            .map_err(|error| error.message())?;
        let read = tokens::read(&mut SapiTokens(all));
        Ok(Read {
            tokens: read
                .tokens
                .into_iter()
                .map(|token| {
                    let listed = Token {
                        description: description(&token),
                        language: language(&token),
                    };
                    (token, listed)
                })
                .collect(),
            error: read.error,
        })
    }

    /// `SpEnumTokens`: the tokens of a category.
    fn enum_tokens(category_id: PCWSTR) -> windows::core::Result<IEnumSpObjectTokens> {
        // SAFETY: COM is initialized on this thread; the id is a static string.
        unsafe {
            let category: ISpObjectTokenCategory =
                CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
            category.SetId(category_id, false)?;
            category.EnumTokens(PCWSTR::null(), PCWSTR::null())
        }
    }

    /// A string SAPI allocated, copied and freed.
    fn take(value: PWSTR) -> String {
        // SAFETY: SAPI returned a valid string allocated with CoTaskMemAlloc.
        unsafe {
            let text = value.to_string().unwrap_or_default();
            CoTaskMemFree(Some(value.0 as _));
            text
        }
    }

    /// `SpGetDescription`: the description in the user's UI language, else
    /// the token's default value.
    fn description(token: &ISpObjectToken) -> Option<String> {
        // SAFETY: a parameterless query of the user's UI language.
        let ui = unsafe { GetUserDefaultUILanguage() };
        let localized = HSTRING::from(sapi::description_value(ui));
        // SAFETY: plain registry reads through `token`, a live interface the
        // caller borrows; `localized` outlives the call and the null name asks
        // for the default value. Each returned string goes to `take`, which
        // frees it once.
        unsafe {
            token
                .GetStringValue(&localized)
                .or_else(|_| token.GetStringValue(PCWSTR::null()))
                .ok()
                .map(take)
        }
    }

    /// The `Attributes` key and its `Language` value.
    fn language(token: &ISpObjectToken) -> Option<Option<String>> {
        // SAFETY: plain registry reads through the token.
        unsafe {
            let attributes = token.OpenKey(w!("Attributes")).ok()?;
            Some(attributes.GetStringValue(w!("Language")).ok().map(take))
        }
    }

    /// `LCIDToLocaleName(lcid, …, flags)` into a stack buffer.
    fn lcid_to_locale(lcid: u32, flags: u32) -> Option<String> {
        let mut buffer = [0u16; MAX_LOCALE_NAME as usize];
        // SAFETY: the buffer outlives the call and its length is passed with it.
        let written = unsafe { LCIDToLocaleName(lcid, Some(&mut buffer), flags) };
        locale_name(&buffer, written)
    }

    /// `LCIDToLocaleName(lcid, …, 0)` as Chromium calls it for a voice.
    fn locale_of(lcid: u32) -> Option<String> {
        lcid_to_locale(lcid, 0)
    }

    /// The user's default UI language as a locale name, the way the shell
    /// handed it to WebView2 (wry: `LCIDToLocaleName(GetUserDefaultUILanguage(),
    /// LOCALE_ALLOW_NEUTRAL_NAMES)`); `None` when the conversion fails.
    fn user_ui_language() -> Option<String> {
        lcid_to_locale(
            // SAFETY: a parameterless query of the user's UI language.
            u32::from(unsafe { GetUserDefaultUILanguage() }),
            LOCALE_ALLOW_NEUTRAL_NAMES,
        )
    }

    /// 16 kHz, 16 bit, mono PCM: what the self-test's memory stream takes.
    fn pcm_format() -> WAVEFORMATEX {
        WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: 16_000,
            nAvgBytesPerSec: 32_000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        }
    }

    /// The self-test's engine: the voice and what it listed.
    struct Probe {
        voice: ISpVoice,
        tokens: Vec<ISpObjectToken>,
        listed: Vec<Token>,
        voices: Vec<Voice>,
        /// Last: the interfaces above are released before COM is.
        _com: Com,
    }

    pub fn selftest() -> Result<Selftest, String> {
        let message = |error: windows::core::Error| error.message();
        super::selftest_with(
            || {
                let com = Com::init().map_err(message)?;
                Ok(Probe {
                    voice: create_voice().map_err(message)?,
                    tokens: Vec::new(),
                    listed: Vec::new(),
                    voices: Vec::new(),
                    _com: com,
                })
            },
            // A list cut short by a failing `Next` is an error here, never an
            // empty or partial list that skips or passes.
            |probe| {
                let VoiceSet {
                    tokens,
                    listed,
                    voices,
                } = VoiceSet::from_pairs(voice_tokens()?.complete()?);
                probe.voices = voices;
                probe.tokens = tokens;
                probe.listed = listed;
                Ok(probe.voices.len())
            },
            |probe| {
                let Probe {
                    ref voice,
                    ref tokens,
                    ref listed,
                    ref voices,
                    ..
                } = probe;
                let app_locale = app_locale(user_ui_language().as_deref());
                let lang = lang_tag("en");
                let text = speech_text("Dragon Pit", "en");
                // The speech goes into memory, never to a device.
                // SAFETY: COM objects of this thread; the format outlives the call.
                let memory = unsafe {
                    let memory =
                        CreateStreamOnHGlobal(HGLOBAL::default(), true).map_err(message)?;
                    let stream: ISpStream =
                        CoCreateInstance(&SpStream, None, CLSCTX_ALL).map_err(message)?;
                    let format = pcm_format();
                    stream
                        .SetBaseStream(&memory, &SPDFID_WAVE_FORMAT_EX, &format)
                        .map_err(message)?;
                    voice.SetOutput(&stream, true).map_err(message)?;
                    memory
                };
                let mut last_voice = String::new();
                let speech = prepare(
                    voice,
                    tokens,
                    listed,
                    voices,
                    &app_locale,
                    &mut last_voice,
                    &text,
                    lang,
                    companion_core::overlay::callouts::VOLUME,
                );
                let mut bytes = 0u64;
                // SAFETY: a synchronous Speak into the memory stream, then its size.
                unsafe {
                    voice
                        .Speak(&HSTRING::from(speech.as_str()), SPF_DEFAULT.0 as u32, None)
                        .map_err(message)?;
                    memory
                        .Seek(0, STREAM_SEEK_END, Some(&raw mut bytes))
                        .map_err(message)?;
                }
                Ok(SelftestReport {
                    voices: voices
                        .iter()
                        .map(|voice| format!("{} ({})", voice.name, voice.lang))
                        .collect(),
                    voice: (!last_voice.is_empty()).then_some(last_voice),
                    app_locale,
                    text,
                    content_type: "audio/L16; rate=16000; channels=1".to_owned(),
                    bytes,
                })
            },
        )
    }
}
