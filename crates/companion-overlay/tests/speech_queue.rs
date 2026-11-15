//! The order of the speech thread without an engine: one utterance at a time,
//! each player's reports tagged with its generation, a report of a given-up
//! or finished generation changing nothing; and the self-test's decision
//! between a synthesized callout, a machine without voices and a failure.

use std::time::Duration;

use companion_overlay::speech::playback::{Command, Input, Job, Queue};
use companion_overlay::speech::{
    locale_name, selftest_output, selftest_with, Selftest, SelftestReport,
};

const LIMIT: Duration = Duration::from_secs(30);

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

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn utterances_play_one_after_the_other_in_the_order_they_came() {
    let mut queue = Queue::new(LIMIT);
    assert_eq!(
        queue.handle(Input::Say(job("A")), at(0)),
        vec![start(1, "A")]
    );
    assert_eq!(queue.handle(Input::Say(job("B")), at(1)), vec![], "B waits");
    assert_eq!(queue.handle(Input::Say(job("C")), at(1)), vec![]);
    assert_eq!(
        queue.handle(Input::Ended(1), at(3)),
        vec![Command::Close(1), start(2, "B")]
    );
    assert_eq!(
        queue.handle(Input::Ended(2), at(5)),
        vec![Command::Close(2), start(3, "C")]
    );
    assert_eq!(
        queue.handle(Input::Ended(3), at(7)),
        vec![Command::Close(3)]
    );
    assert_eq!(queue.current(), None);
    assert_eq!(queue.deadline(), None);
}

#[test]
fn a_late_completion_of_a_given_up_utterance_cannot_end_the_next() {
    let mut queue = Queue::new(LIMIT);
    queue.handle(Input::Say(job("A")), at(0));
    queue.handle(Input::Say(job("B")), at(1));
    // A reports nothing within its limit: it is stopped, reported, B starts.
    assert_eq!(queue.handle(Input::Tick, at(29)), vec![], "not yet");
    assert_eq!(
        queue.handle(Input::Tick, at(30)),
        vec![
            Command::Close(1),
            Command::Report("audio-hardware".to_owned()),
            start(2, "B"),
        ]
    );
    // A's player reports after all: B stays current until its own end.
    assert_eq!(queue.handle(Input::Ended(1), at(31)), vec![]);
    assert_eq!(queue.current(), Some(2));
    assert_eq!(
        queue.handle(Input::Failed(1, "audio-hardware".to_owned()), at(31)),
        vec![],
        "A's failure is not B's"
    );
    assert_eq!(queue.current(), Some(2));
    assert_eq!(
        queue.deadline(),
        Some(at(60)),
        "B's limit counts from its start"
    );
    assert_eq!(
        queue.handle(Input::Ended(2), at(33)),
        vec![Command::Close(2)]
    );
}

#[test]
fn a_completion_reported_twice_starts_nothing_twice() {
    let mut queue = Queue::new(LIMIT);
    queue.handle(Input::Say(job("A")), at(0));
    queue.handle(Input::Say(job("B")), at(0));
    queue.handle(Input::Ended(1), at(2));
    assert_eq!(queue.handle(Input::Ended(1), at(2)), vec![]);
    assert_eq!(queue.current(), Some(2));
}

#[test]
fn a_failure_of_the_current_utterance_is_reported_and_the_next_one_starts() {
    let mut queue = Queue::new(LIMIT);
    queue.handle(Input::Say(job("A")), at(0));
    queue.handle(Input::Say(job("B")), at(0));
    assert_eq!(
        queue.handle(Input::Failed(1, "synthesis-failed".to_owned()), at(0)),
        vec![
            Command::Close(1),
            Command::Report("synthesis-failed".to_owned()),
            start(2, "B"),
        ]
    );
}

#[test]
fn a_report_of_a_generation_that_never_played_changes_nothing() {
    let mut queue = Queue::new(LIMIT);
    assert_eq!(queue.handle(Input::Ended(7), at(0)), vec![]);
    assert_eq!(queue.handle(Input::Tick, at(100)), vec![]);
    queue.handle(Input::Say(job("A")), at(0));
    assert_eq!(queue.handle(Input::Ended(2), at(1)), vec![]);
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

/// The voices of a test engine.
fn voices(count: usize) -> Result<Vec<String>, String> {
    Ok((0..count).map(|index| format!("voice {index}")).collect())
}

#[test]
fn an_engine_without_voices_skips_the_synthesis_and_passes() {
    let result = selftest_with(
        || Ok(()),
        |_| voices(0),
        |_, _| panic!("nothing to synthesize with"),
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
        |_, _| Ok(report(1)),
    );
    assert_eq!(activation, Err("Class not registered".to_owned()));
    let listing = selftest_with(
        || Ok(()),
        |_| Err::<Vec<String>, _>("access denied".to_owned()),
        |_, _| Ok(report(1)),
    );
    assert_eq!(listing, Err("access denied".to_owned()));
    let synthesis = selftest_with(
        || Ok(()),
        |_| voices(2),
        |_, _| Err("synthesis failed".to_owned()),
    );
    assert_eq!(synthesis, Err("synthesis failed".to_owned()));
    let empty = selftest_with(|| Ok(()), |_| voices(2), |_, _| Ok(report(0)));
    assert!(empty.is_err(), "an empty stream is no speech");
    for failed in [activation, listing, synthesis, empty] {
        let (lines, code) = selftest_output(failed);
        assert_eq!(code, 1);
        assert!(lines.iter().all(|line| !line.starts_with("skipped")));
    }
}

#[test]
fn a_synthesized_callout_passes_with_its_report() {
    let result = selftest_with(
        || Ok(()),
        |_| voices(1),
        |_, found| {
            assert_eq!(
                found.len(),
                1,
                "the synthesis gets the voices the engine listed"
            );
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
