//! Tests for the pure settings model: the sub-tab selection is replayed
//! against `tests/golden/settings.json` (recorded from the running
//! ui/main.js); search, the game-config status texts, the backup modes, the
//! onboarding focus trap and the supplemental texts are pinned by unit tests.
//! The game-config click flow itself is replayed against the same golden file
//! in the companion-app tests, where the backend seam lives.

mod common;

use common::{assert_json_close, load_golden};
use companion_core::champs_model::rec_region;
use companion_core::i18n::Lang;
use companion_core::settings_model::{
    about_build_label, apply_status, check_step, export_filename, exported_status, extra_text,
    failed_backup_status, failed_status, filter_cards, focus_trap, found_status, import_args,
    import_mode, imported_label, imported_status, js_string, onboarding_visible, push_log_line,
    resolve_saved_subtab, restored_status, search_status_text, subtab_key_target, trap_key,
    window_mode_key, BackupTone, BusyGate, CheckStep, ConfigTone, ImportMode, SearchStatus,
    SettingsSubtab, TrapKey, LANGUAGES, REGIONS,
};
use serde_json::{json, Value};

fn opt_str(value: &Value) -> Option<&str> {
    value.as_str()
}

/// The sub-tab block of main.js on the model: the same state, the same
/// snapshot shape the oracle records.
struct Subtabs {
    active: SettingsSubtab,
    stored: Option<String>,
    focused: Option<SettingsSubtab>,
}

impl Subtabs {
    fn boot(seed: &Value) -> Self {
        let get = |key: &str| seed.get(key).and_then(opt_str);
        let active = resolve_saved_subtab(
            get("settingsSubtab_v3"),
            get("settingsSubtab_v2"),
            get("settingsSubtab_v1"),
        );
        Self {
            active,
            stored: Some(active.as_str().to_owned()),
            focused: None,
        }
    }

    fn select(&mut self, subtab: SettingsSubtab) {
        self.active = subtab;
        self.stored = Some(subtab.as_str().to_owned());
    }

    fn snapshot(&self) -> Value {
        json!({
            "active": [self.active.as_str()],
            "selected": SettingsSubtab::ALL.map(|tab| if tab == self.active { "true" } else { "false" }),
            "tabIndex": SettingsSubtab::ALL.map(|tab| if tab == self.active { 0 } else { -1 }),
            "hidden": SettingsSubtab::ALL.map(|tab| tab != self.active),
            "stored": self.stored,
            "focused": self.focused.map(SettingsSubtab::as_str),
        })
    }
}

#[test]
fn subtab_selection_reproduces_the_main_js_golden() {
    let cases = load_golden("settings");
    let mut replayed = 0;
    for case in cases.iter().filter(|case| case.args[0]["op"] == "subtabs") {
        assert_eq!(
            case.function, "Date.__settingsOracle",
            "case {} records the settings oracle dispatcher",
            case.id
        );
        let spec = &case.args[0];
        let mut tabs = Subtabs::boot(&spec["seed"]);
        let mut snapshots = vec![tabs.snapshot()];
        for step in spec["steps"].as_array().expect("steps list") {
            let name = |step: &Value| {
                SettingsSubtab::from_name(step["name"].as_str().expect("step names a tab"))
                    .expect("a known tab")
            };
            match step["op"].as_str().expect("step op") {
                "focus" => {
                    tabs.focused = Some(name(step));
                    snapshots.push(tabs.snapshot());
                }
                "click" => {
                    tabs.select(name(step));
                    snapshots.push(tabs.snapshot());
                }
                "key" => {
                    let key = step["key"].as_str().expect("key name");
                    let repeat = step["repeat"].as_bool().unwrap_or(false);
                    let target = subtab_key_target(key, tabs.focused, repeat);
                    if let Some(target) = target {
                        tabs.select(target);
                        tabs.focused = Some(target);
                    }
                    let mut snapshot = tabs.snapshot();
                    snapshot["prevented"] = json!(target.is_some());
                    snapshots.push(snapshot);
                }
                other => panic!("unknown step op {other}"),
            }
        }
        assert_json_close(&Value::Array(snapshots), &case.result);
        replayed += 1;
    }
    assert!(
        replayed >= 20,
        "the golden file must carry the sub-tab cases, replayed {replayed}"
    );
}

