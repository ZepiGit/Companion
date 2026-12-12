//! The build source comparison (`07`): compatible rows compare their core
//! items, region/tier/patch stay labels, stale rows stay visible without
//! counting as counter-evidence, and incompatible rows (champion,
//! mode/variant, queue, resolved lane) are refused.

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::items::ItemDb;
use companion_core::rec_model::{source_comparison, ComparisonHint, ComparisonStatus, RenderCtx};
use companion_core::shell::Mode;
use serde_json::{json, Value};

fn run(rec: &Value) -> companion_core::rec_model::ComparisonView {
    let assets = Assets::default();
    let db = ItemDb::default();
    source_comparison(
        &RenderCtx {
            assets: &assets,
            db: &db,
            lang: Lang::En,
            mode: Mode::Rift,
            rec_pos: "MID",
        },
        rec,
    )
}

/// One wire row the way the backend snapshot writes it.
fn source(provider: &str, region: &str, tier: &str, patch: &str, core: &[i64]) -> Value {
    json!({
        "provider": provider, "championId": 131, "mode": "RIFT", "modeVariant": null,
        "queue": "SR", "position": "MID", "region": region, "tier": tier, "patch": patch,
        "stale": false, "core": core,
    })
}

fn rift_rec(sources: Value) -> Value {
    json!({
        "championId": 131, "position": "MID",
        "context": {"championId":131,"mode":"RIFT","queue":"SR","position":"MID","region":"EUW","tier":"emerald","patch":"16.19"},
        "requestedContext": {"championId":131,"mode":"RIFT","queue":"SR","position":"MID","region":"EUW","tier":"emerald"},
        "sources": sources
    })
}

#[test]
fn shared_core_ids_agree_and_differing_ids_are_marked() {
    // OP.GG EUW against Lolalytics GLOBAL: different region, tier and
    // patch labels, one shared core id and one differing.
    let rec = rift_rec(json!([
        source("op.gg", "EUW", "emerald", "16.19", &[3071, 3156]),
        source("lolalytics", "GLOBAL", "diamond", "16.18", &[3071, 3031]),
    ]));
    let view = run(&rec);
    assert_eq!(view.status, ComparisonStatus::Compared);
    assert_eq!(view.rows.len(), 2);
    assert_eq!(view.rows[0].context, "EUW \u{b7} emerald \u{b7} 16.19");
    assert_eq!(view.rows[1].context, "GLOBAL \u{b7} diamond \u{b7} 16.18");
    assert!(!view.agree && !view.order_only);
    assert_eq!(view.core.len(), 2);

    let first = view.core[0].as_ref().expect("op.gg core cell");
    assert_eq!(
        first.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
        ["Item 3071", "Item 3156"]
    );
    assert!(first[0].shared, "3071 is in every compared row");
    assert!(!first[1].shared, "3156 is op.gg only");
    let second = view.core[1].as_ref().expect("lolalytics core cell");
    assert!(second[0].shared && !second[1].shared);

    assert_eq!(view.hints, [ComparisonHint::CoreDiffers]);
}

#[test]
fn the_same_ids_in_another_order_differ_only_in_order() {
    let rec = rift_rec(json!([
        source("op.gg", "EUW", "emerald", "16.19", &[3071, 3156]),
        source("lolalytics", "GLOBAL", "emerald", "16.19", &[3156, 3071]),
    ]));
    let view = run(&rec);
    assert!(!view.agree, "the buy order is part of the recommendation");
    assert!(view.order_only, "but the set is the same");
    assert!(
        view.core[0]
            .as_ref()
            .expect("cell")
            .iter()
            .all(|t| t.shared),
        "every token is shared; only the sequence differs"
    );
    assert_eq!(view.hints, [ComparisonHint::CoreOrderOnly]);
}

