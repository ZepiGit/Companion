//! The speech thread without an engine: one utterance at a time, each
//! running until the engine ends it, every report tagged with its generation
//! (SAPI's stream numbers mapped back to generations), a report of an older
//! generation changing nothing; reading a token enumeration, whose end is no
//! failure and whose failure is no end; what SAPI is given for an utterance and which voices it lists, as
//! Chromium's tts_win.cc does it; and the self-test's decision between a
//! synthesized callout, a machine without voices and a failure.

use companion_overlay::speech::playback::{Command, Input, Job, Queue, Streams};
use companion_overlay::speech::sapi::{self, Token, Voice};
use companion_overlay::speech::tokens::{self, Enumeration, Read};
use companion_overlay::speech::{
    locale_name, selftest_output, selftest_with, Selftest, SelftestReport,
};

fn job(text: &str) -> Job {
    Job {
        text: text.to_owned(),
        lang: "en-US".to_owned(),
        volume: 1.0,
    }
}

fn start(generation: u64, text: &str) -> Command {
    Command::Start {
        generation,
        job: job(text),
    }
}

#[test]
fn utterances_play_one_after_the_other_in_the_order_they_came() {
    let mut queue = Queue::new();
    assert_eq!(queue.handle(Input::Say(job("A"))), vec![start(1, "A")]);
    assert_eq!(queue.handle(Input::Say(job("B"))), vec![], "B waits");
    assert_eq!(queue.handle(Input::Say(job("C"))), vec![]);
    assert_eq!(queue.handle(Input::Ended(1)), vec![start(2, "B")]);
    assert_eq!(queue.handle(Input::Ended(2)), vec![start(3, "C")]);
    assert_eq!(queue.handle(Input::Ended(3)), vec![]);
    assert_eq!(queue.current(), None);
}

#[test]
fn an_utterance_still_speaking_long_after_it_started_stays_current() {
    // There is no clock in the queue: however long the engine speaks, only
    // its end lets the next one start, and nothing reports an error.
    let mut queue = Queue::new();
    queue.handle(Input::Say(job("A")));
    for _ in 0..100 {
        assert_eq!(queue.handle(Input::Say(job("later"))), vec![]);
    }
    assert_eq!(queue.current(), Some(1), "A runs past any 30 s");
    let next = queue.handle(Input::Ended(1));
    assert_eq!(
        next,
        vec![start(2, "later")],
        "the next starts only at A's end"
    );
}

#[test]
fn a_late_end_of_an_older_generation_is_ignored() {
    let mut queue = Queue::new();
    queue.handle(Input::Say(job("A")));
    queue.handle(Input::Say(job("B")));
    queue.handle(Input::Ended(1));
    assert_eq!(queue.current(), Some(2));
    // A's end reported again, or its failure: B stays current.
    assert_eq!(queue.handle(Input::Ended(1)), vec![]);
    assert_eq!(
        queue.handle(Input::Failed(1, "synthesis-failed".to_owned())),
        vec![],
        "A's failure is not B's"
    );
    assert_eq!(queue.current(), Some(2));
    assert_eq!(queue.handle(Input::Ended(2)), vec![]);
    assert_eq!(queue.current(), None);
}

#[test]
fn a_failure_of_the_current_utterance_is_reported_and_the_next_one_starts() {
    let mut queue = Queue::new();
    queue.handle(Input::Say(job("A")));
    queue.handle(Input::Say(job("B")));
    assert_eq!(
        queue.handle(Input::Failed(1, "synthesis-failed".to_owned())),
        vec![
            Command::Report("synthesis-failed".to_owned()),
            start(2, "B")
        ]
    );
}

#[test]
fn a_report_of_a_generation_that_never_played_changes_nothing() {
    let mut queue = Queue::new();
    assert_eq!(queue.handle(Input::Ended(7)), vec![]);
    queue.handle(Input::Say(job("A")));
    assert_eq!(queue.handle(Input::Ended(2)), vec![]);
    assert_eq!(queue.current(), Some(1));
}

// The self-test.