#[test]
fn diagnostic_log_puts_the_newest_line_on_top_and_cuts_the_oldest() {
    let first = push_log_line("", "10:00:00", "one");
    assert_eq!(first, "[10:00:00] one\n");
    assert_eq!(
        push_log_line(&first, "10:00:01", "two"),
        "[10:00:01] two\n[10:00:00] one\n"
    );
    // Past 8000 characters the log is cut down to the newest 6000.
    let long = "x".repeat(8000);
    let cut = push_log_line(&long, "t", "new");
    assert_eq!(cut.chars().count(), 6000);
    assert!(cut.starts_with("[t] new\n"));
    // Exactly at the limit nothing is cut.
    let at_limit = push_log_line(&"y".repeat(8000 - "[t] a\n".len()), "t", "a");
    assert_eq!(at_limit.chars().count(), 8000);
    // One character over the limit cuts.
    let over = push_log_line(&"y".repeat(8001 - "[t] a\n".len()), "t", "a");
    assert_eq!(over.chars().count(), 6000);
}

/// The old log counts and cuts UTF-16 code units (`textContent.length`,
/// `slice(0, 6000)`), so a character outside the BMP weighs two.
#[test]
fn diagnostic_log_counts_and_cuts_in_utf16_units() {
    let units = |text: &str| text.encode_utf16().count();
    // 3997 emoji plus the 6-unit prefix are exactly 8000 units: no cut, even
    // though the character count is far below the limit either way.
    let at_limit = push_log_line(&"\u{1F600}".repeat(3997), "t", "a");
    assert_eq!(units(&at_limit), 8000);
    assert!(at_limit.ends_with('\u{1F600}'));
    // One more emoji passes 8000 units (4000 characters only): cut to 6000.
    let over = push_log_line(&"\u{1F600}".repeat(3998), "t", "a");
    assert_eq!(units(&over), 6000);
    // The cut lands between two emoji: both halves of every kept pair survive.
    assert!(over.ends_with('\u{1F600}'));
    assert!(!over.contains('\u{FFFD}'));
}

/// `slice(0, 6000)` may halve a surrogate pair; the DOM then shows the
/// replacement character for the lone half, in the same single unit.
#[test]
fn diagnostic_log_shows_a_halved_pair_as_the_replacement_character() {
    // The 7-unit prefix puts the high half of an emoji on unit 5999, the last
    // one kept; its low half is unit 6000, the first one cut.
    let cut = push_log_line(&"\u{1F600}".repeat(3998), "t", "ab");
    assert_eq!(cut.encode_utf16().count(), 6000);
    assert!(
        cut.ends_with('\u{FFFD}'),
        "the halved pair renders as U+FFFD"
    );
    assert_eq!(cut.matches('\u{FFFD}').count(), 1);
}

#[test]
fn subtab_names_and_order_match_the_markup() {
    assert_eq!(
        SettingsSubtab::ALL.map(SettingsSubtab::as_str),
        ["overlay", "appear", "app"],
        "DOM order of #settings-subtabs"
    );
    assert_eq!(
        SettingsSubtab::from_name("appear"),
        Some(SettingsSubtab::Appear)
    );
    assert_eq!(SettingsSubtab::from_name("Appear"), None);
    assert_eq!(SettingsSubtab::App.i18n_key(), "settings.subtab.app");
}

#[test]
fn search_hides_cards_without_the_query_and_counts_the_rest() {
    let cards = ["Region filter", "Language", "Game config check"].map(String::from);

    let all = filter_cards("", &cards);
    assert_eq!(all.hidden, [false, false, false]);
    assert!(!all.show_clear, "an empty query hides the clear button");
    assert_eq!(all.status, SearchStatus::Idle);

    let one = filter_cards("  LANG ", &cards);
    assert_eq!(one.hidden, [true, false, true], "trimmed, case-insensitive");
    assert!(one.show_clear);
    assert_eq!(
        one.status,
        SearchStatus::Matches {
            visible: 1,
            total: 3
        }
    );

    let none = filter_cards("zzz", &cards);
    assert_eq!(none.hidden, [true, true, true]);
    assert_eq!(none.status, SearchStatus::NoMatches);

    assert_eq!(
        filter_cards("x", &[] as &[String]).status,
        SearchStatus::NoMatches,
        "a query without any card matches nothing"
    );
}

