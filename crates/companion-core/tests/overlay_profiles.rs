//! Focused tests for the adaptive overlay-profile document of feature 01:
//! parsing/validation, the global/backend-owned exclusions, fieldwise
//! Default → Mode → Rift-role precedence with unknown-mode safety, the
//! `(sessionKey, contextGeneration)` race guard, and the targeted-edit
//! result model (no-op detection, conflict, preservation).

use std::collections::{BTreeMap, BTreeSet};

use companion_core::context::normalize_context;
use companion_core::overlay::panels::{PanelPos, PanelStack};
use companion_core::overlay::profiles::{
    apply_target_edit, complete_order, is_excluded_key, is_movable_panel, remove_target,
    reset_target_to_factory, resolve_stored, set_automatic, set_target_layout, update_placement,
    ContextStamp, LiveContextRef, OverlayProfiles, Placement, ProfileEditError, ProfileError,
    ProfileLayout, ProfileMode, ProfileMutation, ProfileSession, ProfileSessionUpdate,
    ProfileTarget, BACKEND_OWNED_KEYS, EXCLUDED_GLOBAL_KEYS, GLOBAL_SWITCH_KEYS, LOADSCREEN_MODULE,
    MOVABLE_PANEL_IDS, PROFILES_KEY, SCHEMA_VERSION, VISUAL_MODULES,
};
use serde_json::{json, Value};

fn layout(hidden: Option<&[&str]>) -> ProfileLayout {
    ProfileLayout {
        hidden: hidden.map(|ids| ids.iter().map(|id| id.to_string()).collect()),
        ..ProfileLayout::default()
    }
}

fn context(mode: &str, role: Option<&str>, in_game: bool) -> LiveContextRef {
    LiveContextRef {
        in_game,
        mode: mode.to_owned(),
        role: role.and_then(companion_core::context::canonical_role),
        session_key: Some("session-a".to_owned()),
        context_generation: Some(7),
    }
}

fn live(mode: &str, position: &str, in_game: bool) -> Value {
    json!({
        "inGame": in_game,
        "queueId": 420,
        "gameMode": "CLASSIC",
        "mapId": 11,
        "position": position,
        "sessionKey": "session-a",
        "contextGeneration": 7,
        "mode": mode,
    })
}

#[test]
fn the_document_key_and_version_are_the_integration_contract() {
    assert_eq!(PROFILES_KEY, "overlayProfiles_v1");
    assert_eq!(SCHEMA_VERSION, 1);
    let document = OverlayProfiles::default();
    assert_eq!(document.to_value()["version"], json!(1));
    // An absent stored key is the default document, not an error.
    assert_eq!(
        OverlayProfiles::parse_stored(None).expect("absent key"),
        document
    );
    assert_eq!(
        OverlayProfiles::parse("{}").expect("empty object"),
        document
    );
}

#[test]
fn roundtrip_preserves_known_content_and_unknown_fields() {
    let raw = json!({
        "version": 1,
        "automatic": true,
        "futureDocumentField": {"from": "newer build"},
        "defaultLayout": {
            "hidden": ["wards"],
            "placements": {"panel": {"u": 0.1, "v": 0.2, "scale": 1.25}},
            "order": ["skills", "panel"],
            "futureLayoutField": [1, 2, 3],
        },
        "byContext": {
            "RIFT": {"hidden": ["timers"]},
            "RIFT:JUNGLE": {"hidden": []},
            "ARAM": {"placements": {"future-panel": {"whatever": true}}},
        },
    })
    .to_string();
    let document = OverlayProfiles::parse(&raw).expect("v1 document parses");
    assert!(document.automatic);
    assert_eq!(
        document.extra["futureDocumentField"],
        json!({"from": "newer build"})
    );
    let default_layout = document.default_layout.as_ref().expect("default layout");
    assert_eq!(default_layout.extra["futureLayoutField"], json!([1, 2, 3]));
    assert_eq!(
        default_layout.placements.as_ref().expect("placements")["panel"],
        Placement {
            u: 0.1,
            v: 0.2,
            scale: 1.25,
            extra: Default::default(),
        }
    );
    // An unknown movable id round-trips untouched but never resolves.
    let aram = document.by_context.get("ARAM").expect("aram layer").clone();
    assert!(aram.unknown_placements.contains_key("future-panel"));

    let again = OverlayProfiles::parse(&document.to_raw()).expect("roundtrip");
    assert_eq!(again, document);
}