fn report(bytes: u64) -> SelftestReport {
    SelftestReport {
        voices: vec!["Microsoft David (en-US)".to_owned()],
        voice: Some("Microsoft David".to_owned()),
        app_locale: "en-US".to_owned(),
        text: "Enemy jungler spotted, dragon pit.".to_owned(),
        content_type: "audio/wav".to_owned(),
        bytes,
    }
}

/// The voice count of a test engine.
fn voices(count: usize) -> Result<usize, String> {
    Ok(count)
}

#[test]
fn an_engine_without_voices_skips_the_synthesis_and_passes() {
    let result = selftest_with(
        || Ok(()),
        |_| voices(0),
        |_| panic!("nothing to synthesize with"),
    );
    assert_eq!(result, Ok(Selftest::NoVoices));
    let (lines, code) = selftest_output(result);
    assert_eq!(code, 0);
    assert_eq!(lines[0], "skipped: no voices installed");
}

#[test]
fn every_error_of_the_engine_fails_the_selftest() {
    let activation = selftest_with(
        || Err::<(), _>("Class not registered".to_owned()),
        |_| voices(0),
        |_| Ok(report(1)),
    );
    assert_eq!(activation, Err("Class not registered".to_owned()));
    let listing = selftest_with(
        || Ok(()),
        |_| Err::<usize, _>("access denied".to_owned()),
        |_| Ok(report(1)),
    );
    assert_eq!(listing, Err("access denied".to_owned()));
    let synthesis = selftest_with(
        || Ok(()),
        |_| voices(2),
        |_| Err("synthesis failed".to_owned()),
    );
    assert_eq!(synthesis, Err("synthesis failed".to_owned()));
    let empty = selftest_with(|| Ok(()), |_| voices(2), |_| Ok(report(0)));
    assert!(empty.is_err(), "an empty stream is no speech");
    for failed in [activation, listing, synthesis, empty] {
        let (lines, code) = selftest_output(failed);
        assert_eq!(code, 1);
        assert!(lines.iter().all(|line| !line.starts_with("skipped")));
    }
}

#[test]
fn a_synthesized_callout_passes_with_its_report() {
    // The engine the listing filled in is the one that synthesizes.
    let result = selftest_with(
        || Ok(Vec::new()),
        |listed: &mut Vec<&str>| {
            listed.push("Microsoft David");
            voices(listed.len())
        },
        |listed| {
            assert_eq!(listed, vec!["Microsoft David"]);
            Ok(report(4096))
        },
    );
    let (lines, code) = selftest_output(result);
    assert_eq!(code, 0);
    let json: serde_json::Value = serde_json::from_str(&lines[0]).expect("JSON");
    assert_eq!(json["ok"], true);
    assert_eq!(json["bytes"], 4096);
    assert_eq!(json["appLocale"], "en-US");
}

// The user's UI language as LCIDToLocaleName writes it.

#[test]
fn a_locale_name_is_read_up_to_its_terminating_null() {
    let mut buffer = [0u16; 85];
    for (slot, unit) in buffer.iter_mut().zip("de-DE".encode_utf16()) {
        *slot = unit;
    }
    assert_eq!(locale_name(&buffer, 6).as_deref(), Some("de-DE"));
}

#[test]
fn a_failed_conversion_reads_as_no_locale() {
    let buffer = [0u16; 85];
    assert_eq!(locale_name(&buffer, 0), None);
    assert_eq!(locale_name(&buffer, -1), None);
    assert_eq!(locale_name(&buffer, 1), None, "only the null");
    assert_eq!(locale_name(&buffer[..3], 9), None, "longer than the buffer");
}

// SAPI stream numbers and generations.

#[test]
fn a_late_end_of_an_earlier_stream_maps_to_its_own_generation() {
    let mut queue = Queue::new();
    let mut streams = Streams::default();
    queue.handle(Input::Say(job("A")));
    streams.started(1, 7);
    queue.handle(Input::Say(job("B")));
    let own = streams.generation(7).expect("A's stream");
    assert_eq!(queue.handle(Input::Ended(own)), vec![start(2, "B")]);
    streams.started(2, 8);
    // SAPI reports stream 7's end once more: it is A's generation, which
    // the queue ignores.
    let late = streams.generation(7).expect("a known stream");
    assert_eq!(late, 1);
    assert_eq!(queue.handle(Input::Ended(late)), vec![]);
    assert_eq!(queue.current(), Some(2));
    let own = streams.generation(8).expect("B's stream");
    assert_eq!(queue.handle(Input::Ended(own)), vec![]);
    assert_eq!(queue.current(), None);
}