#[test]
fn search_trims_like_the_js_string_and_lowercases_unicode() {
    let cards = ["Spiel-Konfiguration ÄÖÜ".to_owned()];
    // U+0085 is white space to Rust but not to String.prototype.trim: it
    // stays part of the query and so matches nothing.
    assert_eq!(
        filter_cards("\u{85}spiel", &cards).status,
        SearchStatus::NoMatches
    );
    // U+FEFF and U+00A0 are trimmed by JS.
    assert_eq!(
        filter_cards("\u{feff}\u{a0}spiel\u{a0}", &cards).status,
        SearchStatus::Matches {
            visible: 1,
            total: 1
        }
    );
    assert_eq!(
        filter_cards("äöü", &cards).status,
        SearchStatus::Matches {
            visible: 1,
            total: 1
        }
    );
    // Only whitespace is no query at all.
    assert_eq!(filter_cards("   ", &cards).status, SearchStatus::Idle);
}

#[test]
fn search_status_texts_come_from_the_dictionary() {
    assert_eq!(search_status_text(SearchStatus::Idle, Lang::En), "");
    assert_eq!(
        search_status_text(
            SearchStatus::Matches {
                visible: 2,
                total: 5
            },
            Lang::En
        ),
        "2 of 5 cards match"
    );
    assert_eq!(
        search_status_text(
            SearchStatus::Matches {
                visible: 2,
                total: 5
            },
            Lang::De
        ),
        "2 von 5 Karten stimmen überein"
    );
    assert_eq!(
        search_status_text(SearchStatus::NoMatches, Lang::En),
        "No matches in this section"
    );
}

#[test]
fn window_mode_keys_accept_only_exact_numbers() {
    for (mode, key) in [
        (json!(0), "settings.windowMode.fullscreen"),
        (json!(1), "settings.windowMode.windowed"),
        (json!(2), "settings.windowMode.borderless"),
        (json!(1.0), "settings.windowMode.windowed"),
        (Value::Null, "champ.unknown"),
        (json!("2"), "champ.unknown"),
        (json!(3), "champ.unknown"),
        (json!(-1), "champ.unknown"),
        (json!(true), "champ.unknown"),
        (json!([1]), "champ.unknown"),
    ] {
        assert_eq!(window_mode_key(&mode), key, "{mode}");
    }
}

#[test]
fn js_string_follows_string_of_a_json_value() {
    for (value, text) in [
        (json!("yes"), "yes"),
        (Value::Null, "null"),
        (json!(true), "true"),
        (json!(false), "false"),
        (json!(7), "7"),
        (json!(1.5), "1.5"),
        (json!({"a": 1}), "[object Object]"),
        (json!([1, null, "x"]), "1,,x"),
    ] {
        assert_eq!(js_string(&value), text, "{value}");
    }
}

#[test]
fn config_status_texts_and_tones() {
    let found = found_status(&json!(2));
    assert_eq!(
        found.render(Lang::En),
        "Config found. Current mode: Borderless"
    );
    assert_eq!(found.color(), "var(--state-success)");
    assert_eq!(found.tone, Some(ConfigTone::Success));

    let unknown = found_status(&Value::Null);
    assert_eq!(
        unknown.render(Lang::En),
        "Config found. Current mode: Unknown"
    );

    let failed = failed_status("read-only");
    assert_eq!(
        failed.render(Lang::En),
        "Game config action failed: read-only"
    );
    assert_eq!(failed.color(), "var(--state-danger)");

    assert_eq!(
        restored_status().render(Lang::En),
        "Original config restored. Restart League to apply it."
    );
    assert_eq!(
        companion_core::settings_model::busy_status().color(),
        "",
        "the busy status carries no tone"
    );
    // A status keeps its keys: the same status re-renders in another language
    // without any command (the stored status of the config card).
    assert!(found.render(Lang::De).starts_with("Konfiguration gefunden"));
}

#[test]
fn check_asks_the_window_mode_only_after_an_explicit_true() {
    assert!(matches!(check_step(&json!(true)), CheckStep::AskMode));
    let CheckStep::Done(missing) = check_step(&json!(false)) else {
        panic!("false ends the check")
    };
    assert_eq!(missing.render(Lang::En), "League config not found.");
    assert_eq!(missing.tone, Some(ConfigTone::Danger));
    for answer in [json!("yes"), Value::Null, json!(1)] {
        let CheckStep::Done(failed) = check_step(&answer) else {
            panic!("a non-boolean answer is no proof of a config: {answer}")
        };
        assert_eq!(
            failed.render(Lang::En),
            format!("Game config action failed: {}", js_string(&answer))
        );
    }
}

