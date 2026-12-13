//! The voice callouts through the shell: the page part of
//! `tests/golden/overlay_callouts.json` (the real overlay page in jsdom with
//! a recording speech engine, tools/oracle/cases/overlay_callouts.mjs)
//! replayed through the store's production path with a speaker that records,
//! and the rules the shell adds around it: which speaker it has, the
//! settings it reads at each callout, the engine's late errors.

mod common;
mod jungler_replay;

use std::sync::{Arc, Mutex};

use companion_core::overlay::callouts::VOLUME;
use companion_core::overlay::jungler_page::Body;
use companion_ipc::events::EventName;
use companion_overlay::app::receive_event;
use companion_overlay::speech::{Silent, Speaker};
use companion_overlay::store::OverlayState;
use jungler_replay::{event, Clock, Host, Run};
use serde_json::{json, Value};

/// The page's wall clock at the start of every case.
const ORACLE_NOW_MS: f64 = 1_700_000_000_000.0;
const SENSOR: f64 = 1_700_000_000.0;

/// One utterance the shell handed the speaker.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    text: String,
    lang: String,
    volume: f32,
}

/// A speaker that records every utterance; `throws` makes it refuse each one
/// the way a `speak` that throws does.
#[derive(Default)]
struct Recorder {
    said: Mutex<Vec<Said>>,
    throws: bool,
}

impl Speaker for Recorder {
    fn say(&self, text: &str, lang: &str, volume: f32) -> Result<(), String> {
        self.said.lock().expect("said").push(Said {
            text: text.to_owned(),
            lang: lang.to_owned(),
            volume,
        });
        if self.throws {
            Err("no voice".to_owned())
        } else {
            Ok(())
        }
    }
}

impl Recorder {
    fn take(&self) -> Vec<Said> {
        std::mem::take(&mut *self.said.lock().expect("said"))
    }
}

struct PageCase {
    id: String,
    setup: Value,
    ops: Vec<Value>,
    records: Vec<Value>,
}

fn page_cases() -> Vec<PageCase> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../companion-core/tests/golden/overlay_callouts.json");
    let golden: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("golden file")).expect("JSON");
    assert_eq!(golden["module"], "overlay_callouts");
    golden["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .filter(|case| case["args"][0] == "page")
        .map(|case| PageCase {
            id: case["id"].as_str().expect("id").to_owned(),
            setup: case["args"][2].clone(),
            ops: case["args"][3].as_array().expect("ops").clone(),
            records: case["result"].as_array().expect("records").clone(),
        })
        .collect()
}

/// The speech note of the card as it is built now.
fn note(run: &Run) -> Option<String> {
    note_of(&run.state)
}

/// The speech note of a store's jungler card as it is built now.
fn note_of(state: &OverlayState) -> Option<String> {
    match &state.jungler().node().content.as_ref()?.body {
        Body::Tracking(tracking) => tracking.speech.clone(),
        Body::State { .. } => None,
    }
}

/// A case's store on the page's clocks, with a recording speaker unless the
/// page has no engine.
fn run_of(setup: &Value) -> (Run, Arc<Recorder>) {
    let mut run = Run::with_clock(setup, Clock::with_wall(ORACLE_NOW_MS));
    let recorder = Arc::new(Recorder {
        said: Mutex::new(Vec::new()),
        throws: setup["speech"] == "throws",
    });
    if setup["speech"] != "missing" {
        run.state
            .set_speaker(Some(Arc::clone(&recorder) as Arc<dyn Speaker>));
    }
    run.rebuilt();
    (run, recorder)
}

/// One op of the case. The host's answer goes to the store as it came: the
/// stamps of its sighting are the page's.
fn play(run: &mut Run, op: &Value) {
    match op["op"].as_str().expect("op") {
        "hydrate" => {
            let id = run.host.request(op["call"].as_u64().expect("call"));
            let mut payload = op["payload"].clone();
            payload["observedAtUnixMs"] =
                json!(run.clock.wall() - op["stamp"].as_f64().unwrap_or(0.0));
            run.state.commit_jungler_snapshot(id, Ok(payload));
        }
        "hydrateFail" => {
            let id = run.host.request(op["call"].as_u64().expect("call"));
            run.state
                .commit_jungler_snapshot(id, Err("offline".to_owned()));
        }
        "speechError" => run.state.speech_error(op["error"].as_str()),
        _ => run.apply(op),
    }
}