#[test]
fn unknown_or_malformed_versions_and_documents_are_refused() {
    for raw in [
        r#"{"version":2}"#,
        r#"{"version":0}"#,
        r#"{"version":"1"}"#,
        r#"{"version":1.5}"#,
        "not json",
        "",
        r#"["automatic"]"#,
        r#"{"version":1,"automatic":"yes"}"#,
    ] {
        assert!(
            OverlayProfiles::parse(raw).is_err(),
            "must be refused: {raw:?}"
        );
    }
    assert!(matches!(
        OverlayProfiles::parse(r#"{"version":2}"#),
        Err(ProfileError::UnsupportedVersion { .. })
    ));
    assert!(matches!(
        OverlayProfiles::parse("nope"),
        Err(ProfileError::MalformedJson(_))
    ));
    // A missing version reads as version 1 (documents written without one).
    let document = OverlayProfiles::parse(r#"{"automatic":true}"#).expect("v1 implied");
    assert!(document.automatic);
    // A defective document is never edited over: every edit refuses.
    for result in [
        set_automatic(Some(r#"{"version":9}"#), true),
        set_target_layout(Some("{"), ProfileTarget::Default, ProfileLayout::default()),
        remove_target(Some(r#"{"version":9}"#), ProfileTarget::Default),
    ] {
        assert!(matches!(result, Err(ProfileEditError::InvalidDocument(_))));
    }
}

#[test]
fn the_eight_switches_hold_opacity_item_mode_and_positions_stay_global() {
    assert_eq!(
        GLOBAL_SWITCH_KEYS,
        [
            "itemProgress_v1",
            "skills_v1",
            "itemdiff_v1",
            "timers_v1",
            "inhibitors_v1",
            "mayhemTier_v1",
            "wards_v1",
            "jungleRoute_v1",
        ]
    );
    assert_eq!(EXCLUDED_GLOBAL_KEYS.len(), 12);
    for key in [
        "overlayHold_v1",
        "overlayOpacity_v1",
        "overlayItemMode_v1",
        "overlayPanelPos_v1",
    ] {
        assert!(EXCLUDED_GLOBAL_KEYS.contains(&key), "{key} stays global");
        assert!(is_excluded_key(key));
    }
    // The eight storage-backed modules are exactly the switch-backed ones.
    let storage_backed: Vec<&str> = VISUAL_MODULES
        .iter()
        .filter(|module| module.default_on.is_some())
        .map(|module| module.global_key)
        .collect();
    assert_eq!(storage_backed, GLOBAL_SWITCH_KEYS);
    let backend_owned: Vec<&str> = VISUAL_MODULES
        .iter()
        .filter(|module| module.backend_owned)
        .map(|module| module.id)
        .collect();
    assert_eq!(backend_owned, ["jungler", "aram-heal"]);
    assert_eq!(
        BACKEND_OWNED_KEYS,
        [
            "jungleTracker_v1",
            "relicTracker_v1",
            "loadingCalibration_v1"
        ]
    );
    // A document trying to carry a global or backend-owned key is defective.
    for raw in [
        r#"{"version":1,"overlayHold_v1":{}}"#,
        r#"{"version":1,"defaultLayout":{"overlayOpacity_v1":"80"}}"#,
        r#"{"version":1,"byContext":{"ARAM":{"jungleTracker_v1":{"enabled":true}}}}"#,
        r#"{"version":1,"byContext":{"ARAM":{"hidden":["overlayItemMode_v1"]}}}"#,
    ] {
        assert!(
            matches!(
                OverlayProfiles::parse(raw),
                Err(ProfileError::DisallowedModule(_))
            ),
            "must refuse global/backend key in profiles: {raw}"
        );
    }
}

#[test]
fn loadscreen_and_unknown_module_ids_never_resolve() {
    for raw in [
        r#"{"version":1,"byContext":{"ARAM":{"hidden":["loadscreen"]}}}"#,
        r#"{"version":1,"byContext":{"ARAM":{"placements":{"loadscreen":{"u":0,"v":0,"scale":1}}}}}"#,
    ] {
        assert!(matches!(
            OverlayProfiles::parse(raw),
            Err(ProfileError::DisallowedModule(_))
        ));
    }
    assert_eq!(LOADSCREEN_MODULE, "loadscreen");
    // Unknown future ids parse (forward compatibility) but the effective
    // layout drops them, so they can never hide or place anything here.
    let document = OverlayProfiles::parse(
        r#"{"version":1,"automatic":true,"byContext":{"ARAM":{"hidden":["future-module"],"order":["future-panel","panel"]}}}"#,
    )
    .expect("future ids preserved");
    let effective = document.effective_for_target(ProfileTarget::Mode(ProfileMode::Aram));
    assert!(!effective.is_hidden("future-module"));
    assert_eq!(effective.order[0], "panel");
    assert!(!effective.order.iter().any(|id| id == "future-panel"));
}

#[test]
fn duplicate_ids_and_invalid_placements_are_defective() {
    for raw in [
        r#"{"version":1,"defaultLayout":{"hidden":["wards","wards"]}}"#,
        r#"{"version":1,"defaultLayout":{"order":["panel","panel"]}}"#,
        r#"{"version":1,"defaultLayout":{"placements":{"panel":{"u":1.5,"v":0,"scale":1}}}}"#,
        r#"{"version":1,"defaultLayout":{"placements":{"panel":{"u":0,"v":0,"scale":2}}}}"#,
        r#"{"version":1,"defaultLayout":{"placements":{"panel":{"u":0,"v":0,"scale":0.83}}}}"#,
        r#"{"version":1,"defaultLayout":{"placements":{"panel":{"u":0,"scale":1}}}}"#,
        r#"{"version":1,"defaultLayout":{"placements":{"timers":{"u":"0","v":0,"scale":1}}}}"#,
    ] {
        assert!(OverlayProfiles::parse(raw).is_err(), "refused: {raw}");
    }
    assert!(matches!(
        OverlayProfiles::parse(r#"{"version":1,"defaultLayout":{"hidden":["wards","wards"]}}"#),
        Err(ProfileError::DuplicateId(_))
    ));
    // Boundary placements are accepted.
    for scale in [0.75, 1.0, 1.5] {
        assert!(Placement {
            u: 0.0,
            v: 1.0,
            scale,
            extra: Default::default()
        }
        .validate()
        .is_ok());
    }
    assert!(Placement {
        u: 0.0,
        v: 0.0,
        scale: 1.05,
        extra: Default::default(),
    }
    .validate()
    .is_ok());
}

#[test]
fn only_admitted_modes_and_rift_roles_are_targets() {
    for (key, want) in [
        ("RIFT", Some(ProfileTarget::Mode(ProfileMode::Rift))),
        ("ARAM", Some(ProfileTarget::Mode(ProfileMode::Aram))),
        ("MAYHEM", Some(ProfileTarget::Mode(ProfileMode::Mayhem))),
        ("ARENA", Some(ProfileTarget::Mode(ProfileMode::Arena))),
        ("RIFT:JUNGLE", Some(ProfileTarget::RiftRole("JUNGLE"))),
        ("RIFT:ADC", Some(ProfileTarget::RiftRole("ADC"))),
        ("UNKNOWN", None),
        ("RIFT:AUTO", None),
        ("RIFT:BOT", None),
        ("ARAM:ADC", None),
        ("rift", None),
        ("DEFAULT", None),
        ("", None),
    ] {
        assert_eq!(ProfileTarget::parse_key(key), want, "{key}");
    }
    // Every admitted target is in ALL and round-trips through its key.
    assert_eq!(ProfileTarget::ALL.len(), 10);
    for target in ProfileTarget::ALL {
        match target {
            ProfileTarget::Default => assert_eq!(target.key(), None),
            _ => assert_eq!(
                ProfileTarget::parse_key(target.key().expect("key")),
                Some(target)
            ),
        }
    }
    // An unadmitted byContext key makes the whole document defective.
    assert!(matches!(
        OverlayProfiles::parse(r#"{"version":1,"byContext":{"UNKNOWN":{}}}"#),
        Err(ProfileError::UnknownTarget(_))
    ));
    assert_eq!(
        ProfileTarget::for_context("RIFT", Some("bottom")),
        Some(ProfileTarget::RiftRole("ADC"))
    );
    assert_eq!(
        ProfileTarget::for_context("RIFT", None),
        Some(ProfileTarget::Mode(ProfileMode::Rift))
    );
    assert_eq!(
        ProfileTarget::for_context("ARAM", Some("ADC")),
        Some(ProfileTarget::Mode(ProfileMode::Aram))
    );
    assert_eq!(ProfileTarget::for_context("UNKNOWN", Some("ADC")), None);
}

#[test]
fn precedence_is_default_then_mode_then_rift_role_fieldwise() {
    let mut document = OverlayProfiles {
        automatic: true,
        ..OverlayProfiles::default()
    };
    document.set_layer(
        ProfileTarget::Default,
        ProfileLayout {
            hidden: Some(BTreeSet::from(["wards".to_owned()])),
            placements: Some(BTreeMap::from([(
                "panel".to_owned(),
                Placement {
                    u: 0.1,
                    v: 0.1,
                    scale: 1.0,
                    extra: Default::default(),
                },
            )])),
            order: Some(vec!["skills".to_owned(), "panel".to_owned()]),
            ..ProfileLayout::default()
        },
    );
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Rift),
        ProfileLayout {
            hidden: Some(BTreeSet::from(["timers".to_owned()])),
            placements: Some(BTreeMap::from([(
                "timers".to_owned(),
                Placement {
                    u: 0.2,
                    v: 0.2,
                    scale: 1.1,
                    extra: Default::default(),
                },
            )])),
            ..ProfileLayout::default()
        },
    );
    document.set_layer(ProfileTarget::RiftRole("JUNGLE"), layout(Some(&["skills"])));

    // Rift/Jungle: role hidden wins wholesale, placements merge per panel,
    // the default order survives (role sets none), all layers applied.
    let resolution = document.resolve(&context("RIFT", Some("JUNGLE"), true));
    assert_eq!(
        resolution.applied_layers,
        [
            ProfileTarget::Default,
            ProfileTarget::Mode(ProfileMode::Rift),
            ProfileTarget::RiftRole("JUNGLE")
        ]
    );
    assert_eq!(
        resolution.active_target,
        Some(ProfileTarget::RiftRole("JUNGLE"))
    );
    assert!(resolution.effective.is_hidden("skills"));
    assert!(!resolution.effective.is_hidden("timers"));
    assert!(!resolution.effective.is_hidden("wards"));
    assert_eq!(
        resolution.effective.placement("panel").expect("default").u,
        0.1
    );
    assert_eq!(
        resolution
            .effective
            .placement("timers")
            .expect("mode")
            .scale,
        1.1
    );
    assert_eq!(resolution.effective.order[0], "skills");
    assert_eq!(resolution.effective.order[1], "panel");

    // Rift/ADC: no role layer configured, so the mode layer is deepest.
    let resolution = document.resolve(&context("RIFT", Some("ADC"), true));
    assert_eq!(
        resolution.active_target,
        Some(ProfileTarget::Mode(ProfileMode::Rift))
    );
    assert!(resolution.effective.is_hidden("timers"));
    assert!(!resolution.effective.is_hidden("wards"));

    // Rift without a known role: mode layer only, never a guessed lane.
    let resolution = document.resolve(&context("RIFT", None, true));
    assert_eq!(
        resolution.active_target,
        Some(ProfileTarget::Mode(ProfileMode::Rift))
    );
    assert!(resolution.effective.is_hidden("timers"));

    // An explicit empty hidden at the role resets the inherited set.
    document.set_layer(ProfileTarget::RiftRole("ADC"), layout(Some(&[])));
    let resolution = document.resolve(&context("RIFT", Some("ADC"), true));
    assert!(!resolution.effective.is_hidden("timers"));
    assert_eq!(
        resolution
            .effective
            .placement("panel")
            .expect("inherited")
            .u,
        0.1
    );
}

#[test]
fn automatic_off_out_of_game_and_unknown_mode_use_only_the_default_layout() {
    let mut document = OverlayProfiles {
        automatic: true,
        ..OverlayProfiles::default()
    };
    document.set_layer(ProfileTarget::Default, layout(Some(&["wards"])));
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Rift),
        layout(Some(&["timers"])),
    );
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Aram),
        layout(Some(&["augments"])),
    );

    // ARAM reaches its mode layer.
    let resolution = document.resolve(&context("ARAM", None, true));
    assert!(resolution.effective.is_hidden("augments"));
    assert_eq!(
        resolution.active_target,
        Some(ProfileTarget::Mode(ProfileMode::Aram))
    );

    // Unknown mode: default only, even though a Rift layer exists. The mode
    // never comes from a UI default.
    let resolution = document.resolve(&context("UNKNOWN", Some("ADC"), true));
    assert_eq!(resolution.active_target, Some(ProfileTarget::Default));
    assert!(resolution.effective.is_hidden("wards"));
    assert!(!resolution.effective.is_hidden("timers"));

    // Out of game: default only.
    let resolution = document.resolve(&context("RIFT", Some("JUNGLE"), false));
    assert_eq!(resolution.active_target, Some(ProfileTarget::Default));
    assert!(!resolution.effective.is_hidden("timers"));

    // Automatic off: default only, in game or not.
    document.automatic = false;
    let resolution = document.resolve(&context("RIFT", Some("JUNGLE"), true));
    assert_eq!(resolution.active_target, Some(ProfileTarget::Default));
    assert!(!resolution.effective.is_hidden("timers"));

    // No document at all: the untouched global base.
    let resolution = resolve_stored(None, &context("RIFT", Some("JUNGLE"), true));
    assert_eq!(
        resolution,
        companion_core::overlay::profiles::Resolution::base()
    );
    assert!(resolution.effective.placement("panel").is_none());
    assert_eq!(resolution.effective.order, MOVABLE_PANEL_IDS);
}

#[test]
fn a_defective_document_resolves_to_the_base_and_says_so() {
    let resolution = resolve_stored(
        Some(r#"{"version":42,"byContext":{"RIFT":{"hidden":["timers"]}}}"#),
        &context("RIFT", Some("JUNGLE"), true),
    );
    assert!(resolution.rejected_document);
    assert!(!resolution.effective.is_hidden("timers"));
    assert_eq!(resolution.active_target, None);
    assert!(resolution.applied_layers.is_empty());
}

#[test]
fn the_effective_order_completes_missing_panels_in_default_order() {
    assert_eq!(complete_order(None), MOVABLE_PANEL_IDS);
    assert_eq!(complete_order(Some(&[])), MOVABLE_PANEL_IDS);
    let completed = complete_order(Some(&[
        "jungle-route".to_owned(),
        "panel".to_owned(),
        "not-a-panel".to_owned(),
    ]));
    assert_eq!(completed[0], "jungle-route");
    assert_eq!(completed[1], "panel");
    assert_eq!(completed.len(), MOVABLE_PANEL_IDS.len());
    assert!(!completed.iter().any(|id| id == "not-a-panel"));
    for panel in MOVABLE_PANEL_IDS {
        assert!(is_movable_panel(panel));
        assert!(completed.iter().any(|id| id == panel));
    }
    assert!(!is_movable_panel("itemdiff"));
    assert!(!is_movable_panel("panel-items"));
}

#[test]
fn permits_only_removes_visibility_never_grants_it() {
    let mut effective = companion_core::overlay::profiles::EffectiveLayout::default();
    effective.hidden.insert("timers".to_owned());
    effective.hidden.insert("jungler".to_owned());
    // Base off stays off even when the profile does not hide the module.
    assert!(!effective.permits("items", false));
    // Hiding suppresses an allowed module; backend-owned output included.
    assert!(!effective.permits("timers", true));
    assert!(!effective.permits("jungler", true));
    assert!(effective.permits("skills", true));
    // The module table maps the two id vocabularies for the gate.
    let timers = VISUAL_MODULES
        .iter()
        .find(|module| module.id == "timers")
        .expect("timers module");
    assert_eq!(timers.global_key, companion_core::prefs::keys::TIMERS_V1);
    assert_eq!(timers.movable_panel, Some("timers"));
    for module in VISUAL_MODULES {
        assert_eq!(
            companion_core::overlay::profiles::visual_module_for_global_key(module.global_key),
            Some(module.id)
        );
    }
    let items = VISUAL_MODULES
        .iter()
        .find(|module| module.id == "items")
        .expect("items module");
    assert_eq!(items.movable_panel, Some("panel"));
}

#[test]
fn the_live_payload_reads_through_the_normalized_context() {
    let reference = LiveContextRef::from_live(&live("RIFT", "bottom", true));
    assert!(reference.in_game);
    assert_eq!(reference.mode, "RIFT");
    assert_eq!(reference.role, Some("ADC"));
    assert_eq!(reference.session_key.as_deref(), Some("session-a"));
    assert_eq!(reference.context_generation, Some(7));
    assert_eq!(reference.target(), Some(ProfileTarget::RiftRole("ADC")));
    assert_eq!(
        reference.stamp(),
        ContextStamp {
            session_key: Some("session-a".to_owned()),
            context_generation: Some(7),
        }
    );

    let out = LiveContextRef::from_live(&live("RIFT", "ADC", false));
    assert!(!out.in_game);

    // The UI's browse default is not a live context: from_game_context with
    // the normalized "RIFT" default mode but in_game=false resolves only
    // the default layout (covered above); here the mode itself is unknown
    // when the client reports nothing admitted.
    let bare = normalize_context(&json!({"position": "ADC"}));
    assert_eq!(bare.mode, "UNKNOWN");
    assert_eq!(bare.role, None);
    let reference = LiveContextRef::from_game_context(&bare, true, None, None);
    assert_eq!(reference.target(), None);
}

#[test]
fn the_session_guard_reuses_identical_input_and_discards_stale_sessions() {
    let mut document = OverlayProfiles {
        automatic: true,
        ..OverlayProfiles::default()
    };
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Rift),
        layout(Some(&["timers"])),
    );
    let raw = document.to_raw();

    let mut session = ProfileSession::new();
    let first = session.accept(Some(&raw), &live("RIFT", "JUNGLE", true), false);
    assert!(matches!(first, ProfileSessionUpdate::Resolved(_)));
    assert!(first.resolution().effective.is_hidden("timers"));

    // Identical (mode, role, stamp, document): reused, not recomputed.
    let again = session.accept(Some(&raw), &live("RIFT", "JUNGLE", true), false);
    assert!(matches!(again, ProfileSessionUpdate::Unchanged(_)));
    assert_eq!(again.resolution(), first.resolution());

    // A generation bump under the same session key discards the cache.
    let mut bumped = live("RIFT", "JUNGLE", true);
    bumped["contextGeneration"] = json!(8);
    let resolved = session.accept(Some(&raw), &bumped, false);
    assert!(matches!(resolved, ProfileSessionUpdate::Resolved(_)));

    // A new session key likewise.
    let mut next = live("RIFT", "JUNGLE", true);
    next["sessionKey"] = json!("session-b");
    next["contextGeneration"] = json!(8);
    let resolved = session.accept(Some(&raw), &next, false);
    assert!(matches!(resolved, ProfileSessionUpdate::Resolved(_)));

    // A changed document under the same stamp resolves anew.
    document.automatic = false;
    let changed = session.accept(Some(&document.to_raw()), &next, false);
    assert!(matches!(changed, ProfileSessionUpdate::Resolved(_)));
    assert!(!changed.resolution().automatic);

    // Out of game clears the session; the next game resolves fresh.
    let out = session.accept(Some(&raw), &live("RIFT", "JUNGLE", false), false);
    assert!(matches!(out, ProfileSessionUpdate::OutOfGame(_)));
    assert!(session.resolution().is_none());
    let resolved = session.accept(Some(&raw), &live("RIFT", "JUNGLE", true), false);
    assert!(matches!(resolved, ProfileSessionUpdate::Resolved(_)));
}

#[test]
fn move_mode_freezes_the_target_and_reports_the_context_break() {
    let mut document = OverlayProfiles {
        automatic: true,
        ..OverlayProfiles::default()
    };
    document.set_layer(ProfileTarget::RiftRole("JUNGLE"), layout(Some(&["timers"])));
    document.set_layer(ProfileTarget::RiftRole("ADC"), layout(Some(&["wards"])));
    let raw = document.to_raw();

    let mut session = ProfileSession::new();
    let started = session.accept(Some(&raw), &live("RIFT", "JUNGLE", true), false);
    assert_eq!(
        started.resolution().active_target,
        Some(ProfileTarget::RiftRole("JUNGLE"))
    );

    // During the drag the role flips: the frozen Jungle resolution is kept
    // and the break is reported so the shell discards the drag.
    let frozen = session.accept(Some(&raw), &live("RIFT", "ADC", true), true);
    match &frozen {
        ProfileSessionUpdate::Frozen {
            resolution,
            context_broke,
        } => {
            assert!(context_broke);
            assert_eq!(
                resolution.active_target,
                Some(ProfileTarget::RiftRole("JUNGLE"))
            );
        }
        other => panic!("expected frozen update, got {other:?}"),
    }

    // After move mode ends the new target resolves normally.
    let resolved = session.accept(Some(&raw), &live("RIFT", "ADC", true), false);
    assert!(matches!(resolved, ProfileSessionUpdate::Resolved(_)));
    assert_eq!(
        resolved.resolution().active_target,
        Some(ProfileTarget::RiftRole("ADC"))
    );
    assert!(resolved.resolution().effective.is_hidden("wards"));
}

#[test]
fn game_end_and_session_change_during_move_mode_break_the_context() {
    let mut document = OverlayProfiles {
        automatic: true,
        ..OverlayProfiles::default()
    };
    document.set_layer(ProfileTarget::RiftRole("JUNGLE"), layout(Some(&["timers"])));
    let raw = document.to_raw();

    let mut session = ProfileSession::new();
    let started = session.accept(Some(&raw), &live("RIFT", "JUNGLE", true), false);
    assert_eq!(
        started.resolution().active_target,
        Some(ProfileTarget::RiftRole("JUNGLE"))
    );

    // The game ends while a drag runs: the frozen resolution is kept and
    // the break is reported, so the shell discards the drag instead of
    // saving it under a dead context.
    let frozen = session.accept(Some(&raw), &live("RIFT", "JUNGLE", false), true);
    match &frozen {
        ProfileSessionUpdate::Frozen {
            resolution,
            context_broke,
        } => {
            assert!(context_broke, "game end during move mode breaks");
            assert_eq!(
                resolution.active_target,
                Some(ProfileTarget::RiftRole("JUNGLE"))
            );
        }
        other => panic!("expected frozen update at game end, got {other:?}"),
    }

    // A new session key under the same mode and role also breaks.
    let mut next = live("RIFT", "JUNGLE", true);
    next["sessionKey"] = json!("session-b");
    let frozen = session.accept(Some(&raw), &next, true);
    match &frozen {
        ProfileSessionUpdate::Frozen { context_broke, .. } => {
            assert!(context_broke, "session change during move mode breaks");
        }
        other => panic!("expected frozen update at session change, got {other:?}"),
    }

    // Outside move mode the game end still clears the session as before.
    let out = session.accept(Some(&raw), &live("RIFT", "JUNGLE", false), false);
    assert!(matches!(out, ProfileSessionUpdate::OutOfGame(_)));
    assert!(session.resolution().is_none());
}

#[test]
fn the_factory_marker_ignores_legacy_positions_without_deleting_them() {
    // A stored document whose default layer holds a placement and a
    // hidden module: the factory reset replaces the layer with the
    // marker alone, so nothing resurrects the legacy coordinates.
    let stored = json!({
        "version": 1,
        "automatic": false,
        "defaultLayout": {
            "hidden": ["wards"],
            "placements": {"panel": {"u": 0.1, "v": 0.2, "scale": 1.25}}
        }
    })
    .to_string();
    let reset =
        reset_target_to_factory(Some(&stored), ProfileTarget::Default).expect("factory reset");
    assert!(reset.changes_document());
    let raw = reset.document().to_raw();
    let parsed: Value = serde_json::from_str(&raw).expect("reset document is JSON");
    assert_eq!(parsed["defaultLayout"]["factory"], json!(true));
    assert!(parsed["defaultLayout"].get("placements").is_none());

    let effective = resolve_stored(Some(&raw), &context("RIFT", Some("TOP"), true)).effective;
    assert!(effective.factory_default());
    assert!(effective.factory);

    // A panel without a placement stands at its anchor (skills:
    // 640/1920, 846/1080 of the viewport), not at its saved legacy
    // position — which the resolution never writes anywhere.
    let saved = Some(PanelPos { x: 10.0, y: 10.0 });
    let mut stack = PanelStack::new(1920.0);
    let (standing, scale) = effective.resolve_panel_position(
        "skills",
        saved,
        (160.0, 60.0),
        (1920.0, 1080.0),
        &mut stack,
    );
    assert_eq!(standing, PanelPos { x: 640.0, y: 846.0 });
    assert_eq!(scale, 1.0);

    // The same call without the marker still honours the legacy position.
    let plain = OverlayProfiles::default().effective_for_target(ProfileTarget::Default);
    assert!(!plain.factory_default());
    let mut stack = PanelStack::new(1920.0);
    let (standing, _) =
        plain.resolve_panel_position("skills", saved, (160.0, 60.0), (1920.0, 1080.0), &mut stack);
    assert_eq!(standing, PanelPos { x: 10.0, y: 10.0 });

    // A placement still wins under the marker.
    let mut placed = OverlayProfiles::default();
    let mut layer = ProfileLayout::factory_default();
    layer.placements = Some(BTreeMap::from([(
        "skills".to_owned(),
        Placement {
            u: 0.0,
            v: 0.0,
            scale: 1.5,
            extra: Default::default(),
        },
    )]));
    placed.set_layer(ProfileTarget::Default, layer);
    let effective = placed.effective_for_target(ProfileTarget::Default);
    let mut stack = PanelStack::new(1920.0);
    let (standing, scale) = effective.resolve_panel_position(
        "skills",
        saved,
        (160.0, 60.0),
        (1920.0, 1080.0),
        &mut stack,
    );
    assert_eq!(standing, PanelPos { x: 0.0, y: 0.0 });
    assert_eq!(scale, 1.5);

    // The marker inherits fieldwise and an explicit false clears it.
    let mut document = OverlayProfiles::default();
    document.set_layer(ProfileTarget::Default, ProfileLayout::factory_default());
    document.set_layer(ProfileTarget::Mode(ProfileMode::Rift), layout(None));
    assert!(document
        .effective_for_target(ProfileTarget::Mode(ProfileMode::Rift))
        .factory_default());
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Rift),
        ProfileLayout {
            factory: Some(false),
            ..ProfileLayout::default()
        },
    );
    assert!(!document
        .effective_for_target(ProfileTarget::Mode(ProfileMode::Rift))
        .factory_default());

    // A non-boolean marker is a defective document, never guessed.
    assert!(matches!(
        OverlayProfiles::parse(r#"{"version":1,"defaultLayout":{"factory":"yes"}}"#),
        Err(ProfileError::InvalidField {
            field: "factory",
            ..
        })
    ));
}

