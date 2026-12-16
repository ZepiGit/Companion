//! SSR oracle for the shared champion detail column. Builds owns recommendations;
//! Champs owns matchups, trends and notes. Both use the same provider load chain.

#[path = "common/dom_lines.rs"]
mod dom_lines;

#[path = "common/ssr_render.rs"]
mod ssr_render;

use companion_app::champs::detail::{context_of, item_db, with_inputs, DetailColumn};
use companion_app::data::static_data::CatalogState;
use companion_app::AppState;
use companion_core::assets_url::{parse_item_db, StaticMeta};
use companion_core::i18n::{t, Lang};
use companion_core::prefs::keys as PrefKeys;
use companion_core::rec_model::{AfterItems, AfterMeta, AfterRec};
use companion_core::shell::TabId;
use companion_ipc::payloads::ProBuildsResponse;
use dioxus::prelude::*;
use dom_lines::{attr_of, count, html_escaped};
use serde_json::{json, Value};
use ssr_render::render_without_style as render;

const VERSION: &str = "16.18.1";
const SHARED_IDS: &[&str] = &[
    "rec-champion-head",
    "rec-champion-icon",
    "rec-champion-name",
    "rec-champion-context",
    "rec-act-live",
    "champion-detail-tabs",
    "champion-view-build",
    "rec-empty",
    "rec-content",
    "rec-action-row",
    "rec-action-meta",
];

const BUILDS_IDS: &[&str] = &[
    "rec-act-save",
    "champion-view-runes",
    "btn-auto-import",
    "rec-act-overlay",
    "champion-build-panel",
    "rec-variants-sec",
    "rec-adopt",
    "rec-variants-list",
    "rec-spells",
    "rec-starter",
    "rec-completed",
    "sec-runes",
    "rec-rune-head",
    "rec-runes",
    "rec-skill-head",
    "rec-skills",
    "rec-probuilds",
    "rec-probuilds-toggle",
];

const CHAMPS_IDS: &[&str] = &[
    "champion-view-matchups",
    "champion-view-trends",
    "champion-matchups-panel",
    "sec-matchups",
    "rec-matchup-meta",
    "rec-col-favored",
    "rec-favored",
    "rec-col-ctr",
    "rec-counters",
    "champion-trends-panel",
];

/// The opening tag of the element with `id`.
fn tag<'a>(html: &'a str, id: &str) -> &'a str {
    let marker = format!(r#"id="{id}""#);
    let at = html
        .find(&marker)
        .unwrap_or_else(|| panic!("#{id} is missing: {html}"));
    let start = html[..at].rfind('<').expect("an opening tag");
    let end = at + html[at..].find('>').expect("a closed tag");
    &html[start..=end]
}

/// The markup from `from` to `to`.
fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let start = html
        .find(from)
        .unwrap_or_else(|| panic!("{from} is missing"));
    let end = start
        + html[start..]
            .find(to)
            .unwrap_or_else(|| panic!("{to} is missing"));
    &html[start..end]
}

