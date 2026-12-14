//! Feature 06 core slice: patch family parsing/order, the start
//! waterline decision, the confirmed 16.n → 26.n display mapping,
//! locale mapping and the typed release validation.

use companion_core::patch::{
    contains_number_token, evaluate_start, official_display_number, CacheStatus, ChampionChange,
    PatchBlock, PatchFamily, PatchLocale, PatchRelease, StartDecision,
};

fn family(major: u32, minor: u32) -> PatchFamily {
    PatchFamily { major, minor }
}

#[test]
fn parses_only_strict_three_part_versions() {
    assert_eq!(PatchFamily::parse_version("16.24.1"), Some(family(16, 24)));
    assert_eq!(PatchFamily::parse_version("16.24.2"), Some(family(16, 24)));
    assert_eq!(PatchFamily::parse_version("16.9.1"), Some(family(16, 9)));
    for bad in [
        "16.24",
        "16.24.1.1",
        "v16.24.1",
        "16.24.1-beta",
        "16.024.1",
        "16..1",
        "",
        "PBE",
        " 16.24.1",
        "16.24.1 ",
    ] {
        assert_eq!(PatchFamily::parse_version(bad), None, "{bad:?}");
    }
}

#[test]
fn parses_only_strict_two_part_families() {
    assert_eq!(PatchFamily::parse_family("16.24"), Some(family(16, 24)));
    for bad in ["16.24.1", "16", "016.24", "16.24 ", "", "x.y"] {
        assert_eq!(PatchFamily::parse_family(bad), None, "{bad:?}");
    }
    assert_eq!(family(16, 24).as_str(), "16.24");
}

#[test]
fn family_order_is_numeric_not_lexicographic() {
    assert!(family(16, 9) < family(16, 10));
    assert!(family(16, 24) > family(16, 9));
    assert!(family(15, 99) < family(16, 0));
    assert_eq!(family(16, 24), family(16, 24));
}

#[test]
fn start_decision_matrix() {
    // First install / no stored value: initialise silently, no badge.
    let first = evaluate_start(None, "16.24.1", false);
    assert_eq!(first.decision, StartDecision::Initialise);
    assert_eq!(first.family, Some(family(16, 24)));

    // New patch family (also across skipped releases): new.
    assert_eq!(
        evaluate_start(Some("16.23"), "16.24.1", false).decision,
        StartDecision::NewPatch
    );
    assert_eq!(
        evaluate_start(Some("16.9"), "16.24.1", false).decision,
        StartDecision::NewPatch
    );

    // Hotfix within the family and same family: unchanged.
    assert_eq!(
        evaluate_start(Some("16.24"), "16.24.2", false).decision,
        StartDecision::Unchanged
    );

    // Regression: keep the stored waterline, write nothing.
    assert_eq!(
        evaluate_start(Some("16.24"), "16.23.1", false).decision,
        StartDecision::Regressed
    );

    // Stale or malformed manifest: unknown, whatever was stored.
    assert_eq!(
        evaluate_start(Some("16.23"), "16.24.1", true).decision,
        StartDecision::Unknown
    );
    assert_eq!(
        evaluate_start(None, "16.24.1", true).decision,
        StartDecision::Unknown
    );
    assert_eq!(
        evaluate_start(Some("16.23"), "garbage", false).decision,
        StartDecision::Unknown
    );
    assert_eq!(
        evaluate_start(Some("16.23"), "16.24", false).decision,
        StartDecision::Unknown
    );

    // Corrupt stored value: adopt the valid basis silently (repair),
    // never a badge.
    assert_eq!(
        evaluate_start(Some("kaputt"), "16.24.1", false).decision,
        StartDecision::Initialise
    );
    assert_eq!(
        evaluate_start(Some("16.24.1"), "16.24.1", false).decision,
        StartDecision::Initialise
    );
}

#[test]
fn display_mapping_is_explicit_for_the_confirmed_season_only() {
    assert_eq!(official_display_number(family(16, 24)), Some((26, 24)));
    assert_eq!(official_display_number(family(16, 1)), Some((26, 1)));
    // No year arithmetic for unconfirmed seasons.
    assert_eq!(official_display_number(family(15, 24)), None);
    assert_eq!(official_display_number(family(17, 1)), None);
    assert_eq!(
        PatchLocale::display_number(family(16, 9)),
        Some("26.9".into())
    );
    assert_eq!(PatchLocale::display_number(family(17, 1)), None);
}

#[test]
fn candidate_display_is_major_plus_ten_besides_the_confirmed_season() {
    use companion_core::patch::candidate_display_number;
    // The confirmed season keeps its official number as the candidate.
    assert_eq!(candidate_display_number(family(16, 24)), Some((26, 24)));
    assert_eq!(
        PatchLocale::candidate_display(family(16, 1)),
        Some("26.1".into())
    );
    assert_eq!(
        PatchLocale::DeDe.candidate_article_path(family(16, 24)),
        PatchLocale::DeDe.article_path(family(16, 24))
    );
    // A new season is tried under major + 10 — as a candidate only; the
    // confirmed mapping stays absent until the season is verified.
    assert_eq!(official_display_number(family(17, 1)), None);
    assert_eq!(candidate_display_number(family(17, 1)), Some((27, 1)));
    assert_eq!(
        PatchLocale::candidate_display(family(17, 1)),
        Some("27.1".into())
    );
    assert_eq!(
        PatchLocale::DeDe
            .candidate_article_path(family(17, 1))
            .as_deref(),
        Some("/de-de/news/game-updates/league-of-legends-patch-27-1-notes")
    );
    assert_eq!(PatchLocale::DeDe.article_path(family(17, 1)), None);
}