#[test]
fn unknown_placement_fields_survive_a_targeted_edit() {
    let stored = r#"{"version":1,"automatic":false,"defaultLayout":{"placements":{"panel":{"u":0.1,"v":0.2,"scale":1.25,"futureKnob":{"x":1},"hint":"newer"}}}}"#;
    let document = OverlayProfiles::parse(stored).expect("document parses");
    let placement = document
        .default_layout
        .as_ref()
        .expect("default layer")
        .placements
        .as_ref()
        .expect("placements")["panel"]
        .clone();
    assert_eq!(placement.extra["futureKnob"], json!({"x": 1}));
    assert_eq!(placement.extra["hint"], json!("newer"));

    // A native drop on the same panel rewrites u/v/scale and writes the
    // unknown fields back unchanged.
    let moved = update_placement(
        Some(stored),
        ProfileTarget::Default,
        "panel",
        Placement {
            u: 0.5,
            v: 0.6,
            scale: 1.25,
            extra: Default::default(),
        },
    )
    .expect("drop edit");
    let parsed: Value = serde_json::from_str(&moved.document().to_raw()).expect("result is JSON");
    let rewritten = &parsed["defaultLayout"]["placements"]["panel"];
    assert_eq!(rewritten["u"], json!(0.5));
    assert_eq!(rewritten["v"], json!(0.6));
    assert_eq!(rewritten["futureKnob"], json!({"x": 1}));
    assert_eq!(rewritten["hint"], json!("newer"));

    // The serde shape carries the same preservation on its own: unknown
    // fields flatten into `extra` and serialize back out.
    let decoded: Placement =
        serde_json::from_value(json!({"u": 0.1, "v": 0.2, "scale": 1.0, "other": 2}))
            .expect("placement decodes");
    assert_eq!(decoded.extra["other"], json!(2));
    let encoded = serde_json::to_value(&decoded).expect("placement encodes");
    assert_eq!(encoded["other"], json!(2));
    assert_eq!(encoded["u"], json!(0.1));
}

