//! Feature 06 backend slice: recorded official fixtures (trimmed real
//! de-de index/article for patch 26.24), strict official-URL handling,
//! fail-closed parsing, exact index matching with no newest-article
//! fallback, the two-family disk cache and stale/offline orchestration.
//! No test here touches the network.

use companion_backend::patch_notes::{
    article_url, browser_url, find_article_path, get_patch_notes, index_url, official_path,
    open_official_url, parse_article, parse_official_patch_path, redirect_allowed, PatchCache,
    PatchError, PatchNotesOutcome, PatchSource, PatchTarget, PatchUnavailable,
};
use companion_core::patch::{CacheStatus, PatchFamily, PatchLocale};
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const INDEX_DE: &str = include_str!("fixtures/patch_notes/index-de-de.html");
const ARTICLE_DE: &str = include_str!("fixtures/patch_notes/article-26-24-de-de.html");

fn family(major: u32, minor: u32) -> PatchFamily {
    PatchFamily { major, minor }
}

fn article_text(release: &companion_core::patch::PatchRelease) -> String {
    let mut out = String::new();
    for block in &release.blocks {
        out.push_str(block.text());
        out.push('\n');
        if let companion_core::patch::PatchBlock::List { items, .. } = block {
            out.push_str(&items.join("\n"));
            out.push('\n');
        }
        if let companion_core::patch::PatchBlock::Table { rows, .. } = block {
            for row in rows {
                out.push_str(&row.join(" | "));
                out.push('\n');
            }
        }
    }
    out
}

// ---- recorded fixtures: index selection ---------------------------------------

#[test]
fn index_selects_the_exact_article_by_slug_and_title() {
    let path = find_article_path(INDEX_DE, PatchLocale::DeDe, family(16, 24)).unwrap();
    assert_eq!(
        path,
        "/de-de/news/game-updates/league-of-legends-patch-26-24-notes"
    );
    // The older card resolves through the same table.
    assert_eq!(
        find_article_path(INDEX_DE, PatchLocale::DeDe, family(16, 23)).unwrap(),
        "/de-de/news/game-updates/league-of-legends-patch-26-23-notes"
    );
    // A locale whose index this is not: no match, no fallback.
    assert!(matches!(
        find_article_path(INDEX_DE, PatchLocale::EnUs, family(16, 24)),
        Err(PatchError::ArticleNotFound)
    ));
}

#[test]
fn index_never_falls_back_to_the_newest_article() {
    // The fixture carries a 26.25 card (newer than the request); asking
    // for 26.26 must fail instead of picking it.
    let err = find_article_path(INDEX_DE, PatchLocale::DeDe, family(16, 26))
        .expect_err("no fallback expected");
    assert!(matches!(err, PatchError::ArticleNotFound));
}

#[test]
fn index_rejects_slug_title_mismatch_and_duplicates() {
    let slug_only = r#"<a href="/de-de/news/game-updates/league-of-legends-patch-26-24-notes"><span>Patchnotizen 26.23</span></a>"#;
    assert!(matches!(
        find_article_path(slug_only, PatchLocale::DeDe, family(16, 24)),
        Err(PatchError::ArticleNotFound)
    ));
    let duplicate = format!(
        "{slug}{slug}",
        slug = r#"<a aria-label="League of Legends – Patchnotizen 26.24" href="/de-de/news/game-updates/league-of-legends-patch-26-24-notes"><span>26.24</span></a>"#
    );
    assert!(matches!(
        find_article_path(&duplicate, PatchLocale::DeDe, family(16, 24)),
        Err(PatchError::AmbiguousArticle)
    ));
    // Title in link text alone (no aria-label) also counts.
    let text_only = r#"<a href="/de-de/news/game-updates/league-of-legends-patch-26-24-notes"><span>League of Legends – Patchnotizen 26.24</span></a>"#;
    assert!(find_article_path(text_only, PatchLocale::DeDe, family(16, 24)).is_ok());
}

#[test]
fn candidate_season_matches_only_a_unique_exact_index_entry() {
    // D1 option B: family 17.1 is tried as official 27.1. The recorded
    // index carries no 27.1 entry, so there is no match — never a guess.
    assert!(matches!(
        find_article_path(INDEX_DE, PatchLocale::DeDe, family(17, 1)),
        Err(PatchError::ArticleNotFound)
    ));
    let candidate = r#"<a href="/de-de/news/game-updates/league-of-legends-patch-27-1-notes"><span>League of Legends – Patchnotizen 27.1</span></a>"#;
    assert_eq!(
        find_article_path(candidate, PatchLocale::DeDe, family(17, 1)).unwrap(),
        "/de-de/news/game-updates/league-of-legends-patch-27-1-notes"
    );
    // Two exact entries stay ambiguous, and a slug whose title names
    // another number never counts.
    let duplicate = format!("{candidate}{candidate}");
    assert!(matches!(
        find_article_path(&duplicate, PatchLocale::DeDe, family(17, 1)),
        Err(PatchError::AmbiguousArticle)
    ));
    let slug_only = r#"<a href="/de-de/news/game-updates/league-of-legends-patch-27-1-notes"><span>Patchnotizen 27.2</span></a>"#;
    assert!(matches!(
        find_article_path(slug_only, PatchLocale::DeDe, family(17, 1)),
        Err(PatchError::ArticleNotFound)
    ));
}