#[test]
fn apply_maps_true_false_and_everything_else() {
    assert_eq!(
        apply_status(&json!(true)).render(Lang::En),
        "Borderless mode saved. Restart League to apply it."
    );
    assert_eq!(
        apply_status(&json!(false)).render(Lang::En),
        "League is already configured for borderless mode."
    );
    assert_eq!(
        apply_status(&Value::Null).render(Lang::En),
        "Game config action failed: null"
    );
}

#[test]
fn busy_gate_admits_one_action_at_a_time() {
    let gate = BusyGate::default();
    assert!(!gate.is_busy());
    assert!(gate.try_enter());
    assert!(gate.is_busy());
    assert!(
        !gate.try_enter(),
        "a second action while one runs is refused"
    );
    gate.leave();
    assert!(!gate.is_busy());
    assert!(gate.try_enter(), "the gate opens again after leave");
}

#[test]
fn import_mode_is_merge_unless_the_replace_prompt_is_confirmed() {
    // Merge is the safe default: only the keys from the file are
    // overwritten. Replace needs the explicit confirmation.
    assert_eq!(import_mode(false), ImportMode::Merge);
    assert_eq!(import_mode(true), ImportMode::Replace);
    assert_eq!(ImportMode::Merge.as_str(), "merge");
    assert_eq!(ImportMode::Replace.as_str(), "replace");
}

#[test]
fn import_arguments_use_the_wire_names() {
    let args = import_args("{\"keys\":{}}", import_mode(true));
    assert_eq!(
        args,
        json!({ "jsonStr": "{\"keys\":{}}", "mode": "replace" })
    );
    assert_eq!(import_args("x", import_mode(false))["mode"], "merge");
}

#[test]
fn backup_statuses_use_the_dictionary_and_tones() {
    let exported = exported_status(Lang::En);
    assert_eq!(exported.text, "✓ Settings exported");
    assert_eq!(exported.tone, BackupTone::Ok);
    assert_eq!(exported.color(), "var(--ok)");

    let imported = imported_status(Lang::En, &json!({ "imported": 12 }));
    assert_eq!(
        imported.text,
        "✓ 12 settings imported — restart the app to apply them"
    );
    assert_eq!(imported.tone, BackupTone::Muted);
    assert_eq!(imported.color(), "var(--muted)");
    assert!(
        imported_status(Lang::En, &Value::Null)
            .text
            .contains("✓ 0 settings"),
        "a response without a count reads as zero"
    );
    assert_eq!(imported_label(&json!({ "imported": null })), "0");

    let failed = failed_backup_status(Lang::En, "kaputt");
    assert_eq!(failed.text, "Backup failed: kaputt");
    assert_eq!(failed.tone, BackupTone::Danger);
    assert_eq!(failed.color(), "var(--danger)");
}

#[test]
fn export_file_name_uses_the_utc_date_of_the_iso_stamp() {
    assert_eq!(
        export_filename("2026-11-13T08:15:00.000Z"),
        "lolcompanion-settings-2026-11-13.json"
    );
    assert_eq!(
        export_filename("2026-11-13"),
        "lolcompanion-settings-2026-11-13.json"
    );
}

#[test]
fn focus_trap_keeps_tab_inside_the_dialog() {
    // Four stops: language, region, skip, done.
    // Focus outside the dialog (a backdrop click leaves it on <body>): pull
    // it back to the first stop, forward and backward alike.
    assert_eq!(focus_trap(false, None, 4), Some(0));
    assert_eq!(focus_trap(true, None, 4), Some(0));
    // Wrap at both ends.
    assert_eq!(focus_trap(true, Some(0), 4), Some(3));
    assert_eq!(focus_trap(false, Some(3), 4), Some(0));
    // Inside the ring the browser moves on its own.
    assert_eq!(focus_trap(false, Some(1), 4), None);
    assert_eq!(focus_trap(true, Some(2), 4), None);
    assert_eq!(focus_trap(false, Some(0), 4), None);
    // Nothing to trap in.
    assert_eq!(focus_trap(false, None, 0), None);
}