#[test]
fn targeted_edits_are_atomic_noops_or_conflicts_and_preserve_other_targets() {
    let mut document = OverlayProfiles {
        automatic: true,
        extra: BTreeMap::from([("future".to_owned(), json!(1))]),
        ..OverlayProfiles::default()
    };
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Aram),
        layout(Some(&["augments"])),
    );
    let stored = document.to_raw();

    // No-op: writing the identical layer or the identical switch.
    let noop = set_target_layout(
        Some(&stored),
        ProfileTarget::Mode(ProfileMode::Aram),
        layout(Some(&["augments"])),
    )
    .expect("noop edit");
    assert!(matches!(noop, ProfileMutation::NoOp { .. }));
    assert!(!noop.changes_document());
    let noop = set_automatic(Some(&stored), true).expect("noop switch");
    assert!(!noop.changes_document());

    // A real change preserves the other target and the unknown field.
    let changed = set_target_layout(
        Some(&stored),
        ProfileTarget::RiftRole("JUNGLE"),
        layout(Some(&["timers"])),
    )
    .expect("targeted edit");
    let ProfileMutation::Changed {
        document: next,
        raw,
    } = &changed
    else {
        panic!("expected a change");
    };
    assert_eq!(
        next.layer(ProfileTarget::Mode(ProfileMode::Aram)),
        document.layer(ProfileTarget::Mode(ProfileMode::Aram))
    );
    assert_eq!(next.extra["future"], json!(1));
    assert_eq!(
        OverlayProfiles::parse(raw).expect("stored raw parses"),
        *next
    );

    // Reset removes only the selected layer; what sits below reappears.
    let stored = next.to_raw();
    let mut with_default = OverlayProfiles::parse(&stored).expect("parse");
    with_default.set_layer(ProfileTarget::Default, layout(Some(&["wards"])));
    with_default.set_layer(
        ProfileTarget::Mode(ProfileMode::Rift),
        layout(Some(&["timers"])),
    );
    let stored = with_default.to_raw();
    let removed =
        remove_target(Some(&stored), ProfileTarget::Mode(ProfileMode::Rift)).expect("reset edit");
    assert!(removed.changes_document());
    let resolution = removed
        .document()
        .resolve(&context("RIFT", Some("ADC"), true));
    assert!(resolution.effective.is_hidden("wards"));
    assert!(!resolution.effective.is_hidden("timers"));

    // Removing an absent layer is a no-op, not a key removal.
    let noop = remove_target(Some(&stored), ProfileTarget::Mode(ProfileMode::Arena))
        .expect("absent reset");
    assert!(!noop.changes_document());
}