#[test]
fn an_unknown_stream_maps_to_no_generation() {
    let mut streams = Streams::default();
    assert_eq!(streams.generation(3), None);
    streams.started(1, 3);
    for generation in 2..=20 {
        streams.started(generation, 100 + generation as u32);
    }
    assert_eq!(
        streams.generation(3),
        None,
        "forgotten after sixteen newer streams"
    );
    streams.started(21, 3);
    assert_eq!(
        streams.generation(3),
        Some(21),
        "a reused number is the newer generation's"
    );
}

// Reading a token enumeration.

/// An enumeration of `count` tokens whose `Next` answers as scripted.
struct Scripted {
    count: Result<u32, String>,
    answers: Vec<Result<Option<&'static str>, String>>,
}

impl Enumeration for Scripted {
    type Token = &'static str;

    fn count(&mut self) -> Result<u32, String> {
        self.count.clone()
    }

    fn next(&mut self) -> Result<Option<&'static str>, String> {
        if self.answers.is_empty() {
            return Ok(None);
        }
        self.answers.remove(0)
    }
}

fn scripted(count: u32, answers: Vec<Result<Option<&'static str>, String>>) -> Scripted {
    Scripted {
        count: Ok(count),
        answers,
    }
}

#[test]
fn every_token_is_read_and_exhaustion_is_no_failure() {
    let mut all = scripted(2, vec![Ok(Some("David")), Ok(Some("Zira"))]);
    assert_eq!(
        tokens::read(&mut all),
        Read {
            tokens: vec!["David", "Zira"],
            error: None
        }
    );
    // Fewer than counted: S_FALSE ends the list, as in Chromium's loop.
    let mut short = scripted(3, vec![Ok(Some("David")), Ok(None)]);
    assert_eq!(tokens::read(&mut short).complete(), Ok(vec!["David"]));
    let mut empty = scripted(0, vec![]);
    assert_eq!(tokens::read(&mut empty).complete(), Ok(vec![]));
}

#[test]
fn a_failing_next_is_an_error_not_a_shorter_list() {
    let failure = || Err("0x80004005".to_owned());
    let mut first = scripted(2, vec![failure()]);
    let read = tokens::read(&mut first);
    assert_eq!(read.tokens, Vec::<&str>::new());
    assert_eq!(read.clone().complete(), Err("0x80004005".to_owned()));
    let mut partial = scripted(3, vec![Ok(Some("David")), failure()]);
    let read = tokens::read(&mut partial);
    assert_eq!(read.tokens, vec!["David"], "the speaker keeps what it read");
    assert_eq!(read.complete(), Err("0x80004005".to_owned()));
    let mut count = Scripted {
        count: Err("no count".to_owned()),
        answers: vec![],
    };
    assert_eq!(
        tokens::read(&mut count).complete(),
        Err("no count".to_owned())
    );
}

#[test]
fn a_failing_enumeration_fails_the_selftest_and_never_skips_it() {
    let failure = || Err("0x80004005".to_owned());
    for answers in [vec![failure()], vec![Ok(Some("David")), failure()]] {
        let mut enumeration = scripted(2, answers);
        let result = selftest_with(
            || Ok(()),
            |_| {
                tokens::read(&mut enumeration)
                    .complete()
                    .map(|voices| voices.len())
            },
            |_| Ok(report(4096)),
        );
        assert_eq!(result, Err("0x80004005".to_owned()));
        let (lines, code) = selftest_output(result);
        assert_eq!(code, 1);
        assert!(lines.iter().all(|line| !line.starts_with("skipped")));
    }
    // Only a list that is positively empty skips.
    let mut nothing = scripted(0, vec![]);
    let result = selftest_with(
        || Ok(()),
        |_| {
            tokens::read(&mut nothing)
                .complete()
                .map(|voices| voices.len())
        },
        |_| panic!("nothing to synthesize with"),
    );
    assert_eq!(selftest_output(result).1, 0);
}

// The pure side of SAPI as Chromium drives it.