// ---- recorded fixtures: article parsing ----------------------------------------

#[test]
fn article_fixture_parses_title_date_blocks_and_champions() {
    let release = parse_article(
        ARTICLE_DE,
        PatchLocale::DeDe,
        family(16, 24),
        "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
    )
    .unwrap();
    assert_eq!(release.family, "16.24");
    assert_eq!(release.display, "26.24");
    assert_eq!(release.locale, "de-de");
    assert_eq!(release.title, "League of Legends – Patchnotizen 26.24");
    assert_eq!(release.date.as_deref(), Some("2026-12-08T19:00:00.000Z"));
    assert!(release.matches(family(16, 24), PatchLocale::DeDe));

    let text = article_text(&release);
    // Intro contextual quote and a before/after damage line survive.
    assert!(text.contains("Frohe Festtage"), "{text}");
    assert!(text.contains("8 / 16 / 24 / 32 / 40"), "{text}");
    assert!(text.contains("12 / 21 / 30 / 39 / 48"), "{text}");
    // The synthetic (documented in the fixture) system table is kept.
    assert!(text.contains("Goldstart | 500 | 550"), "{text}");
    // Script, navigation and embed content never become text.
    assert!(!text.contains("must-not-appear"), "{text}");
    assert!(!text.contains("tracker"), "{text}");
    assert!(!text.contains("evil.example"), "{text}");

    let slugs: Vec<&str> = release
        .champion_changes
        .iter()
        .filter_map(|c| c.slug.as_deref())
        .collect();
    assert_eq!(slugs, ["akshan", "briar"]);
    let akshan = &release.champion_changes[0];
    assert_eq!(akshan.title, "Akshan");
    assert_eq!(akshan.anchor.as_deref(), Some("patch-akshan"));
    assert!(!akshan.blocks.is_empty());
    let joined: String = akshan
        .blocks
        .iter()
        .map(|b| b.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        joined.contains("Heldenhafter Schwung") || joined.contains("Schaden"),
        "{joined}"
    );
}

#[test]
fn ability_headings_keep_only_the_exact_spell_file_name() {
    let release = parse_article(
        ARTICLE_DE,
        PatchLocale::DeDe,
        family(16, 24),
        "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
    )
    .unwrap();
    let files: Vec<&str> = release.champion_changes[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            companion_core::patch::PatchBlock::Heading { ability_file, .. } => {
                ability_file.as_deref()
            }
            _ => None,
        })
        .collect();
    assert_eq!(files, ["AkshanE.png", "AkshanR.png"]);

    let hostile = ARTICLE_DE.replace(
        "https://am-a.akamaihd.net/image?f=https://ddragon.leagueoflegends.com/cdn/16.23.1/img/spell/AkshanE.png",
        "https://evil.example/cdn/16.23.1/img/spell/AkshanE.png",
    );
    let release = parse_article(
        &hostile,
        PatchLocale::DeDe,
        family(16, 24),
        "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
    )
    .unwrap();
    assert!(release.champion_changes[0].blocks.iter().all(|block| !matches!(
        block,
        companion_core::patch::PatchBlock::Heading { ability_file: Some(f), .. } if f == "AkshanE.png"
    )));
}