#[test]
fn apply_target_edit_merges_other_targets_and_conflicts_on_the_same_one() {
    let mut opened = OverlayProfiles {
        automatic: true,
        ..OverlayProfiles::default()
    };
    opened.set_layer(ProfileTarget::RiftRole("JUNGLE"), layout(Some(&["timers"])));
    let opened_raw = opened.to_raw();

    // Another writer changed a *different* target meanwhile: merge through.
    let mut stored = opened.clone();
    stored.set_layer(
        ProfileTarget::Mode(ProfileMode::Aram),
        layout(Some(&["augments"])),
    );
    let stored_raw = stored.to_raw();
    let merged = apply_target_edit(
        Some(&stored_raw),
        Some(&opened_raw),
        ProfileTarget::RiftRole("JUNGLE"),
        layout(Some(&["skills"])),
        None,
    )
    .expect("merge through");
    assert!(merged.changes_document());
    let document = merged.document();
    assert_eq!(
        document.layer(ProfileTarget::Mode(ProfileMode::Aram)),
        stored.layer(ProfileTarget::Mode(ProfileMode::Aram))
    );
    assert_eq!(
        document
            .layer(ProfileTarget::RiftRole("JUNGLE"))
            .expect("edited layer")
            .hidden
            .as_ref()
            .expect("hidden set"),
        &BTreeSet::from(["skills".to_owned()])
    );

    // The same target changed on disk: conflict, draft kept by the caller.
    let mut stored = opened.clone();
    stored.set_layer(ProfileTarget::RiftRole("JUNGLE"), layout(Some(&["wards"])));
    let conflict = apply_target_edit(
        Some(&stored.to_raw()),
        Some(&opened_raw),
        ProfileTarget::RiftRole("JUNGLE"),
        layout(Some(&["skills"])),
        None,
    );
    assert!(matches!(
        conflict,
        Err(ProfileEditError::TargetConflict {
            target: ProfileTarget::RiftRole("JUNGLE")
        })
    ));

    // First creation merges onto an absent key as well.
    let created = apply_target_edit(
        None,
        None,
        ProfileTarget::Default,
        layout(Some(&["wards"])),
        None,
    )
    .expect("first creation");
    assert!(created.changes_document());
    assert_eq!(
        created.document().layer(ProfileTarget::Default),
        Some(&layout(Some(&["wards"])))
    );
}