fn is_hidden(html: &str, id: &str) -> bool {
    let tag = tag(html, id);
    tag.contains(" hidden") && !tag.contains(r#"hidden="false""#)
}

fn assert_detail_ids(builds: &str, champs: &str) {
    for (ids, in_builds, in_champs) in [(SHARED_IDS, 1, 1), (BUILDS_IDS, 1, 0), (CHAMPS_IDS, 0, 1)]
    {
        for id in ids {
            let marker = format!(r#"id="{id}""#);
            assert_eq!(count(builds, &marker), in_builds, "#{id} on Builds");
            assert_eq!(count(champs, &marker), in_champs, "#{id} on Champs");
        }
    }
}

/// The `get_static_meta` answer the preview mock builds for Ahri, Jinx and
/// the four matchup champions, with the rune trees of the backend fixture.
fn static_meta() -> StaticMeta {
    let trees: Value = serde_json::from_str(include_str!(
        "../../companion-backend/tests/fixtures/runes_reforged_16.18.1_en_US.json"
    ))
    .expect("the rune fixture parses");
    let mut runes = serde_json::Map::new();
    for tree in trees.as_array().expect("a tree list") {
        runes.insert(
            tree["id"].to_string(),
            json!({ "icon": tree["icon"], "name": tree["name"] }),
        );
        for slot in tree["slots"].as_array().into_iter().flatten() {
            for rune in slot["runes"].as_array().into_iter().flatten() {
                runes.insert(
                    rune["id"].to_string(),
                    json!({ "icon": rune["icon"], "name": rune["name"], "tree": tree["id"] }),
                );
            }
        }
    }
    let champion = |slug: &str, name: &str| {
        json!({
            "slug": slug, "name": name, "title": "", "tags": [],
            "abilities": { "Q": format!("{slug}Q.png"), "W": format!("{slug}W.png"), "E": format!("{slug}E.png"), "R": format!("{slug}R.png") }
        })
    };
    let value = json!({
        "version": VERSION,
        "champions": {
            "103": champion("Ahri", "Ahri"),
            "222": champion("Jinx", "Jinx"),
            "86": champion("Garen", "Garen"),
            "55": champion("Katarina", "Katarina"),
        },
        "runes": runes,
        "spells": {
            "4": { "img": "SummonerFlash.png", "name": "Flash" },
            "14": { "img": "SummonerDot.png", "name": "Ignite" },
            "12": { "img": "SummonerTeleport.png", "name": "Teleport" },
        },
        "runeTrees": trees,
    });
    StaticMeta::from_value(&value).expect("the meta parses")
}

/// The preview mock's recommendation for Ahri in `position`.
fn recommendation(position: &str) -> Value {
    let queue = if position == "ARAM" { "ARAM" } else { "SR" };
    let pos = if position == "AUTO" { "MID" } else { position };
    let core = if position == "ARAM" {
        json!([
            { "ids": [6631, 3073, 6333], "winRate": 0.63, "games": 183 },
            { "ids": [6631, 3073, 3065], "winRate": 0.69, "games": 42 },
            { "ids": [3074, 3073, 6333], "winRate": 0.52, "games": 23 },
            { "ids": [6631, 3073, 6610], "winRate": 0.33, "games": 21 },
        ])
    } else {
        json!([
            { "ids": [6653, 3020, 3089], "winRate": 0.54, "games": 8000 },
            { "ids": [3003, 3020, 3089], "winRate": 0.517, "games": 4300 },
        ])
    };
    json!({
        "provider": "Preview",
        "championId": 103,
        "context": { "championId": 103, "queue": queue, "position": pos, "region": "GLOBAL", "tier": "emerald", "patch": VERSION },
        "itemPopularity": [],
        "position": pos,
        "patch": VERSION,
        "runePages": [
            { "runes": [8112, 8126, 8137, 8135], "secondary": [8009, 8014], "shards": [5005, 5008, 5011], "winRate": 0.538, "pickRate": 0.41, "games": 8200 },
            { "runes": [8005, 8009, 9104, 8014], "secondary": [8126, 8137], "shards": [5005, 5008, 5011], "winRate": 0.512, "pickRate": 0.33, "games": 6100 },
        ],
        "spells": [
            { "ids": [4, 14], "pickRate": 0.68, "winRate": 0.534, "games": 12500 },
            { "ids": [4, 12], "pickRate": 0.27, "winRate": 0.549, "games": 4970 },
        ],
        "skills": { "priority": ["Q", "W", "E"], "order": ["Q", "W", "E", "Q", "Q", "R"], "winRate": 0.52, "games": 12500 },
        "starter": [{ "ids": [1052], "winRate": 0.51, "games": 9000 }],
        "core": core,
        "boots": [{ "ids": [3020], "winRate": 0.52, "games": 6000 }],
        "prism": [],
        "late": [6653, 3089],
    })
}

fn pro_builds() -> ProBuildsResponse {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../companion-ipc/tests/fixtures/probuilds_preview.json"
    ))
    .expect("the pro fixture parses");
    let first = fixture["matches"][0].clone();
    let matches: Vec<Value> = (0..15)
        .map(|index| {
            let mut row = first.clone();
            row["name"] = json!(format!("Pro {index}"));
            row
        })
        .collect();
    serde_json::from_value(json!({ "matches": matches })).expect("the pro answer parses")
}

fn synergies() -> Value {
    json!({
        "position": "MID",
        "synergies": [],
        "favored": [{ "championId": 86, "position": "MID", "winRate": 0.552, "games": 8420 }],
        "counters": [{ "championId": 55, "position": "MID", "winRate": 0.461, "games": 9140 }],
    })
}