#[test]
fn the_page_cases_reproduce_the_js_golden() {
    let cases = page_cases();
    assert_eq!(cases.len(), 18);
    let mut spoken = 0;
    for case in cases {
        let (mut run, recorder) = run_of(&case.setup);
        assert_eq!(case.ops.len(), case.records.len(), "{}", case.id);
        for (index, (op, record)) in case.ops.iter().zip(&case.records).enumerate() {
            let place = format!("{} op {index} ({})", case.id, op["op"]);
            play(&mut run, op);
            let said = recorder.take();
            let calls = record["calls"].as_array().expect("calls");
            assert_eq!(said.len(), calls.len(), "{place}: {said:?} vs {calls:?}");
            for (said, call) in said.iter().zip(calls) {
                // Only `speak`: the page never cancels, pauses or resumes.
                assert_eq!(call["call"], "speak", "{place}");
                let utterance = &call["utterance"];
                assert_eq!(utterance["text"], said.text, "{place}: text");
                assert_eq!(utterance["assigned"]["lang"], said.lang, "{place}: lang");
                assert_eq!(utterance["order"], json!(["lang", "onerror"]), "{place}");
                assert_eq!(
                    said.volume, VOLUME,
                    "{place}: the page's volume is the default"
                );
                spoken += 1;
            }
            assert_eq!(json!(note(&run)), record["note"], "{place}: note");
            assert_eq!(json!(run.rebuilt()), record["rebuilt"], "{place}: rebuilt");
            assert_eq!(
                json!(run.state.jungler().node().hidden),
                record["hidden"],
                "{place}: hidden"
            );
        }
    }
    assert!(spoken > 80, "the golden speaks {spoken} times");
}

// ---------------------------------------------------------------------------
// The shell's own rules, on a store fed through `receive_event`.