#[test]
fn trap_key_closes_on_escape_and_steers_tab_from_wherever_the_focus_is() {
    // Escape closes from any focus: on a stop, on the overlay, behind it.
    for active in [None, Some(0), Some(3)] {
        assert_eq!(trap_key("Escape", false, active, 4), TrapKey::Close);
        assert_eq!(trap_key("Escape", true, active, 4), TrapKey::Close);
    }
    // Focus outside the dialog: Tab and Shift+Tab pull it back to the first stop.
    assert_eq!(trap_key("Tab", false, None, 4), TrapKey::Focus(0));
    assert_eq!(trap_key("Tab", true, None, 4), TrapKey::Focus(0));
    // The ring wraps at both ends; inside it the browser moves the focus.
    assert_eq!(trap_key("Tab", true, Some(0), 4), TrapKey::Focus(3));
    assert_eq!(trap_key("Tab", false, Some(3), 4), TrapKey::Focus(0));
    assert_eq!(trap_key("Tab", false, Some(1), 4), TrapKey::Native);
    assert_eq!(trap_key("Tab", true, Some(2), 4), TrapKey::Native);
    // Every other key is none of the dialog's business: a digit on a button
    // still reaches the shortcuts of the page, as in the old UI.
    for key in ["1", "2", "Enter", " ", "ArrowDown", "a"] {
        assert_eq!(trap_key(key, false, Some(3), 4), TrapKey::Ignore, "{key}");
        assert_eq!(trap_key(key, false, None, 4), TrapKey::Ignore, "{key}");
    }
}

#[test]
fn onboarding_shows_once_after_boot() {
    assert!(onboarding_visible(true, None, false));
    assert!(onboarding_visible(true, Some("0"), false));
    assert!(onboarding_visible(true, Some(""), false));
    assert!(
        !onboarding_visible(true, Some("1"), false),
        "onboarded_v1 = 1 never shows it again"
    );
    assert!(
        !onboarding_visible(false, None, false),
        "the storage snapshot decides: not before boot"
    );
    assert!(
        !onboarding_visible(true, None, true),
        "a dismissed dialog stays closed even if the write rolls back"
    );
}

#[test]
fn regions_are_the_thirteen_of_the_markup() {
    assert_eq!(REGIONS.len(), 13);
    assert_eq!(REGIONS[0], ("GLOBAL", "Global (All Regions)"));
    assert_eq!(REGIONS[12], ("SG", "Singapore (SG)"));
    assert_eq!(rec_region(None), "GLOBAL");
    assert_eq!(rec_region(Some("")), "GLOBAL");
    assert_eq!(rec_region(Some("EUW")), "EUW");
}

#[test]
fn languages_are_the_selector_of_the_old_ui() {
    // I18N.LANGS order, including the French Easter Egg; every code is a Lang.
    assert_eq!(
        LANGUAGES.map(|(code, _)| code),
        ["en", "de", "fr", "ko", "es"]
    );
    assert!(LANGUAGES
        .iter()
        .all(|(code, _)| Lang::from_code(code).is_some()));
    assert_eq!(LANGUAGES[1].1, "🇩🇪 Deutsch");
}

#[test]
fn about_build_label_appears_only_for_a_set_number() {
    assert_eq!(about_build_label(None), None);
    assert_eq!(about_build_label(Some("")), None);
    assert_eq!(about_build_label(Some("  ")), None);
    assert_eq!(about_build_label(Some("234")), Some("Build 234".to_owned()));
    assert_eq!(
        about_build_label(Some(" 234\n")),
        Some("Build 234".to_owned())
    );
}

#[test]
fn supplemental_texts_follow_the_dictionary_fallback() {
    let key = "settings.autoStart";
    assert_eq!(
        extra_text(key, Lang::En).as_deref(),
        Some("Start with Windows")
    );
    assert_eq!(
        extra_text(key, Lang::De).as_deref(),
        Some("Mit Windows starten")
    );
    assert!(extra_text(key, Lang::Es).is_some());
    assert!(extra_text(key, Lang::Ko).is_some());
    // French is the Easter Egg of the whole UI: every word becomes Baguette.
    let fr = extra_text(key, Lang::Fr).expect("fr text");
    assert!(fr.split_whitespace().all(|word| word == "Baguette"), "{fr}");
    assert_eq!(extra_text("settings.nope", Lang::En), None);
}