#[test]
fn article_rejects_wrong_family_wrong_title_and_bad_structure() {
    // Source path of a different family than requested.
    assert!(parse_article(
        ARTICLE_DE,
        PatchLocale::DeDe,
        family(16, 23),
        "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
    )
    .is_err());
    // Title mismatch (container present, wrong number).
    let wrong_title = ARTICLE_DE.replace("Patchnotizen 26.24</h1>", "Patchnotizen 26.23</h1>");
    assert!(matches!(
        parse_article(
            &wrong_title,
            PatchLocale::DeDe,
            family(16, 24),
            "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
        ),
        Err(PatchError::TitleMismatch)
    ));
    // Missing container.
    let no_container =
        "<html><body><h1>League of Legends – Patchnotizen 26.24</h1><p>x</p></body></html>";
    assert!(matches!(
        parse_article(
            no_container,
            PatchLocale::DeDe,
            family(16, 24),
            "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
        ),
        Err(PatchError::UnrecognizedStructure)
    ));
    // Duplicate container is ambiguous structure, not a first-match win.
    let duplicated = ARTICLE_DE.replacen(
        "</body>",
        r#"<div id="patch-notes-container"><p>extra</p></div></body>"#,
        1,
    );
    assert!(matches!(
        parse_article(
            &duplicated,
            PatchLocale::DeDe,
            family(16, 24),
            "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
        ),
        Err(PatchError::UnrecognizedStructure)
    ));
    // A candidate-season article parses only under its candidate
    // number: the 26.24 fixture under family 17.1 (candidate 27.1)
    // fails its title check, while a 27.1 article parses and matches.
    assert!(matches!(
        parse_article(
            ARTICLE_DE,
            PatchLocale::DeDe,
            family(17, 1),
            "/de-de/news/game-updates/league-of-legends-patch-27-1-notes",
        ),
        Err(PatchError::TitleMismatch)
    ));
    let candidate_article = ARTICLE_DE
        .replace("Patchnotizen 26.24</h1>", "Patchnotizen 27.1</h1>")
        .replace("patch-26-24-notes", "patch-27-1-notes");
    let candidate_release = parse_article(
        &candidate_article,
        PatchLocale::DeDe,
        family(17, 1),
        "/de-de/news/game-updates/league-of-legends-patch-27-1-notes",
    )
    .unwrap();
    assert_eq!(candidate_release.family, "17.1");
    assert_eq!(candidate_release.display, "27.1");
    assert!(candidate_release.matches(family(17, 1), PatchLocale::DeDe));
    // Oversized input is refused before parsing.
    let big = "x".repeat(2 * 1024 * 1024 + 1);
    assert!(matches!(
        parse_article(
            &big,
            PatchLocale::DeDe,
            family(16, 24),
            "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
        ),
        Err(PatchError::TooLarge)
    ));
}

/// A minimal complete article (title token + container) around `inner`,
/// for the parser fixtures below.
fn mini_article(inner: &str) -> String {
    format!(
        "<html><body><h1>League of Legends – Patchnotizen 26.24</h1>\
         <div id=\"patch-notes-container\">{inner}</div></body></html>"
    )
}

const MINI_PATH: &str = "/de-de/news/game-updates/league-of-legends-patch-26-24-notes";