#[test]
fn a_sparse_edit_keeps_unknown_slots_and_observes_an_independent_automatic_change() {
    let target = ProfileTarget::RiftRole("ADC");
    let opened = r#"{"byContext":{"RIFT:ADC":{"hidden":["future","wards"],"order":["skills","future","wards"]}}}"#;
    let stored = set_automatic(Some(opened), true)
        .expect("foreign change")
        .document()
        .to_raw();
    let mut edit = layout(Some(&["skills"]));
    edit.order = Some(vec!["wards".into(), "skills".into()]);
    let kept = apply_target_edit(Some(&stored), Some(opened), target, edit, None).expect("merge");
    assert!(kept.document().automatic);
    let layer = kept.document().layer(target).expect("ADC");
    assert_eq!(
        layer.hidden.as_ref(),
        Some(&BTreeSet::from(["skills".into(), "future".into()]))
    );
    assert_eq!(
        layer.order.as_ref().expect("order"),
        &["wards", "future", "skills"]
    );
    assert!(matches!(
        apply_target_edit(
            Some(&stored),
            Some(opened),
            target,
            ProfileLayout::default(),
            Some(true)
        ),
        Err(ProfileEditError::TargetConflict { .. })
    ));
    let auto_only = apply_target_edit(None, None, target, ProfileLayout::default(), Some(true))
        .expect("switch edit");
    assert!(auto_only.document().layer(target).is_none());
}