fn snapshot(revision: u64, wall: f64, extra: Value) -> Value {
    let mut payload = json!({
        "schemaVersion": 1, "revision": revision, "sessionKey": "g1", "gameTime": 600,
        "status": "tracking", "reason": null,
        "config": { "enabled": true, "heatmapEnabled": true, "calloutsEnabled": true, "lostAfterSeconds": 15 },
        "observedAtUnixMs": wall, "geometry": null, "jungler": null, "probability": null,
        "sighting": {
            "type": "jungler_sighting", "champion": "Hecarim", "location": "Dragon Pit", "region": "river",
            "unseen_s": 20, "game_time": 600, "timestamp": SENSOR + revision as f64, "reason": "appeared",
        },
    });
    if let (Some(target), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    payload
}

struct Shell {
    state: OverlayState,
    clock: Clock,
    host: Host,
    recorder: Arc<Recorder>,
}

impl Shell {
    fn new() -> Self {
        let clock = Clock::with_wall(ORACLE_NOW_MS);
        let mut state = OverlayState::new()
            .with_page_clock(clock.page_clock())
            .with_wall_clock(clock.wall_clock());
        state.apply_control_snapshot(&json!({ "enabled": true, "revision": 0 }));
        let recorder = Arc::new(Recorder::default());
        state.set_speaker(Some(Arc::clone(&recorder) as Arc<dyn Speaker>));
        Self {
            state,
            clock,
            host: Host::default(),
            recorder,
        }
    }

    fn send(&mut self, name: EventName, payload: Value) {
        receive_event(&mut self.state, &event(name, payload), None, &self.host);
    }

    fn tracker(&mut self, revision: u64, extra: Value) {
        let wall = self.clock.wall();
        self.send(EventName::JungleTracker, snapshot(revision, wall, extra));
    }

    fn stored(&mut self, key: &str, value: Value) {
        self.send(
            EventName::AppStorageChanged,
            json!({ "key": key, "value": value, "sourceId": "main" }),
        );
    }
}

#[test]
fn a_callout_reaches_the_speaker_with_the_pages_text_language_and_full_volume() {
    let mut shell = Shell::new();
    shell.tracker(1, json!({}));
    assert_eq!(
        shell.recorder.take(),
        vec![Said {
            text: "Enemy jungler spotted, dragon pit.".to_owned(),
            lang: "en-US".to_owned(),
            volume: 1.0,
        }]
    );
    // The same alert in a later snapshot is not said again.
    shell.tracker(
        2,
        json!({ "sighting": snapshot(1, 0.0, json!({}))["sighting"] }),
    );
    assert_eq!(shell.recorder.take(), vec![]);
}

#[test]
fn a_settings_change_mid_game_applies_to_the_next_callout() {
    let mut shell = Shell::new();
    shell.stored("uiLang_v1", json!("es"));
    shell.tracker(1, json!({}));
    let spanish = shell.recorder.take();
    assert_eq!(spanish[0].lang, "es-ES");
    assert_eq!(
        spanish[0].text,
        "Jungla enemigo visto en el foso del dragón."
    );
    // The master switch is read at the callout.
    shell.send(
        EventName::OverlayControl,
        json!({ "enabled": false, "revision": 1 }),
    );
    shell.tracker(2, json!({}));
    assert_eq!(shell.recorder.take(), vec![]);
    shell.send(
        EventName::OverlayControl,
        json!({ "enabled": true, "revision": 2 }),
    );
    shell.stored("uiLang_v1", json!("fr"));
    shell.tracker(3, json!({}));
    assert_eq!(shell.recorder.take()[0].lang, "fr-FR");
    // The tracker's switches come with the snapshot.
    shell.tracker(
        4,
        json!({ "config": { "enabled": true, "heatmapEnabled": true, "calloutsEnabled": false, "lostAfterSeconds": 15 } }),
    );
    assert_eq!(shell.recorder.take(), vec![]);
    shell.tracker(5, json!({}));
    assert_eq!(shell.recorder.take().len(), 1);
}

#[test]
fn a_profile_that_hides_the_jungler_silences_its_callouts() {
    let mut shell = Shell::new();
    shell.stored(
        "overlayProfiles_v1",
        json!(r#"{"defaultLayout":{"hidden":["jungler"]}}"#),
    );
    shell.tracker(1, json!({}));
    assert_eq!(
        shell.recorder.take(),
        vec![],
        "a hidden module says nothing"
    );
    // The alert counts as handled while hidden, like the master switch: it is
    // not said late once the module returns, only the next sighting is.
    shell.stored("overlayProfiles_v1", Value::Null);
    shell.tracker(
        2,
        json!({ "sighting": snapshot(1, 0.0, json!({}))["sighting"] }),
    );
    assert_eq!(shell.recorder.take(), vec![]);
    shell.tracker(3, json!({}));
    assert_eq!(shell.recorder.take().len(), 1);
    // Another hidden module leaves the callouts alone.
    shell.stored(
        "overlayProfiles_v1",
        json!(r#"{"defaultLayout":{"hidden":["timers"]}}"#),
    );
    shell.tracker(4, json!({}));
    assert_eq!(shell.recorder.take().len(), 1);
}

#[test]
fn the_stored_tracker_config_is_not_what_silences_a_callout() {
    let mut shell = Shell::new();
    // The backend owns jungleTracker_v1; the page reads the switches of the
    // snapshot, which the backend sends again after every change.
    shell.stored(
        "jungleTracker_v1",
        json!(r#"{"enabled":true,"heatmapEnabled":true,"calloutsEnabled":false,"lostAfterSeconds":15}"#),
    );
    shell.tracker(1, json!({}));
    assert_eq!(shell.recorder.take().len(), 1);
}

#[test]
fn the_start_snapshot_is_remembered_and_never_spoken() {
    let mut shell = Shell::new();
    shell.state.connect_jungler();
    let id = shell.state.take_jungler_requests()[0];
    let wall = shell.clock.wall();
    shell
        .state
        .commit_jungler_snapshot(id, Ok(snapshot(1, wall, json!({}))));
    assert_eq!(shell.recorder.take(), vec![], "the answer to the request");
    // The same sighting as a live event later is the same alert.
    shell.tracker(
        2,
        json!({ "sighting": snapshot(1, 0.0, json!({}))["sighting"] }),
    );
    assert_eq!(shell.recorder.take(), vec![]);
    // A new one is said.
    shell.tracker(3, json!({}));
    assert_eq!(shell.recorder.take().len(), 1);
}

#[test]
fn an_engine_error_shows_on_the_card_until_a_callout_succeeds() {
    let mut shell = Shell::new();
    shell.stored(
        "overlayHold_v1",
        json!(r#"{"jungler":{"mode":"always","key":"Tab"}}"#),
    );
    shell.tracker(1, json!({}));
    assert!(shell.state.jungler().node().content.is_some(), "card");
    assert_eq!(note_of(&shell.state), None);
    let built = shell.state.jungler().node().rebuilds;
    shell.state.speech_error(Some("interrupted"));
    assert_eq!(
        shell.state.jungler().node().rebuilds,
        built,
        "an interruption is no failure"
    );
    shell.state.speech_error(Some("audio-hardware"));
    assert_eq!(
        note_of(&shell.state).as_deref(),
        Some("Voice callout failed: audio-hardware")
    );
    shell.tracker(2, json!({}));
    assert!(shell.state.jungler().node().content.is_some(), "card");
    assert_eq!(note_of(&shell.state), None);
}

#[test]
fn without_a_speaker_nothing_is_said_and_the_card_says_why() {
    let mut shell = Shell::new();
    shell.state.set_speaker(None);
    shell.stored(
        "overlayHold_v1",
        json!(r#"{"jungler":{"mode":"always","key":"Tab"}}"#),
    );
    shell.tracker(1, json!({}));
    assert_eq!(shell.recorder.take(), vec![]);
    assert_eq!(
        note_of(&shell.state).as_deref(),
        Some("Voice callouts unavailable: this system has no speech synthesis.")
    );
}

#[test]
fn a_store_starts_with_a_silent_speaker_and_a_ready_engine() {
    // The preview and every store that is not the pipe's: callouts are
    // decided and dropped, the card shows no speech note.
    let mut shell = Shell::new();
    shell.state = OverlayState::new()
        .with_page_clock(shell.clock.page_clock())
        .with_wall_clock(shell.clock.wall_clock());
    shell
        .state
        .apply_control_snapshot(&json!({ "enabled": true, "revision": 0 }));
    shell.stored(
        "overlayHold_v1",
        json!(r#"{"jungler":{"mode":"always","key":"Tab"}}"#),
    );
    shell.tracker(1, json!({}));
    let card = shell.state.jungler().node().content.clone().expect("card");
    assert!(matches!(&card.body, Body::Tracking(tracking) if tracking.speech.is_none()));
    // Setting the same kind of speaker again changes nothing on the card.
    let built = shell.state.jungler().node().rebuilds;
    shell.state.set_speaker(Some(Arc::new(Silent)));
    assert_eq!(shell.state.jungler().node().rebuilds, built);
    assert_eq!(
        shell.recorder.take(),
        vec![],
        "the recorder is not this store's"
    );
}

#[cfg(not(windows))]
#[test]
fn the_system_has_no_speaker_off_windows() {
    let speaker = companion_overlay::speech::system(Arc::new(|_| {}), None);
    assert!(speaker.is_none());
}

#[test]
fn recorded_clips_answer_only_their_own_text_and_stay_in_their_folder() {
    use companion_overlay::speech::clips::Clips;
    use std::path::Path;
    let folder = Path::new("voice");
    let clips = Clips::parse(
        folder,
        r#"{
            "Dragon Pit": { "file": "dragon-pit.wav", "text": "Enemy jungler spotted, dragon pit." },
            "Escape": { "file": "../outside.wav", "text": "Enemy jungler spotted, outside." },
            "Absolute": { "file": "C:\\evil.wav", "text": "Enemy jungler spotted, absolute." },
            "Not audio": { "file": "notes.txt", "text": "Enemy jungler spotted, notes." },
            "No text": { "file": "baron-pit.wav" }
        }"#,
    );
    assert_eq!(
        clips.clip("Enemy jungler spotted, dragon pit."),
        Some(folder.join("dragon-pit.wav").as_path())
    );
    // Another language or wording speaks through the system voice.
    assert_eq!(
        clips.clip("Jungla enemigo visto en el foso del dragón."),
        None
    );
    for text in [
        "Enemy jungler spotted, outside.",
        "Enemy jungler spotted, absolute.",
        "Enemy jungler spotted, notes.",
    ] {
        assert_eq!(clips.clip(text), None, "{text}");
    }
    assert!(Clips::parse(folder, "{broken").is_empty());
    assert!(Clips::read(Path::new("does-not-exist")).is_empty());
}