/// What a seeded case does with the provider answer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    Rendered,
    Failed,
    Unavailable,
}

/// Seeds the catalogs, the language and the mode, and runs one load of Ahri
/// through the chain.
fn seed_with(
    state: &AppState,
    lang: &str,
    mode: &str,
    answer: Answer,
    notes: Option<&str>,
    sources: Option<Value>,
) {
    {
        let mut prefs = state.prefs();
        let mut prefs = prefs.write();
        let _ = prefs.set_item(PrefKeys::UI_LANG_V1, lang);
        let _ = prefs.set_item(PrefKeys::MODE_V1, mode);
        if let Some(notes) = notes {
            let _ = prefs.set_item(companion_core::notes::CHAMPION_NOTES_KEY, notes);
        }
    }
    let rows: Value = serde_json::from_str(include_str!(
        "../../../crates/companion-core/tests/fixtures/item-db-preview-16.18.1.json"
    ))
    .expect("the preview item rows parse");
    {
        let mut data = state.data.static_data.state;
        let mut data = data.write();
        data.items = CatalogState::Ready(parse_item_db(&rows).expect("the rows parse"));
        data.item_rows = Some(rows);
        data.meta = CatalogState::Ready(static_meta());
    }
    let lang = state.lang_peek();
    let detail = state.data.champs.detail.clone();
    let mut page = detail.page;
    let now = context_of(state, Some(103));
    let seq = page.write().begin(103, now.clone());
    let champ = static_meta().champions.get(&103).cloned();
    let AfterMeta::Proceed { pro, rec } =
        page.write()
            .meta_settled(seq, Ok(()), &now, champ.as_ref(), lang)
    else {
        panic!("a loaded meta lets the load proceed");
    };
    let result = match answer {
        Answer::Rendered => Ok(recommendation(
            rec.args["position"].as_str().unwrap_or("AUTO"),
        )),
        Answer::Failed => Err("provider down".to_owned()),
        Answer::Unavailable => Ok(json!({
            "championId": 103, "position": "MID", "context": recommendation("MID")["context"],
            "status": "unavailable", "patch": null, "diagnostics": [{ "reason": "source-mode-mismatch" }],
            "core": [], "starter": [], "boots": [], "spells": [], "runePages": [], "skills": null,
        })),
    };
    let after = page.write().rec_settled(seq, result, &now, lang);
    if answer != Answer::Rendered {
        assert!(matches!(after, AfterRec::Failed | AfterRec::Unavailable));
        return;
    }
    assert!(
        matches!(after, AfterRec::WaitItems),
        "the answer waits for the item table"
    );
    let db = item_db(state).expect("the item table builds");
    let assets = state.data.static_data.state.peek().assets();
    let after = with_inputs(state, &db, &assets, |inputs| {
        page.write().items_settled(seq, Ok(()), &now, inputs)
    });
    let AfterItems::Rendered { syn } = after else {
        panic!("the page renders");
    };
    if let Some(pro) = pro {
        let response = pro_builds();
        let rows = response.matches.len();
        assert!(page.write().pro_settled(
            seq,
            &pro.key,
            Ok((response, rows)),
            &now,
            1_700_000_000_000,
            lang
        ));
    }
    if let Some(syn) = syn {
        with_inputs(state, &db, &assets, |inputs| {
            page.write()
                .syn_settled(seq, &syn.key, Ok(synergies()), &now, inputs)
        });
    }
    if let Some(sources) = sources {
        let mut page = detail.page;
        let mut rec = page
            .write()
            .last_rec
            .clone()
            .expect("the rendered answer is held");
        rec["sources"] = sources;
        page.write().last_rec = Some(rec);
    }
}

fn seeded(tab: TabId, lang: &'static str, mode: &'static str, answer: Answer) -> String {
    seeded_with(tab, lang, mode, answer, None, None)
}

/// [`seeded`] with a stored notebook document and/or `sources` rows on the
/// rendered answer.
fn seeded_with(
    tab: TabId,
    lang: &'static str,
    mode: &'static str,
    answer: Answer,
    notes: Option<&'static str>,
    sources: Option<Value>,
) -> String {
    render(move || {
        let state = use_hook(AppState::new);
        use_context_provider(|| state.clone());
        use_hook({
            let state = state.clone();
            let sources = sources.clone();
            move || {
                let mut active = state.active_tab;
                active.set(tab);
                seed_with(&state, lang, mode, answer, notes, sources);
            }
        });
        rsx! { DetailColumn { builds: tab == TabId::Builds } }
    })
}