#[test]
fn parser_keeps_bare_text_and_inline_image_alt_in_order() {
    // Bare text nodes between elements are article content: the walk
    // must not drop them (mixed content of container/wrappers).
    let mixed = mini_article(
        "Direkttext <strong>fett</strong> danach<h2 id=\"patch-next\">Weiter</h2><p>Absatz</p>",
    );
    let release = parse_article(&mixed, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    let texts: Vec<&str> = release.blocks.iter().map(|b| b.text()).collect();
    assert_eq!(texts[0], "Direkttext fett danach", "{texts:?}");
    assert!(texts.contains(&"Weiter"));
    assert!(texts.contains(&"Absatz"));

    // An inline image inside a text paragraph keeps its alt text at the
    // place it stands; an image-only paragraph stays an image block.
    let with_image = mini_article(
        "<p>Vorher <img alt=\"Bildunterschrift\" src=\"x.png\"> nachher</p>\
         <p><img alt=\"Nur Bild\" src=\"y.png\"></p>",
    );
    let release = parse_article(&with_image, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    let texts: Vec<String> = release.blocks.iter().map(|b| b.text().to_owned()).collect();
    assert!(
        texts.contains(&"Vorher Bildunterschrift nachher".to_string()),
        "{texts:?}"
    );
    assert!(release.blocks.iter().any(|b| matches!(
        b,
        companion_core::patch::PatchBlock::Image { alt } if alt == "Nur Bild"
    )));
}

#[test]
fn wrapper_depth_is_not_counted_against_the_article_walk() {
    let wrapper = "<div>".repeat(80);
    let close = "</div>".repeat(80);
    let html = format!("<html><body><h1>League of Legends – Patchnotizen 26.24</h1>{wrapper}<div id=\"patch-notes-container\"><p>Inhalt</p></div>{close}</body></html>");
    let release = parse_article(&html, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    assert!(release.blocks.iter().any(|block| block.text() == "Inhalt"));
}

#[test]
fn excessive_depth_is_rejected_even_inside_inline_text() {
    // `span` is the inline case: `collect_text` recurses without a limit of
    // its own, so the container walk must reject the depth before it runs.
    for (tag, count) in [("div", 10_000), ("span", 10_000)] {
        let body = format!(
            "{}Text{}",
            format!("<{tag}>").repeat(count),
            format!("</{tag}>").repeat(count)
        );
        assert!(
            matches!(
                parse_article(
                    &mini_article(&body),
                    PatchLocale::DeDe,
                    family(16, 24),
                    MINI_PATH
                ),
                Err(PatchError::TooLarge)
            ),
            "{tag}"
        );
    }
}

#[test]
fn deep_nesting_outside_the_container_is_read_without_recursion() {
    // The index anchors and the article `<h1>` are read outside the container
    // depth check. Their text must come out whatever the nesting depth, with
    // no stack use per level (a stack overflow would abort the process).
    let nested = |count: usize, text: &str| {
        format!(
            "{}{text}{}",
            "<span>".repeat(count),
            "</span>".repeat(count)
        )
    };
    let index = format!(
        "<a href=\"{MINI_PATH}\">{}</a>",
        nested(10_000, "League of Legends – Patchnotizen 26.24")
    );
    assert_eq!(
        find_article_path(&index, PatchLocale::DeDe, family(16, 24)).unwrap(),
        MINI_PATH
    );
    let article = format!(
        "<html><body><h1>{}</h1>\
         <div id=\"patch-notes-container\"><p>Inhalt</p></div></body></html>",
        nested(100_000, "League of Legends – Patchnotizen 26.24")
    );
    let release = parse_article(&article, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    assert_eq!(release.title, "League of Legends – Patchnotizen 26.24");
}

#[test]
fn all_list_items_table_cells_and_change_titles_share_the_budget() {
    let big = "x".repeat(32 * 1024 + 1);
    let many = format!("<li>{}</li>", "x".repeat(32 * 1024)).repeat(33);
    for body in [
        format!("<ul><li>x</li><li>{big}</li></ul>"),
        format!("<table><tr><td>x</td><td>{big}</td></tr></table>"),
        format!("<ul><li>x</li>{many}</ul>"),
        format!(
            "<p>Text</p>{}",
            "<h3 class='change-title' id='patch-ahri'>Ahri</h3>".repeat(4096)
        ),
        format!(
            "<p>Text</p><table>{}</table>",
            "<tr><td></td></tr>".repeat(4096)
        ),
    ] {
        assert!(
            matches!(
                parse_article(
                    &mini_article(&body),
                    PatchLocale::DeDe,
                    family(16, 24),
                    MINI_PATH
                ),
                Err(PatchError::TooLarge)
            ),
            "{}",
            &body[..32]
        );
    }
}

#[test]
fn table_headers_follow_the_source_cells_in_every_row() {
    let html = mini_article(
        "<table><thead><tr><th>Attribut</th><th>Wert</th></tr></thead>\
        <tbody><tr><th>Gold</th><td>500</td></tr></tbody></table>",
    );
    let release = parse_article(&html, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    let companion_core::patch::PatchBlock::Table { headers, .. } = &release.blocks[0] else {
        panic!("expected a table");
    };
    assert_eq!(headers, &[vec![true, true], vec![true, false]]);
}

#[test]
fn mixed_quotes_preserve_order_and_omit_non_content_subtrees() {
    let html = mini_article(
        "<blockquote>Start<p>Einleitung</p><ul><li>Änderung <img alt='Wert'></li></ul>\
         <p>Preis <button><img alt='versteckt'>Klick</button> Ende</p>Nachtrag</blockquote>\
         <table><tr><td></td><td>Wert <script>unsichtbar</script> 1</td></tr></table>",
    );
    let release = parse_article(&html, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    let texts: Vec<_> = release.blocks.iter().map(|b| b.text()).collect();
    assert_eq!(
        texts,
        [
            "Start",
            "Einleitung",
            "Änderung Wert",
            "Preis Ende",
            "Nachtrag",
            ""
        ]
    );
    assert!(matches!(
        &release.blocks[2],
        companion_core::patch::PatchBlock::List { .. }
    ));
    assert!(article_text(&release).contains("Wert 1"));
}

#[test]
fn only_the_champion_section_admits_a_title_without_a_slug() {
    let html = mini_article(
        "<h2 id='patch-champions'>Champions</h2><h3 class='change-title'>Ahri</h3><p>Buff</p>\
         <h2 id='patch-items'>Gegenstände</h2><h3 class='change-title'>Ahri</h3><p>Preis</p>",
    );
    let release = parse_article(&html, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    assert_eq!(release.champion_changes.len(), 1);
    let change = &release.champion_changes[0];
    assert_eq!(change.slug, None);
    assert_eq!(change.title, "Ahri");
    assert_eq!(change.blocks[0].text(), "Buff");
}

#[tokio::test]
async fn rejected_replacements_leave_the_last_good_article_intact() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let release = parsed_fixture();
    cache.store(&release, 1_000).unwrap();
    for body in [
        "<h2>Platzhalter</h2><p><button>Mehr</button></p>".to_owned(),
        format!("<ul><li>x</li><li>{}</li></ul>", "x".repeat(33_000)),
    ] {
        let mut source = FixtureSource::new();
        source.article_override = Some(mini_article(&body));
        let outcome = get_patch_notes(
            &source,
            &cache,
            family(16, 24),
            PatchLocale::DeDe,
            8_200,
            Duration::from_secs(4),
        )
        .await;
        assert_eq!(outcome.status, CacheStatus::Stale);
        assert_eq!(outcome.release.as_ref(), Some(&release));
        assert_eq!(
            cache.load(family(16, 24), PatchLocale::DeDe).unwrap().1,
            1_000
        );
    }
}

#[test]
fn parser_fails_closed_on_a_truncated_document() {
    // Container present and title right, but the page ends mid-article:
    // no closing </html> — an incomplete body is never a shorter article.
    let truncated = mini_article("<p>Halber Artikel</p>").replace("</body></html>", "");
    assert!(matches!(
        parse_article(&truncated, PatchLocale::DeDe, family(16, 24), MINI_PATH),
        Err(PatchError::UnrecognizedStructure)
    ));
    // The recorded fixture cut in the middle is truncated the same way.
    let cut: String = ARTICLE_DE.chars().take(3000).collect();
    assert!(matches!(
        parse_article(&cut, PatchLocale::DeDe, family(16, 24), MINI_PATH),
        Err(PatchError::UnrecognizedStructure)
    ));
}

#[test]
fn only_catalog_item_images_supply_an_item_id() {
    for (src, expected) in [
        (
            "https://ddragon.leagueoflegends.com/cdn/16.24.1/img/item/3031.png",
            Some(3031),
        ),
        ("https://example.org/cdn/16.24.1/img/item/3031.png", None),
        (
            "https://ddragon.leagueoflegends.com/cdn/16.24.1/img/item/3031.png?other",
            None,
        ),
    ] {
        let html = mini_article(&format!(
            r#"<h2 id="patch-items">Items</h2><h3 class="change-title" id="patch-edge"><img src="{src}">Klinge</h3><p>Kosten geändert.</p>"#
        ));
        let release = parse_article(&html, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
        let found = release.blocks.iter().find_map(|block| match block {
            companion_core::patch::PatchBlock::Heading {
                level: 3, item_id, ..
            } => Some(*item_id),
            _ => None,
        });
        assert_eq!(found, Some(expected));
        if expected.is_some() {
            assert!(release.champion_changes.is_empty());
        }
    }
}

#[test]
fn parser_slugs_wukong_and_never_makes_an_item_a_champion() {
    // The article's Wukong slug (`patch-wukong`, champion link `wukong`)
    // is kept verbatim — the MonkeyKing pairing is the app model's job.
    let wukong = mini_article(
        "<h3 class=\"change-title\" id=\"patch-wukong\">\
         <a href=\"https://www.leagueoflegends.com/en-us/champions/wukong/\">Wukong</a></h3>\
         <p>Wukong-Änderungen</p>",
    );
    let release = parse_article(&wukong, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    assert_eq!(release.champion_changes.len(), 1);
    assert_eq!(release.champion_changes[0].slug.as_deref(), Some("wukong"));
    assert_eq!(release.champion_changes[0].title, "Wukong");

    // One item heading ("patch-Iceborn-Gauntlet") shares the change-title
    // class with champions but is no champion: it stays a plain section
    // of the full article and never enters a champion group.
    let item = mini_article(
        "<h2 id=\"patch-items\">Gegenstände</h2>\
         <h3 class=\"change-title\" id=\"patch-Iceborn-Gauntlet\">Eisgeborner Panzerhandschuh</h3>\
         <ul><li><strong>Kosten</strong>: 2700 ⇒ 2500</li></ul>",
    );
    let release = parse_article(&item, PatchLocale::DeDe, family(16, 24), MINI_PATH).unwrap();
    assert!(
        release.champion_changes.is_empty(),
        "{:?}",
        release.champion_changes
    );
    let text = article_text(&release);
    assert!(text.contains("Eisgeborner Panzerhandschuh"), "{text}");
    assert!(text.contains("2700"), "{text}");
}

// ---- redirect policy (H10) --------------------------------------------------------

#[test]
fn redirect_policy_allows_exactly_the_trailing_slash_hop() {
    let article = "https://www.leagueoflegends.com/de-de/news/game-updates/league-of-legends-patch-26-24-notes";
    // The canonical 301 that only adds the trailing slash: allowed.
    assert!(redirect_allowed(&[article], &format!("{article}/")));
    // No hop yet, a second hop, and every other target: refused.
    assert!(!redirect_allowed(&[], &format!("{article}/")));
    assert!(!redirect_allowed(
        &[article, &format!("{article}/")],
        &format!("{article}//")
    ));
    for target in [
        article.to_owned(), // unchanged URL is no redirect to follow here
        format!("{article}/extra"),
        article.replace("26-24", "26-23") + "/",
        article.replace("https://", "http://") + "/",
        article.replace("www.leagueoflegends.com", "leagueoflegends.com") + "/",
        article.replace("www.leagueoflegends.com/", "www.leagueoflegends.com:8443/") + "/",
        format!("{article}/?utm=1"),
        format!("{article}/#frag"),
        "https://www.leagueoflegends.com/de-de/news/tags/patch-notes/".to_owned(),
    ] {
        assert!(!redirect_allowed(&[article], &target), "{target}");
    }
    // A previous URL that already ends in `/` gains no second slash.
    let index = "https://www.leagueoflegends.com/de-de/news/tags/patch-notes/";
    assert!(!redirect_allowed(&[index], &format!("{index}/")));
    // Unparseable input fails closed.
    assert!(!redirect_allowed(&[article], "keine url"));
    assert!(!redirect_allowed(&["keine url"], &format!("{article}/")));
}

// ---- strict official URL handling ------------------------------------------------

#[test]
fn official_path_accepts_only_the_exact_host_and_clean_paths() {
    let good = [
        "/de-de/news/tags/patch-notes/",
        "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
        "https://www.leagueoflegends.com/de-de/news/tags/patch-notes/",
        "https://www.leagueoflegends.com:443/de-de/news/tags/patch-notes/",
    ];
    for url in good {
        assert!(official_path(url).is_some(), "{url}");
    }
    for bad in [
        "http://www.leagueoflegends.com/de-de/news/tags/patch-notes/",
        "https://leagueoflegends.com/de-de/news/tags/patch-notes/",
        "https://www.leagueoflegends.com.evil.example/de-de/news/tags/patch-notes/",
        "https://user:pass@www.leagueoflegends.com/de-de/news/tags/patch-notes/",
        "https://www.leagueoflegends.com:8443/de-de/news/tags/patch-notes/",
        "//www.leagueoflegends.com/de-de/news/tags/patch-notes/",
        "https://www.leagueoflegends.com/de-de/news/tags/patch-notes/?x=1",
        "https://www.leagueoflegends.com/de-de/news/tags/patch-notes/#frag",
        "/de-de/news\\tags\\patch-notes\\",
        "/de-de/news/tags/patch-notes%2f..",
        "/de-de//news/tags/patch-notes/",
        "/de-de/news/../tags/patch-notes/",
        "https://evil.example/de-de/news/tags/patch-notes/",
        "",
    ] {
        assert_eq!(official_path(bad), None, "{bad}");
    }
}

#[test]
fn patch_paths_and_browser_urls_are_constructed_not_taken() {
    assert_eq!(
        parse_official_patch_path("/ko-kr/news/tags/patch-notes"),
        Some((PatchLocale::KoKr, PatchTarget::Index))
    );
    assert_eq!(
        index_url(PatchLocale::EsEs),
        "https://www.leagueoflegends.com/es-es/news/tags/patch-notes/"
    );
    assert_eq!(
        browser_url(PatchLocale::DeDe, family(16, 24), PatchTarget::Article).unwrap(),
        "https://www.leagueoflegends.com/de-de/news/game-updates/league-of-legends-patch-26-24-notes"
    );
    assert_eq!(
        browser_url(PatchLocale::DeDe, family(16, 24), PatchTarget::Index).unwrap(),
        index_url(PatchLocale::DeDe)
    );
    // A new season builds its candidate URL (major + 10); opening it is
    // still gated by the validated cache entry in the command layer.
    assert_eq!(
        browser_url(PatchLocale::DeDe, family(17, 1), PatchTarget::Article).unwrap(),
        "https://www.leagueoflegends.com/de-de/news/game-updates/league-of-legends-patch-27-1-notes"
    );
    assert_eq!(
        article_url(PatchLocale::EnUs, family(16, 24)).unwrap(),
        browser_url(PatchLocale::EnUs, family(16, 24), PatchTarget::Article).unwrap()
    );
    // The open action refuses anything that is not an official patch URL
    // (and therefore never spawns a browser for it).
    assert!(open_official_url("https://evil.example/x").is_err());
    assert!(open_official_url(
        "https://www.leagueoflegends.com/de-de/news/tags/patch-notes/?utm=1"
    )
    .is_err());
    assert!(open_official_url("cmd /C calc").is_err());
}

// ---- disk cache --------------------------------------------------------------------

fn parsed_fixture() -> companion_core::patch::PatchRelease {
    parse_article(
        ARTICLE_DE,
        PatchLocale::DeDe,
        family(16, 24),
        "/de-de/news/game-updates/league-of-legends-patch-26-24-notes",
    )
    .unwrap()
}

#[test]
fn cache_round_trips_and_misses_on_mismatch_or_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let release = parsed_fixture();
    cache.store(&release, 1_000).unwrap();
    let (loaded, fetched_at) = cache.load(family(16, 24), PatchLocale::DeDe).unwrap();
    assert_eq!(loaded, release);
    assert_eq!(fetched_at, 1_000);

    // Another family/locale never reads this entry.
    assert!(cache.load(family(16, 23), PatchLocale::DeDe).is_none());
    assert!(cache.load(family(16, 24), PatchLocale::EnUs).is_none());

    // Corrupt file is a miss, not an error or a partial release.
    std::fs::write(
        cache.path_for(family(16, 24), PatchLocale::DeDe),
        b"{not json",
    )
    .unwrap();
    assert!(cache.load(family(16, 24), PatchLocale::DeDe).is_none());

    // A release that does not match its own identity is refused.
    let mut tampered = parsed_fixture();
    tampered.source_path = "/de-de/news/game-updates/league-of-legends-patch-26-23-notes".into();
    assert!(cache.store(&tampered, 2_000).is_err());
}

#[test]
fn cache_keeps_only_the_two_newest_families() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    // Three families of the same locale; reuse the 26.24 release shape by
    // rewriting identity fields consistently per family.
    for (minor, at) in [(22u32, 100u64), (23, 200), (24, 300)] {
        let mut release = parsed_fixture();
        let fam = family(16, minor);
        release.family = fam.as_str();
        release.display = format!("26.{minor}");
        release.title = format!("League of Legends – Patchnotizen 26.{minor}");
        release.source_path = PatchLocale::DeDe.article_path(fam).unwrap();
        cache.store(&release, at).unwrap();
    }
    assert!(cache.load(family(16, 22), PatchLocale::DeDe).is_none());
    assert!(cache.load(family(16, 23), PatchLocale::DeDe).is_some());
    assert!(cache.load(family(16, 24), PatchLocale::DeDe).is_some());
}

// ---- orchestration with a fixture source -------------------------------------------

/// Serves the recorded fixtures, optionally failing one locale segment,
/// and counts calls. The English bytes are the German fixtures with the
/// locale segment rewritten, which is all the routing logic looks at.
#[derive(Clone)]
struct FixtureSource {
    calls: Arc<AtomicUsize>,
    fail_locale: Option<&'static str>,
    fail_all: bool,
    article_override: Option<String>,
    index_override: Option<String>,
}

impl FixtureSource {
    fn new() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            fail_locale: None,
            fail_all: false,
            article_override: None,
            index_override: None,
        }
    }
}

impl PatchSource for FixtureSource {
    fn fetch(&self, url: &str) -> impl Future<Output = Result<Vec<u8>, PatchError>> + Send {
        let calls = self.calls.clone();
        let fail_locale = self.fail_locale;
        let fail_all = self.fail_all;
        let article_override = self.article_override.clone();
        let index_override = self.index_override.clone();
        async move {
            calls.fetch_add(1, Ordering::Relaxed);
            let locale_of = |u: &str| {
                PatchLocale::ALL
                    .into_iter()
                    .find(|l| u.contains(&format!("/{}/", l.as_str())))
            };
            if fail_all {
                return Err(PatchError::Fetch("offline (fixture)".into()));
            }
            if let Some(fail) = fail_locale {
                let failed = PatchLocale::from_ui_lang(fail);
                if failed == locale_of(url) {
                    return Err(PatchError::Fetch("offline (fixture)".into()));
                }
            }
            let rewrite = |html: &str, url: &str| -> Vec<u8> {
                match locale_of(url) {
                    Some(PatchLocale::EnUs) => html.replace("de-de", "en-us").into_bytes(),
                    _ => html.as_bytes().to_vec(),
                }
            };
            if url.contains("/news/tags/patch-notes") {
                Ok(rewrite(index_override.as_deref().unwrap_or(INDEX_DE), url))
            } else if url.contains("/news/game-updates/") {
                match &article_override {
                    Some(html) => Ok(rewrite(html, url)),
                    None => Ok(rewrite(ARTICLE_DE, url)),
                }
            } else {
                Err(PatchError::Fetch(format!("unexpected url {url}")))
            }
        }
    }
}

struct SlowSource;

impl PatchSource for SlowSource {
    async fn fetch(&self, _url: &str) -> Result<Vec<u8>, PatchError> {
        tokio::time::sleep(Duration::from_secs(30)).await;
        unreachable!()
    }
}

#[tokio::test]
async fn fresh_fetch_then_cached_within_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let source = FixtureSource::new();

    let first: PatchNotesOutcome = get_patch_notes(
        &source,
        &cache,
        family(16, 24),
        PatchLocale::DeDe,
        1_000,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(first.status, CacheStatus::Fresh);
    assert!(first.release.is_some());
    assert_eq!(
        first.source_path(),
        Some("/de-de/news/game-updates/league-of-legends-patch-26-24-notes")
    );
    let calls_after_first = source.calls.load(Ordering::Relaxed);
    assert_eq!(calls_after_first, 2); // index + article

    let second = get_patch_notes(
        &source,
        &cache,
        family(16, 24),
        PatchLocale::DeDe,
        1_500,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(second.status, CacheStatus::Cached);
    assert_eq!(second.release, first.release);
    // Fresh cache is served without any network call.
    assert_eq!(source.calls.load(Ordering::Relaxed), calls_after_first);
}

#[tokio::test]
async fn offline_serves_stale_cache_and_unavailable_without_one() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let mut failing = FixtureSource::new();
    // Fully offline: the English fallback must fail too, otherwise it
    // would (correctly) serve a fresh English article.
    failing.fail_all = true;

    // No cache: unavailable, but the official index path stays available.
    let none = get_patch_notes(
        &failing,
        &cache,
        family(16, 24),
        PatchLocale::DeDe,
        1_000,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(none.status, CacheStatus::Unavailable);
    assert_eq!(none.unavailable, Some(PatchUnavailable::FetchFailed));
    assert_eq!(none.index_path, "/de-de/news/tags/patch-notes/");
    assert!(none.release.is_none());

    // Seed a validated cache entry, let it go stale, then go offline.
    cache.store(&parsed_fixture(), 1_000).unwrap();
    let stale = get_patch_notes(
        &failing,
        &cache,
        family(16, 24),
        PatchLocale::DeDe,
        1_000 + 7_200,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(stale.status, CacheStatus::Stale);
    assert_eq!(stale.release.as_ref().unwrap().family, "16.24");
    assert_eq!(stale.date(), Some("2026-12-08T19:00:00.000Z"));
    // The stale answer is never another patch's article.
    assert!(stale
        .release
        .as_ref()
        .unwrap()
        .matches(family(16, 24), PatchLocale::DeDe));
}

#[tokio::test]
async fn missing_translation_falls_back_to_english_with_flag() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let mut source = FixtureSource::new();
    source.fail_locale = Some("de");
    let outcome = get_patch_notes(
        &source,
        &cache,
        family(16, 24),
        PatchLocale::DeDe,
        1_000,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(outcome.status, CacheStatus::Fresh);
    assert!(outcome.language_fallback);
    assert_eq!(outcome.requested_locale, PatchLocale::DeDe);
    let release = outcome.release.unwrap();
    assert_eq!(release.locale, "en-us");
    assert!(release.matches(family(16, 24), PatchLocale::EnUs));
}

#[tokio::test]
async fn invalid_article_fails_closed_to_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let mut source = FixtureSource::new();
    source.article_override =
        Some("<html><body><h1>League of Legends – Patchnotizen 26.99</h1></body></html>".into());
    let outcome = get_patch_notes(
        &source,
        &cache,
        family(16, 24),
        PatchLocale::DeDe,
        1_000,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(outcome.status, CacheStatus::Unavailable);
    assert_eq!(outcome.unavailable, Some(PatchUnavailable::InvalidResponse));
    assert!(outcome.release.is_none());
    // Nothing invalid was cached.
    assert!(cache.load(family(16, 24), PatchLocale::DeDe).is_none());
    assert!(cache.load(family(16, 24), PatchLocale::EnUs).is_none());
}

#[tokio::test]
async fn candidate_season_without_an_index_entry_is_unavailable() {
    // D1 option B: the candidate season is fetched (index, then the
    // English fallback index), but with no exact 27.1 entry anywhere the
    // answer is unavailable — never another patch's article.
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let source = FixtureSource::new();
    let outcome = get_patch_notes(
        &source,
        &cache,
        family(17, 1),
        PatchLocale::DeDe,
        1_000,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(outcome.status, CacheStatus::Unavailable);
    assert_eq!(outcome.unavailable, Some(PatchUnavailable::ArticleNotFound));
    assert!(source.calls.load(Ordering::Relaxed) > 0);
    assert!(outcome.release.is_none());
    assert_eq!(outcome.index_path, "/de-de/news/tags/patch-notes/");
}

#[tokio::test]
async fn candidate_season_with_a_unique_index_entry_fetches_and_caches() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let mut source = FixtureSource::new();
    source.index_override = Some(
        r#"<html><body><a href="/de-de/news/game-updates/league-of-legends-patch-27-1-notes"><span>League of Legends – Patchnotizen 27.1</span></a></body></html>"#
            .to_owned(),
    );
    source.article_override = Some(
        ARTICLE_DE
            .replace("Patchnotizen 26.24</h1>", "Patchnotizen 27.1</h1>")
            .replace("patch-26-24-notes", "patch-27-1-notes"),
    );
    let outcome = get_patch_notes(
        &source,
        &cache,
        family(17, 1),
        PatchLocale::DeDe,
        1_000,
        Duration::from_secs(4),
    )
    .await;
    assert_eq!(outcome.status, CacheStatus::Fresh);
    let release = outcome.release.expect("the candidate article");
    assert_eq!(release.family, "17.1");
    assert_eq!(release.display, "27.1");
    assert!(release.matches(family(17, 1), PatchLocale::DeDe));
    // And the validated candidate is cached like a confirmed one.
    assert!(cache.load(family(17, 1), PatchLocale::DeDe).is_some());
}

#[tokio::test]
async fn budget_timeout_falls_back_to_cache_or_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let cache = PatchCache::new(dir.path());
    let outcome = get_patch_notes(
        &SlowSource,
        &cache,
        family(16, 24),
        PatchLocale::DeDe,
        1_000,
        Duration::from_millis(50),
    )
    .await;
    assert_eq!(outcome.status, CacheStatus::Unavailable);
    assert_eq!(outcome.unavailable, Some(PatchUnavailable::FetchFailed));
}