#[test]
fn a_placement_update_touches_only_u_v_of_the_frozen_target() {
    let mut document = OverlayProfiles {
        automatic: true,
        ..OverlayProfiles::default()
    };
    document.set_layer(
        ProfileTarget::RiftRole("JUNGLE"),
        ProfileLayout {
            hidden: Some(BTreeSet::from(["wards".to_owned()])),
            placements: Some(BTreeMap::from([(
                "panel".to_owned(),
                Placement {
                    u: 0.1,
                    v: 0.2,
                    scale: 1.25,
                    extra: Default::default(),
                },
            )])),
            ..ProfileLayout::default()
        },
    );
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Aram),
        layout(Some(&["augments"])),
    );
    let stored = document.to_raw();

    let moved = update_placement(
        Some(&stored),
        ProfileTarget::RiftRole("JUNGLE"),
        "panel",
        Placement {
            u: 0.5,
            v: 0.6,
            scale: 1.25,
            extra: Default::default(),
        },
    )
    .expect("native drop edit");
    let layer = moved
        .document()
        .layer(ProfileTarget::RiftRole("JUNGLE"))
        .expect("frozen layer");
    assert_eq!(
        layer.placements.as_ref().expect("placements")["panel"],
        Placement {
            u: 0.5,
            v: 0.6,
            scale: 1.25,
            extra: Default::default(),
        }
    );
    assert_eq!(
        layer.hidden.as_ref().expect("hidden kept"),
        &BTreeSet::from(["wards".to_owned()])
    );
    assert_eq!(
        moved
            .document()
            .layer(ProfileTarget::Mode(ProfileMode::Aram)),
        document.layer(ProfileTarget::Mode(ProfileMode::Aram))
    );

    // Same placement again is a no-op.
    let noop = update_placement(
        Some(&moved.document().to_raw()),
        ProfileTarget::RiftRole("JUNGLE"),
        "panel",
        Placement {
            u: 0.5,
            v: 0.6,
            scale: 1.25,
            extra: Default::default(),
        },
    )
    .expect("repeat drop");
    assert!(!noop.changes_document());

    // A context-specific drop never creates a profile layer; the default
    // target is the one attach path for a valid document.
    assert!(matches!(
        update_placement(
            Some(&stored),
            ProfileTarget::Mode(ProfileMode::Arena),
            "panel",
            Placement::identity(),
        ),
        Err(ProfileEditError::TargetNotConfigured { .. })
    ));
    let attached = update_placement(
        Some(&stored),
        ProfileTarget::Default,
        "panel",
        Placement {
            u: 0.3,
            v: 0.4,
            scale: 1.0,
            extra: serde_json::Map::from_iter([("newField".to_owned(), json!(true))]),
        },
    )
    .expect("default layer attaches");
    let default_layer = attached
        .document()
        .layer(ProfileTarget::Default)
        .expect("default layer");
    assert_eq!(default_layer.hidden, None);
    assert_eq!(
        default_layer.placements.as_ref().expect("placements")["panel"].extra["newField"],
        json!(true)
    );
    assert_eq!(
        attached.document().layer(ProfileTarget::RiftRole("JUNGLE")),
        document.layer(ProfileTarget::RiftRole("JUNGLE"))
    );
    assert!(matches!(
        update_placement(
            Some(&stored),
            ProfileTarget::RiftRole("JUNGLE"),
            "itemdiff",
            Placement::identity(),
        ),
        Err(ProfileEditError::InvalidPlacement { .. })
    ));
    assert!(matches!(
        update_placement(
            Some(&stored),
            ProfileTarget::RiftRole("JUNGLE"),
            "panel",
            Placement {
                u: 2.0,
                v: 0.0,
                scale: 1.0,
                extra: Default::default(),
            },
        ),
        Err(ProfileEditError::InvalidPlacement { .. })
    ));
}

#[test]
fn editor_simulation_resolves_any_target_without_a_live_context() {
    let mut document = OverlayProfiles {
        automatic: false,
        ..OverlayProfiles::default()
    };
    document.set_layer(ProfileTarget::Default, layout(Some(&["wards"])));
    document.set_layer(
        ProfileTarget::Mode(ProfileMode::Aram),
        layout(Some(&["augments"])),
    );
    document.set_layer(ProfileTarget::RiftRole("ADC"), layout(Some(&["skills"])));

    // The editor may preview every target before a game; simulation does
    // not depend on `automatic` or a live snapshot.
    let aram = document.effective_for_target(ProfileTarget::Mode(ProfileMode::Aram));
    assert!(aram.is_hidden("augments"));
    assert!(!aram.is_hidden("wards"));
    let adc = document.effective_for_target(ProfileTarget::RiftRole("ADC"));
    assert!(adc.is_hidden("skills"));
    assert!(!adc.is_hidden("wards"));
    // The same document resolves live to the default only (automatic off).
    let resolution = document.resolve(&context("ARAM", None, true));
    assert!(resolution.effective.is_hidden("wards"));
    assert!(!resolution.effective.is_hidden("augments"));
}