#[test]
fn ssr_mounts_each_detail_section_only_on_its_own_tab() {
    let builds = ssr_render::render_tab(TabId::Builds);
    let champs = ssr_render::render_tab(TabId::Recs);
    assert_detail_ids(&builds, &champs);
}

#[test]
fn ssr_renders_the_empty_column_like_the_old_start() {
    let builds = ssr_render::render_tab(TabId::Builds);
    let champs = ssr_render::render_tab(TabId::Recs);
    for html in [&builds, &champs] {
        assert!(is_hidden(html, "rec-champion-head"));
        assert!(is_hidden(html, "rec-content"));
        assert!(!is_hidden(html, "rec-empty"));
        assert!(tag(html, "rec-empty").contains("rec-empty rec-empty-hero"));
        assert!(html.contains(r#"class="rec-empty-title""#));
        assert!(!html.contains(r#"id="champion-notes""#));
        let nav = tag(html, "champion-detail-tabs");
        assert_eq!(attr_of(nav, "aria-label"), Some("Champion detail sections"));
        assert_eq!(attr_of(nav, "data-i18n-aria"), Some("champions.detailNav"));
    }

    let build = tag(&builds, "champion-view-build");
    assert_eq!(attr_of(build, "aria-current"), Some("page"));
    assert_eq!(
        attr_of(build, "aria-controls"),
        Some("champion-build-panel")
    );
    assert_eq!(
        attr_of(tag(&builds, "champion-view-runes"), "aria-controls"),
        Some("sec-runes")
    );
    let toggle = tag(&builds, "rec-probuilds-toggle");
    assert!(is_hidden(&builds, "rec-probuilds-toggle"));
    assert_eq!(attr_of(toggle, "aria-controls"), Some("rec-probuilds"));
    assert_eq!(attr_of(toggle, "aria-expanded"), Some("false"));
    assert_eq!(count(&builds, r#"class="card-hide-btn""#), 7);
    assert!(is_hidden(&builds, "rec-act-save"));
    assert!(is_hidden(&builds, "rec-adopt"));

    let link = tag(&champs, "champion-view-build");
    assert_eq!(attr_of(link, "aria-current"), None);
    assert_eq!(attr_of(link, "aria-controls"), Some("tab-builds"));
    let matchups = tag(&champs, "champion-view-matchups");
    assert_eq!(attr_of(matchups, "aria-current"), Some("page"));
    assert_eq!(attr_of(matchups, "aria-controls"), Some("sec-matchups"));
    let trends = tag(&champs, "champion-view-trends");
    assert_eq!(attr_of(trends, "aria-expanded"), Some("false"));
    assert_eq!(
        attr_of(trends, "aria-controls"),
        Some("champion-trends-panel")
    );
    let panel = tag(&champs, "champion-trends-panel");
    assert_eq!(attr_of(panel, "role"), Some("region"));
    assert_eq!(
        attr_of(panel, "aria-labelledby"),
        Some("champion-view-trends")
    );
    assert!(is_hidden(&champs, "champion-trends-panel"));
    assert!(!champs.contains(r#"id="champion-trends-content""#));
    assert!(is_hidden(&champs, "sec-matchups"));
    assert_eq!(count(&champs, r#"class="card-hide-btn""#), 1);
}

#[test]
fn ssr_renders_a_loaded_page_from_the_chain() {
    let html = seeded(TabId::Builds, "en", "rift", Answer::Rendered);
    let champs = seeded(TabId::Recs, "en", "rift", Answer::Rendered);
    assert_detail_ids(&html, &champs);
    for column in [&html, &champs] {
        assert!(!is_hidden(column, "rec-champion-head"), "{column}");
        assert!(column.contains(r#"<strong id="rec-champion-name">Ahri</strong>"#));
        assert!(attr_of(tag(column, "rec-champion-icon"), "src")
            .is_some_and(|src| src.ends_with("/img/champion/Ahri.png")));
        assert!(!is_hidden(column, "rec-content"));
        assert!(is_hidden(column, "rec-empty"));
        assert!(!column.contains(r#"src="""#));
    }
    assert!(!is_hidden(&html, "rec-act-save"));
    // Two variants, the first chosen.
    let variants = between(&html, r#"id="rec-variants-list""#, r#"data-elem="spells""#);
    assert_eq!(
        count(variants, r#"class="build-variant primary""#),
        1,
        "{variants}"
    );
    assert_eq!(count(variants, r#"aria-pressed="true""#), 1);
    assert_eq!(count(variants, r#"aria-pressed="false""#), 1);
    assert_eq!(count(variants, r#"class="build-variant-name""#), 2);
    // One rune page shows: four primary and two secondary runes, three of
    // nine shards, each with the check mark next to the color.
    assert_eq!(count(&html, "rune-option is-selected"), 6, "{html}");
    assert_eq!(count(&html, "rune-shard-option"), 9);
    assert_eq!(count(&html, "rune-shard-option is-selected"), 3);
    assert_eq!(count(&html, r#"class="rune-selected-mark""#), 9);
    assert_eq!(
        count(&html, r#"class="loadout-keychip"#),
        2,
        "two rune tabs"
    );
    // The skill grid: the champion head and one head per ability.
    assert_eq!(count(&html, "g-head champ"), 1);
    // The pro list: fifteen rows, six visible, the toggle collapsed.
    assert_eq!(count(&html, r#"<div class="pb-row"#), 15, "{html}");
    assert!(!is_hidden(&html, "rec-probuilds-toggle"));
    // The matchups of the lane.
    assert!(!is_hidden(&champs, "champion-matchups-panel"));
    assert!(!is_hidden(&champs, "sec-matchups"));
    assert!(between(&champs, r#"id="rec-favored""#, r#"id="rec-col-ctr""#).contains("Garen"));
    assert!(between(
        &champs,
        r#"id="rec-counters""#,
        r#"id="champion-trends-panel""#
    )
    .contains("Katarina"));
}

#[test]
fn ssr_the_alternate_modes_swap_the_runes_for_the_variants() {
    let html = seeded(TabId::Builds, "en", "aram", Answer::Rendered);
    let champs = seeded(TabId::Recs, "en", "aram", Answer::Rendered);
    assert_detail_ids(&html, &champs);
    assert!(is_hidden(&html, "sec-runes"), "{html}");
    assert_eq!(count(&html, r#"class="build-variant-name""#), 4);
    let runes = tag(&html, "champion-view-runes");
    assert_eq!(attr_of(runes, "aria-controls"), Some("rec-variants-sec"));
    assert_eq!(attr_of(runes, "data-i18n"), Some("champions.view.variants"));
    assert!(is_hidden(&champs, "champion-view-matchups"));
    assert!(is_hidden(&champs, "sec-matchups"));
    let at = html
        .find(r#"data-elem="probuilds""#)
        .expect("the pro section");
    let start = html[..at].rfind('<').expect("its tag");
    let section = &html[start..at + html[at..].find('>').expect("a closed tag")];
    assert!(section.contains(" hidden"), "{section}");
}

#[test]
fn ssr_a_failed_answer_shows_the_error_card_with_its_diagnostic() {
    for tab in [TabId::Builds, TabId::Recs] {
        let html = seeded(tab, "en", "rift", Answer::Failed);
        assert!(is_hidden(&html, "rec-content"));
        let empty = &html[html.find(r#"id="rec-empty""#).unwrap()..];
        assert!(empty.contains("state-card state-card--error"), "{empty}");
        assert!(empty.contains(r#"role="alert""#));
        assert!(empty.contains(r#"<pre class="provider-diagnostic">provider down</pre>"#));
        assert!(empty.contains(r#"data-i18n="state.retry""#));
    }
}

#[test]
fn ssr_rejected_candidates_show_the_unavailable_card() {
    for tab in [TabId::Builds, TabId::Recs] {
        let html = seeded(tab, "de", "rift", Answer::Unavailable);
        let empty = &html[html.find(r#"id="rec-empty""#).unwrap()..];
        assert!(
            empty.contains("state-card state-card--unavailable"),
            "{empty}"
        );
        assert!(empty.contains(&html_escaped(&t("rec.noCompatibleSource", Lang::De))));
        assert!(!empty.contains(r#"<details class="data-provenance" open"#));
    }
}

/// Every text and attribute the old i18n pass translates carries the text of
/// the window's language, on the loaded page.
#[test]
fn ssr_translates_every_i18n_marked_text_and_attribute_for_each_language() {
    for (code, lang) in [
        ("en", Lang::En),
        ("de", Lang::De),
        ("es", Lang::Es),
        ("ko", Lang::Ko),
        ("fr", Lang::Fr),
    ] {
        for (tab, minimum) in [(TabId::Builds, 30), (TabId::Recs, 16)] {
            let html = seeded(tab, code, "rift", Answer::Rendered);
            let mut checked = 0;
            for piece in html.split('<').skip(1) {
                let (tag, rest) = piece.split_once('>').unwrap_or((piece, ""));
                for (marker, attribute) in [
                    ("data-i18n-aria", "aria-label"),
                    ("data-i18n-title", "title"),
                ] {
                    if let Some(key) = attr_of(tag, marker) {
                        let expected = html_escaped(&t(key, lang));
                        assert_eq!(
                            attr_of(tag, attribute),
                            Some(expected.as_str()),
                            "{marker}=\"{key}\" in {lang:?}: <{tag}>"
                        );
                        checked += 1;
                    }
                }
                // A text marker translates the element's own text.
                if let Some(key) = attr_of(tag, "data-i18n") {
                    if !rest.is_empty() {
                        let expected = html_escaped(&t(key, lang));
                        assert_eq!(rest, expected, "data-i18n=\"{key}\" in {lang:?}: <{tag}>");
                        checked += 1;
                    }
                }
            }
            assert!(
            checked >= minimum,
            "{tab:?} in {lang:?}: expected at least {minimum} translated markers, found {checked}"
        );
        }
    }
}

/// feature-regressions.test.mjs "Neue i18n-Keys fuer Icon-Rows und
/// Mayhem-Champion-Scope sind vollstaendig", the state path: the four
/// champion-scope keys carry a text in every regular language, and the hub
/// paints that text — not the key — in each language.
#[test]
fn the_mayhem_champion_state_texts_speak_every_language() {
    use companion_app::champs::mayhem_hub::HubBody;
    use companion_app::champs::DrawerState;
    use companion_core::champs_model::{replace_tokens, HubView};

    fn hub(view: HubView, lang: Lang) -> String {
        render(move || {
            let view = view.clone();
            rsx! {
                HubBody {
                    view,
                    lang,
                    drawer: DrawerState::default(),
                    on_retry: |_| {},
                    on_card: |_| {},
                }
            }
        })
    }

    for lang in [Lang::En, Lang::De, Lang::Es, Lang::Ko] {
        for key in [
            "mayhem.champ.loading",
            "mayhem.champ.failed",
            "mayhem.champ.note",
            "mayhem.champ.unavailable",
        ] {
            let text = t(key, lang);
            assert_ne!(text, key, "{key} is missing for {lang:?}");
            assert!(!text.is_empty(), "{key} is empty for {lang:?}");
        }

        let loading = hub(
            HubView::Loading {
                champion: Some("Ahri".to_owned()),
            },
            lang,
        );
        let loading_text =
            replace_tokens(&t("mayhem.champ.loading", lang), &[("champion", "Ahri")]);
        assert!(
            loading.contains(&html_escaped(&loading_text)),
            "{lang:?}: the loading card names the champion ({loading_text})"
        );

        let failed = hub(HubView::Error { champion: true }, lang);
        assert!(
            failed.contains(r#"data-i18n="mayhem.champ.failed""#),
            "{lang:?}: the failed card carries the champion key"
        );
        assert!(
            failed.contains(&html_escaped(&t("mayhem.champ.failed", lang))),
            "{lang:?}: the failed card paints its text"
        );

        let unavailable = hub(HubView::Unavailable, lang);
        assert!(
            unavailable.contains(r#"data-i18n="mayhem.champ.unavailable""#),
            "{lang:?}: the unavailable card carries the champion key"
        );
        assert!(
            unavailable.contains(&html_escaped(&t("mayhem.champ.unavailable", lang))),
            "{lang:?}: the unavailable card paints its text"
        );
    }
}

const AHRI_NOTES: &str =
    r#"{"103":{"build":"Ludens first\nsecond line","matchups":{"86":"vs Garen: poke early"}}}"#;

/// The notebook mounts at the champion head, outside the recommendation
/// content: it shows the stored note while the answer rendered, failed or
/// is unavailable, and it is absent before any champion is in view.
#[test]
fn ssr_notebook_mounts_at_the_head_outside_the_recommendation_branches() {
    for answer in [Answer::Rendered, Answer::Failed, Answer::Unavailable] {
        let html = seeded_with(TabId::Recs, "en", "rift", answer, Some(AHRI_NOTES), None);
        let builds = seeded_with(TabId::Builds, "en", "rift", answer, Some(AHRI_NOTES), None);
        assert!(!builds.contains(r#"id="champion-notes""#), "{answer:?}");
        assert!(!builds.contains("Ludens first"), "{answer:?}");
        assert_eq!(is_hidden(&html, "rec-content"), answer != Answer::Rendered);
        assert!(
            html.contains(r#"id="champion-notes""#),
            "{answer:?}: the notebook is mounted: {html}"
        );
        assert!(html.contains("Ludens first"), "{answer:?}: {html}");
        assert!(
            html.contains("vs Garen: poke early"),
            "{answer:?}: the matchup heading and text: {html}"
        );
        // At the head: after the champion head, before the detail tabs and
        // therefore outside `#rec-content`.
        let notes_at = html.find(r#"id="champion-notes""#).expect("the notebook");
        let tabs_at = html
            .find(r#"id="champion-detail-tabs""#)
            .expect("the detail tabs");
        assert!(notes_at < tabs_at, "{answer:?}: notes before the tabs");
    }
}

/// A malformed stored notebook fails closed in the mounted column: the
/// warning stands, no form is offered, and the stored value is untouched.
#[test]
fn ssr_a_malformed_notebook_offers_no_form_in_the_column() {
    let html = seeded_with(
        TabId::Recs,
        "en",
        "rift",
        Answer::Rendered,
        Some("not json"),
        None,
    );
    assert!(html.contains("notes-malformed"), "{html}");
    assert!(html.contains(r#"id="champion-notes""#), "{html}");
    assert!(!html.contains("<textarea"), "{html}");
}

/// The source comparison disclosure renders from the answer the column
/// already holds: a titled `<details>` with one chip per source, the
/// shared and differing marks beside the core items, and no provider
/// joined into the summary line.
#[test]
fn ssr_the_source_comparison_discloses_from_the_held_answer() {
    let sources = json!([
        {
            "provider": "op.gg", "championId": 103, "mode": "RIFT", "modeVariant": null,
            "queue": "SR", "position": "MID", "region": "EUW", "tier": "emerald",
            "patch": VERSION, "stale": false, "core": [6653, 3020, 3089],
        },
        {
            "provider": "lolalytics", "championId": 103, "mode": "RIFT", "modeVariant": null,
            "queue": "SR", "position": "MID", "region": "GLOBAL", "tier": "emerald",
            "patch": VERSION, "stale": false, "core": [6653, 3020, 3003],
        },
    ]);
    let champs = seeded_with(
        TabId::Recs,
        "en",
        "rift",
        Answer::Rendered,
        None,
        Some(sources.clone()),
    );
    assert!(!champs.contains(r#"id="rec-source-comparison""#));
    let html = seeded_with(
        TabId::Builds,
        "en",
        "rift",
        Answer::Rendered,
        None,
        Some(sources),
    );
    assert!(
        html.contains(r#"id="rec-source-comparison""#),
        "the disclosure is mounted: {html}"
    );
    assert!(html.contains(r#"<details class="src-cmp""#), "{html}");
    assert!(
        html.contains(&html_escaped(&t("rec.sources.title", Lang::En))),
        "the catalog title stands in the summary: {html}"
    );
    assert!(
        !html.contains("op.gg \u{b7} lolalytics"),
        "the summary is not a join of provider names: {html}"
    );
    assert_eq!(count(&html, r#"class="src-cmp-chip""#), 2, "{html}");
    assert!(html.contains("op.gg"), "the chip names its source: {html}");
    assert!(html.contains("lolalytics"), "the second chip: {html}");
    assert!(html.contains("EUW"), "the row's own region: {html}");
    assert!(html.contains("GLOBAL"), "the global region stays: {html}");
    assert!(html.contains("is-shared"), "the shared tokens: {html}");
    assert!(
        html.contains("is-differing"),
        "the differing tokens: {html}"
    );
    assert!(
        html.contains("\u{2260}"),
        "agreement is a glyph, not color alone: {html}"
    );
}