#[test]
fn a_single_source_is_a_status_without_comparison_claims() {
    let rec = rift_rec(json!([source(
        "op.gg",
        "EUW",
        "emerald",
        "16.19",
        &[3071, 3156]
    )]));
    let view = run(&rec);
    assert_eq!(view.status, ComparisonStatus::Single);
    assert_eq!(view.rows.len(), 1);
    assert!(view.rows[0].compared, "fresh, just alone");
    assert!(view.core.is_empty() && view.hints.is_empty());
}

#[test]
fn stale_rows_stay_visible_but_prove_nothing() {
    let mut stale = source("deeplol", "KR", "emerald", "16.19", &[9999, 8888]);
    stale["stale"] = json!(true);
    let rec = rift_rec(json!([
        source("op.gg", "EUW", "emerald", "16.19", &[3071, 3156]),
        source("lolalytics", "GLOBAL", "emerald", "16.19", &[3071, 3156]),
        stale,
    ]));
    let view = run(&rec);
    assert_eq!(view.status, ComparisonStatus::Compared);
    assert_eq!(view.rows.len(), 3, "every compatible source stays visible");
    assert!(!view.rows[2].compared && view.rows[2].stale);
    assert!(view.agree, "the stale core is no counter-evidence");
    assert!(view.core[2].is_none());
    assert!(view.hints.is_empty());
}

#[test]
fn incompatible_rows_are_refused_without_touching_the_rest() {
    let mut other_champ = source("mobalytics", "GLOBAL", "emerald", "16.19", &[1, 2]);
    other_champ["championId"] = json!(53);
    let mut other_lane = source("deeplol", "KR", "emerald", "16.19", &[1, 2]);
    other_lane["position"] = json!("TOP");
    let mut other_variant = source("blitz.gg", "GLOBAL", "all", "16.19", &[1, 2]);
    other_variant["modeVariant"] = json!("aram-mayhem");
    let mut other_queue = source("pubg", "GLOBAL", "emerald", "16.19", &[1, 2]);
    other_queue["queue"] = json!("ARAM");
    other_queue["mode"] = json!("ARAM");
    let rec = rift_rec(json!([
        source("op.gg", "EUW", "emerald", "16.19", &[3071, 3156]),
        source("lolalytics", "GLOBAL", "emerald", "16.19", &[3071, 3031]),
        other_champ,
        other_lane,
        other_variant,
        other_queue,
    ]));
    let view = run(&rec);
    assert_eq!(view.status, ComparisonStatus::Compared);
    assert_eq!(
        view.rows.len(),
        2,
        "champion, lane, variant and queue refuse"
    );
    assert_eq!(view.rows[0].provider, "op.gg");
    assert_eq!(view.rows[1].provider, "lolalytics");
}

#[test]
fn under_auto_only_the_resolved_lane_is_compared() {
    let mut rec = rift_rec(json!([
        source("op.gg", "EUW", "emerald", "16.19", &[3071, 3156]),
        source("lolalytics", "GLOBAL", "emerald", "16.19", &[3071, 3031]),
    ]));
    // The request was AUTO; the answer's context resolved it to MID.
    rec["requestedContext"]["position"] = json!("AUTO");
    let mut top = source("mobalytics", "GLOBAL", "emerald", "16.19", &[3071, 3156]);
    top["position"] = json!("TOP");
    rec["sources"].as_array_mut().expect("sources").push(top);
    let view = run(&rec);
    assert_eq!(
        view.rows
            .iter()
            .map(|r| r.provider.as_str())
            .collect::<Vec<_>>(),
        ["op.gg", "lolalytics"]
    );
}

#[test]
fn a_missing_patch_or_tier_is_a_missing_label_not_a_refusal() {
    let mut no_patch = source("lolalytics", "GLOBAL", "emerald", "16.19", &[3071, 3156]);
    no_patch["patch"] = Value::Null;
    no_patch["tier"] = Value::Null;
    let rec = rift_rec(json!([
        source("op.gg", "EUW", "emerald", "16.19", &[3071, 3156]),
        no_patch,
    ]));
    let view = run(&rec);
    assert_eq!(view.status, ComparisonStatus::Compared);
    assert_eq!(view.rows[1].context, "GLOBAL", "unknown labels stay absent");
    assert!(view.agree);
}