#[test]
fn locale_mapping_covers_ui_languages_and_the_french_easter_egg() {
    assert_eq!(PatchLocale::from_ui_lang("en"), Some(PatchLocale::EnUs));
    assert_eq!(PatchLocale::from_ui_lang("de"), Some(PatchLocale::DeDe));
    assert_eq!(PatchLocale::from_ui_lang("es"), Some(PatchLocale::EsEs));
    assert_eq!(PatchLocale::from_ui_lang("ko"), Some(PatchLocale::KoKr));
    assert_eq!(PatchLocale::from_ui_lang("fr"), Some(PatchLocale::EnUs));
    assert_eq!(PatchLocale::from_ui_lang("DE-de"), Some(PatchLocale::DeDe));
    assert_eq!(PatchLocale::from_ui_lang("xx"), None);
    assert_eq!(PatchLocale::from_ui_lang(""), None);
    assert_eq!(
        PatchLocale::DeDe.index_path(),
        "/de-de/news/tags/patch-notes/"
    );
    assert_eq!(
        PatchLocale::DeDe.article_path(family(16, 24)),
        Some("/de-de/news/game-updates/league-of-legends-patch-26-24-notes".into())
    );
    assert_eq!(PatchLocale::DeDe.article_path(family(17, 1)), None);
}

#[test]
fn number_token_does_not_match_inside_other_numbers() {
    assert!(contains_number_token(
        "League of Legends – Patchnotizen 26.24",
        "26.24"
    ));
    assert!(contains_number_token("Patch 26.24 Notes", "26.24"));
    assert!(!contains_number_token("126.24", "26.24"));
    assert!(!contains_number_token("26.240", "26.24"));
    assert!(!contains_number_token("26.24.1", "26.24"));
    assert!(!contains_number_token("26.23", "26.24"));
    assert!(!contains_number_token("", "26.24"));
    assert!(!contains_number_token("26.24", ""));
}

fn release(locale: PatchLocale) -> PatchRelease {
    let fam = family(16, 24);
    PatchRelease {
        family: fam.as_str(),
        display: "26.24".into(),
        locale: locale.as_str().into(),
        title: "League of Legends – Patchnotizen 26.24".into(),
        date: Some("2026-12-08T19:00:00.000Z".into()),
        source_path: locale.article_path(fam).unwrap(),
        index_path: locale.index_path(),
        blocks: vec![PatchBlock::Paragraph {
            text: "Hallo".into(),
        }],
        champion_changes: vec![ChampionChange {
            slug: Some("akshan".into()),
            anchor: Some("patch-akshan".into()),
            title: "Akshan".into(),
            blocks: vec![PatchBlock::Paragraph {
                text: "Buff".into(),
            }],
        }],
    }
}

#[test]
fn release_matches_only_its_own_family_and_locale() {
    let de = release(PatchLocale::DeDe);
    assert!(de.matches(family(16, 24), PatchLocale::DeDe));
    assert!(!de.matches(family(16, 23), PatchLocale::DeDe));
    assert!(!de.matches(family(16, 24), PatchLocale::EnUs));

    let mut tampered = de.clone();
    tampered.source_path = "/de-de/news/game-updates/league-of-legends-patch-26-23-notes".into();
    assert!(!tampered.matches(family(16, 24), PatchLocale::DeDe));

    let mut tampered = de.clone();
    tampered.title = "League of Legends Patchnotizen 26.23".into();
    assert!(!tampered.matches(family(16, 24), PatchLocale::DeDe));

    let mut tampered = de;
    tampered.blocks = vec![PatchBlock::Heading {
        level: 2,
        text: "Champions".into(),
        anchor: None,
        ability_file: None,
        item_id: None,
    }];
    assert!(!tampered.matches(family(16, 24), PatchLocale::DeDe));
    tampered.blocks.clear();
    assert!(!tampered.matches(family(16, 24), PatchLocale::DeDe));
}

#[test]
fn cache_status_serializes_camel_case() {
    assert_eq!(
        serde_json::to_string(&CacheStatus::Stale).unwrap(),
        "\"stale\""
    );
    assert_eq!(
        serde_json::from_str::<CacheStatus>("\"fresh\"").unwrap(),
        CacheStatus::Fresh
    );
}

#[test]
fn headings_cached_before_the_ability_file_still_deserialize() {
    let old: PatchBlock =
        serde_json::from_str(r#"{"kind":"heading","level":4,"text":"E","anchor":"x"}"#).unwrap();
    assert_eq!(
        old,
        PatchBlock::Heading {
            level: 4,
            text: "E".into(),
            anchor: Some("x".into()),
            ability_file: None,
            item_id: None,
        }
    );
    let new = PatchBlock::Heading {
        level: 4,
        text: "E".into(),
        anchor: None,
        ability_file: Some("AkshanE.png".into()),
        item_id: None,
    };
    let value = serde_json::to_value(&new).unwrap();
    assert_eq!(value["abilityFile"], "AkshanE.png");
    assert_eq!(serde_json::from_value::<PatchBlock>(value).unwrap(), new);
}

#[test]
fn release_round_trips_through_json() {
    let value = serde_json::to_value(release(PatchLocale::KoKr)).unwrap();
    assert_eq!(value["family"], "16.24");
    assert_eq!(value["display"], "26.24");
    assert_eq!(value["locale"], "ko-kr");
    assert_eq!(value["blocks"][0]["kind"], "paragraph");
    assert_eq!(value["championChanges"][0]["slug"], "akshan");
    let back: PatchRelease = serde_json::from_value(value).unwrap();
    assert!(back.matches(family(16, 24), PatchLocale::KoKr));
}