#[test]
fn the_pages_utterance_is_spoken_at_chromiums_defaults() {
    let speech = sapi::speech(
        "Enemy jungler spotted, dragon pit.",
        sapi::RATE,
        sapi::PITCH,
        1.0,
    );
    assert_eq!(
        speech.text,
        "<pitch absmiddle=\"0\">Enemy jungler spotted, dragon pit.</pitch>"
    );
    assert_eq!(speech.rate, Some(0));
    assert_eq!(speech.volume, Some(100));
}

#[test]
fn rate_pitch_and_volume_map_like_tts_win() {
    let speech = sapi::speech("a", 10.0, 2.0, 0.5);
    assert_eq!(speech.rate, Some(10));
    assert_eq!(speech.text, "<pitch absmiddle=\"10\">a</pitch>");
    assert_eq!(speech.volume, Some(50));
    let low = sapi::speech("a", 0.1, 0.0, 0.999);
    assert_eq!(low.rate, Some(-10));
    assert_eq!(low.text, "<pitch absmiddle=\"-10\">a</pitch>");
    assert_eq!(low.volume, Some(99), "the cast truncates");
    let unset = sapi::speech("a", -1.0, -1.0, -1.0);
    assert_eq!(
        (unset.text.as_str(), unset.rate, unset.volume),
        ("a", None, None)
    );
}

#[test]
fn the_texts_own_markup_becomes_spaces() {
    assert_eq!(
        sapi::speech("a <b> c", sapi::RATE, -1.0, 1.0).text,
        "a  b  c"
    );
}

#[test]
fn a_language_attribute_reads_like_hex_string_to_int() {
    assert_eq!(sapi::language_lcid("409"), 0x409);
    assert_eq!(
        sapi::language_lcid("409;9"),
        0x409,
        "the digits before the first other character"
    );
    assert_eq!(sapi::language_lcid("0x407"), 0x407);
    assert_eq!(sapi::language_lcid("C0A"), 0xC0A);
    assert_eq!(sapi::language_lcid(""), 0);
    assert_eq!(sapi::language_lcid("zz"), 0);
    assert_eq!(
        sapi::language_lcid("12345"),
        0x2345,
        "MAKELCID keeps the low 16 bits"
    );
    assert_eq!(sapi::description_value(0x407), "0407");
    assert_eq!(sapi::description_value(0xC0A), "0C0A");
}

fn token(description: Option<&str>, language: Option<Option<&str>>) -> Token {
    Token {
        description: description.map(str::to_owned),
        language: language.map(|value| value.map(str::to_owned)),
    }
}

#[test]
fn the_voices_are_the_tokens_with_a_description_and_attributes() {
    let tokens = [
        token(Some("Microsoft Hedda"), Some(Some("407"))),
        token(None, Some(Some("409"))),
        token(Some("No attributes"), None),
        token(Some("No language"), Some(None)),
        token(Some("Microsoft Zira"), Some(Some("409;9"))),
        token(Some("Unknown LCID"), Some(Some("1"))),
    ];
    let locale = |lcid: u32| match lcid {
        0x407 => Some("de-DE".to_owned()),
        0x409 => Some("en-US".to_owned()),
        _ => None,
    };
    let voice = |name: &str, lang: &str, token: usize| Voice {
        name: name.to_owned(),
        lang: lang.to_owned(),
        token,
    };
    assert_eq!(
        sapi::voices(&tokens, locale),
        vec![
            voice("Microsoft Hedda", "de-DE", 0),
            voice("No language", "", 3),
            voice("Microsoft Zira", "en-US", 4),
            voice("Unknown LCID", "", 5),
        ]
    );
}

#[test]
fn a_voice_is_set_by_the_first_token_with_its_name() {
    let tokens = [
        token(Some("Twin"), None),
        token(Some("Twin"), Some(Some("409"))),
        token(Some("Other"), Some(Some("407"))),
    ];
    assert_eq!(sapi::token_named(&tokens, "Twin"), Some(0));
    assert_eq!(sapi::token_named(&tokens, "Other"), Some(2));
    assert_eq!(sapi::token_named(&tokens, "Missing"), None);
    assert_eq!(
        sapi::token_named(&tokens, ""),
        None,
        "no name sets no voice"
    );
}