#[test]
fn mayhem_rows_compare_without_a_lane() {
    let mayhem = |provider: &str, core: &[i64]| {
        let mut row = source(provider, "GLOBAL", "all", "16.19", core);
        row["mode"] = json!("MAYHEM");
        row["queue"] = json!("MAYHEM");
        row["position"] = Value::Null;
        row
    };
    let rec = json!({
        "championId": 131, "position": "MAYHEM",
        "context": {"championId":131,"mode":"MAYHEM","queue":"MAYHEM","position":null,"region":"GLOBAL","tier":"all","patch":"16.19","modeVariant":null},
        "requestedContext": {"championId":131,"mode":"MAYHEM","queue":"MAYHEM","position":"MAYHEM","region":"GLOBAL","tier":"all","modeVariant":null},
        "sources": [mayhem("op.gg", &[3071, 3156]), mayhem("blitz.gg", &[3071, 3089])]
    });
    let view = run(&rec);
    assert_eq!(
        view.status,
        ComparisonStatus::Compared,
        "Mayhem Blitz fallback compares: {view:?}"
    );
    assert_eq!(view.rows.len(), 2);
    assert!(view.core[0].as_ref().expect("cell")[0].shared);
    assert!(!view.core[0].as_ref().expect("cell")[1].shared);
}

#[test]
fn rows_without_a_valid_core_and_old_section_rows_leave_no_row() {
    // An older cache entry carries no `sources` at all.
    let mut rec = rift_rec(json!([]));
    rec.as_object_mut().expect("rec").remove("sources");
    assert_eq!(run(&rec).status, ComparisonStatus::Empty);

    // The pre-shrink shape nested the core under `sections`; it is not
    // read any more, so such a row contributes nothing.
    let old_shape = json!({
        "provider": "op.gg", "championId": 131, "mode": "RIFT", "modeVariant": null,
        "queue": "SR", "position": "MID", "region": "EUW", "tier": "emerald",
        "patch": "16.19", "stale": false, "partial": false,
        "sections": {"core": [3071, 3156], "runePages": [8112]}
    });
    assert_eq!(
        run(&rift_rec(json!([old_shape]))).status,
        ComparisonStatus::Empty
    );

    // A row past the core bound loses its row.
    let unbounded = source("op.gg", "EUW", "emerald", "16.19", &[1, 2, 3, 4, 5]);
    let view = run(&rift_rec(json!([unbounded])));
    assert_eq!(view.status, ComparisonStatus::Empty);

    // A row with a non-positive core id is incomplete, not counter-evidence.
    let invalid = source("op.gg", "EUW", "emerald", "16.19", &[3071, 0]);
    let view = run(&rift_rec(json!([
        invalid,
        source("lolalytics", "GLOBAL", "emerald", "16.19", &[3071, 3156]),
        source("mobalytics", "GLOBAL", "emerald", "16.19", &[3071, 3156]),
    ])));
    assert_eq!(view.rows.len(), 2, "the invalid row leaves no trace");
    assert!(view.agree);
}

#[test]
fn duplicate_providers_keep_the_first_row_and_rows_cap_at_five() {
    let mut rows: Vec<Value> = (0..7)
        .map(|index| {
            source(
                &format!("p{index}"),
                "GLOBAL",
                "all",
                "16.19",
                &[3071, 3156],
            )
        })
        .collect();
    rows.push(source("p0", "GLOBAL", "all", "16.19", &[9999, 8888]));
    let view = run(&rift_rec(json!(rows)));
    assert_eq!(view.rows.len(), 5);
    assert!(view.agree, "the duplicate p0 row is ignored");
}
