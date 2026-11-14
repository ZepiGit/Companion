//! The item quick pick of the manager: which popular items to offer next to
//! the build, and the cache that loads the champion's recommendation for it
//! (`popularItemsNotInBuild`, `renderBuildItemQuickPick`, `quickPickRec` and
//! `recommendationMatches` of ui/main.js).

use crate::context::normalize_role;
use crate::items::{ItemContext, ItemDb, Purpose};
use crate::sequence::LoadSequence;
use serde_json::Value;
use std::collections::BTreeSet;

/// How long a recommendation stays fresh, and how long a failure or a missing
/// champion is remembered before the next request retries.
const FRESH_MS: u64 = 300_000;
const RETRY_MS: u64 = 60_000;

/// Tiles the quick pick shows at most.
const TILE_LIMIT: usize = 8;

/// One row of a recommendation's `itemPopularity`.
#[derive(Debug, Clone, PartialEq)]
pub struct PopularityRow {
    pub id: i64,
    /// `NaN` when the provider sent no number; [`popular_items`] drops it.
    pub pick_rate: f64,
    pub metric: String,
}

/// The rows of `rec.itemPopularity`, in provider order. A row whose id is no
/// number can never name an item and is left out.
pub fn popularity_rows(rec: &Value) -> Vec<PopularityRow> {
    rec["itemPopularity"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"]
                .as_i64()
                .or_else(|| row["id"].as_str().and_then(|text| text.trim().parse().ok()))?;
            Some(PopularityRow {
                id,
                pick_rate: row["pickRate"].as_f64().unwrap_or(f64::NAN),
                metric: row["metric"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// One offered item.
#[derive(Debug, Clone, PartialEq)]
pub struct PopularItem {
    pub id: i64,
    pub name: String,
    pub gold: i64,
    pub pick_rate: f64,
    pub metric: String,
}

/// The items to offer: the rows with a sound rate (`buy-rate` is a count and
/// may exceed 1, the pick rates are shares), minus what the build holds,
/// minus what the shop does not offer here, minus consumables. The first row
/// of an item wins; the most popular come first and the best eight stay.
pub fn popular_items(
    db: &ItemDb,
    context: &ItemContext,
    rows: &[PopularityRow],
    build_ids: &[i64],
) -> Vec<PopularItem> {
    let in_build: BTreeSet<i64> = build_ids.iter().copied().collect();
    let mut seen = BTreeSet::new();
    let mut items: Vec<PopularItem> = Vec::new();
    for row in rows {
        let known_metric = matches!(
            row.metric.as_str(),
            "buy-rate" | "last-item-pick-rate" | "item-pick-rate"
        );
        let sound = row.pick_rate.is_finite()
            && row.pick_rate >= 0.0
            && known_metric
            && (row.metric == "buy-rate" || row.pick_rate <= 1.0);
        if !sound || in_build.contains(&row.id) {
            continue;
        }
        let Some(item) = db.item(row.id) else {
            continue;
        };
        if !db.item_allowed(row.id, context, Purpose::Shop) || item.consumable {
            continue;
        }
        if seen.insert(row.id) {
            items.push(PopularItem {
                id: row.id,
                name: item.name.clone(),
                gold: item.gold,
                pick_rate: row.pick_rate,
                metric: row.metric.clone(),
            });
        }
    }
    items.sort_by(|a, b| {
        b.pick_rate
            .partial_cmp(&a.pick_rate)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    items.truncate(TILE_LIMIT);
    items
}

/// The label of the quick pick card, by the metric of the first row.
pub fn quick_pick_label_key(metric: Option<&str>) -> &'static str {
    match metric {
        Some("buy-rate") => "builds.itemQp",
        Some("last-item-pick-rate") => "builds.lastItemPicks",
        Some("item-pick-rate") => "builds.itemPickRate",
        _ => "builds.itemPopularity",
    }
}

/// What the quick pick says when it has no tile.
pub fn quick_pick_empty_key(status: QuickPickStatus, has_rows: bool) -> &'static str {
    match status {
        QuickPickStatus::Loading => "builds.popularityLoading",
        QuickPickStatus::Error => "builds.popularityError",
        _ if has_rows => "builds.popularityIncluded",
        _ => "builds.popularityUnavailable",
    }
}

/// `recommendationMode`: the mode a recommendation answers for. The lane
/// names and `SR` are Summoner's Rift.
pub fn recommendation_mode(rec: &Value) -> String {
    fn pick(value: &Value) -> Option<&str> {
        value.as_str().filter(|text| !text.is_empty())
    }
    let value = pick(&rec["context"]["mode"])
        .or_else(|| pick(&rec["context"]["queue"]))
        .or_else(|| pick(&rec["queue"]))
        .or_else(|| pick(&rec["position"]))
        .unwrap_or_default()
        .to_uppercase();
    match value.as_str() {
        "SR" | "TOP" | "JUNGLE" | "MID" | "ADC" | "SUPPORT" | "AUTO" => "RIFT".to_owned(),
        _ => value,
    }
}

/// The browse context a quick pick request is keyed by
/// (`browseDataContext` of ui/main.js, without the live-match fields).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickPickContext {
    pub champion_id: Option<i64>,
    /// `RIFT`, `ARAM`, `MAYHEM` or `ARENA`.
    pub mode: String,
    pub role: Option<String>,
    pub position: String,
    pub region: String,
    pub tier: String,
    /// The item snapshot version, which pins the table the rows are read in.
    pub asset_version: Option<String>,
}

impl QuickPickContext {
    /// The context of browsing `champion_id` in `mode` (the lower-case mode
    /// of `mode_v1`) with the given lane. Only Summoner's Rift has lanes.
    pub fn browse(
        champion_id: Option<i64>,
        mode: &str,
        lane: &str,
        region: &str,
        tier: &str,
        asset_version: Option<&str>,
    ) -> Self {
        let mode = mode.to_uppercase();
        let rift = mode == "RIFT";
        Self {
            champion_id: champion_id.filter(|id| *id != 0),
            role: (rift && lane != "AUTO").then(|| normalize_role(lane)),
            position: if rift { lane.to_owned() } else { mode.clone() },
            mode,
            region: region.to_owned(),
            tier: tier.to_owned(),
            asset_version: asset_version.map(str::to_owned),
        }
    }

    /// `dataContextKey`: the identity of a request. Without the assets the
    /// key ignores a version change that arrived while the request ran.
    pub fn key(&self, with_assets: bool) -> String {
        serde_json::json!([
            self.champion_id,
            self.mode,
            null,
            self.role,
            self.position,
            self.region,
            self.tier,
            if with_assets {
                self.asset_version.clone()
            } else {
                None
            },
            null,
            null,
            null
        ])
        .to_string()
    }
}

/// `recommendationMatches`: whether a response answers the context it was
/// asked for (champion, mode, variant and, in Rift with a lane, the lane).
pub fn recommendation_matches(rec: &Value, context: &QuickPickContext) -> bool {
    if !rec.is_object() || context.mode == "UNKNOWN" {
        return false;
    }
    let id = rec["championId"]
        .as_i64()
        .or_else(|| rec["context"]["championId"].as_i64());
    let variant_ok = rec["context"]["modeVariant"].is_null();
    let lane_ok = context.mode != "RIFT"
        || context.role.as_ref().is_none_or(|role| {
            normalize_role(rec["position"].as_str().unwrap_or_default()) == *role
        });
    id.is_some()
        && id == context.champion_id
        && recommendation_mode(rec) == context.mode
        && variant_ok
        && lane_ok
}

/// Where the quick pick's recommendation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickPickStatus {
    /// No champion, so nothing to offer.
    #[default]
    Unavailable,
    Loading,
    Error,
    Loaded,
}

/// The quick pick's recommendation cache with its sequence guard. One
/// request per context key; a response is applied only while it is the
/// newest one and its context is still the current one.
#[derive(Debug, Clone, Default)]
pub struct QuickPick {
    seq: LoadSequence,
    key: String,
    status: QuickPickStatus,
    rec: Option<Value>,
    expires_ms: u64,
}

impl QuickPick {
    pub fn status(&self) -> QuickPickStatus {
        self.status
    }

    pub fn rec(&self) -> Option<&Value> {
        self.rec.as_ref()
    }

    /// Asks for the context's recommendation. `Some(seq)` means a fetch has
    /// to start and its answer must carry that number; `None` means the
    /// cached or running request still serves the context.
    pub fn request(&mut self, context: &QuickPickContext, now_ms: u64) -> Option<u64> {
        let key = context.key(true);
        if key == self.key && (self.status == QuickPickStatus::Loading || now_ms < self.expires_ms)
        {
            return None;
        }
        self.key = key;
        self.rec = None;
        let seq = self.seq.begin();
        self.status = if context.champion_id.is_some() {
            QuickPickStatus::Loading
        } else {
            QuickPickStatus::Unavailable
        };
        self.expires_ms = now_ms + RETRY_MS;
        context.champion_id.map(|_| seq)
    }

    /// Takes the answer of request `seq`, asked for `requested`, while the
    /// page now shows `current`. `false` means the answer was dropped: a
    /// newer request exists, or the page moved on to another context. An
    /// answer for the wrong champion or mode counts as a failure.
    pub fn arrive(
        &mut self,
        seq: u64,
        requested: &QuickPickContext,
        current: &QuickPickContext,
        result: Result<Value, String>,
        now_ms: u64,
    ) -> bool {
        if !self.seq.is_current(seq) {
            return false;
        }
        // A page that moved on asks for its own context next; this answer
        // changes nothing. A failure is judged without the asset version, so
        // an item table that finished loading meanwhile does not hide it.
        let moved_on = match &result {
            Ok(_) => requested.key(true) != current.key(true),
            Err(_) => requested.key(false) != current.key(false),
        };
        if moved_on {
            return false;
        }
        match result {
            Ok(rec) if recommendation_matches(&rec, requested) => {
                self.rec = Some(rec);
                self.status = QuickPickStatus::Loaded;
                self.expires_ms = now_ms + FRESH_MS;
            }
            // An answer for the wrong champion or mode is a failure too.
            Ok(_) | Err(_) => {
                self.key = current.key(true);
                self.rec = None;
                self.status = QuickPickStatus::Error;
                self.expires_ms = now_ms + RETRY_MS;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context(champion: Option<i64>) -> QuickPickContext {
        QuickPickContext::browse(
            champion,
            "rift",
            "AUTO",
            "GLOBAL",
            "emerald",
            Some("16.18.1"),
        )
    }

    fn rec_for(champion: i64) -> Value {
        json!({
            "championId": champion,
            "position": "MID",
            "context": { "championId": champion, "queue": "SR", "modeVariant": null },
            "itemPopularity": [{ "id": 3003, "pickRate": 0.5, "metric": "item-pick-rate" }],
        })
    }

    #[test]
    fn the_key_lists_every_context_field() {
        assert_eq!(
            context(Some(131)).key(true),
            r#"[131,"RIFT",null,null,"AUTO","GLOBAL","emerald","16.18.1",null,null,null]"#
        );
        assert!(context(Some(131))
            .key(false)
            .contains(r#""emerald",null,null"#));
        assert!(context(None).key(true).starts_with("[null,"));
    }

    #[test]
    fn only_rift_has_a_lane() {
        let aram = QuickPickContext::browse(Some(1), "aram", "MID", "GLOBAL", "emerald", None);
        assert_eq!((aram.role, aram.position.as_str()), (None, "ARAM"));
        let rift = QuickPickContext::browse(Some(1), "rift", "bot", "GLOBAL", "emerald", None);
        assert_eq!(rift.role.as_deref(), Some("ADC"));
        assert_eq!(rift.position, "bot");
    }

    #[test]
    fn the_mode_of_a_recommendation_follows_the_fallback_chain() {
        assert_eq!(
            recommendation_mode(&json!({ "context": { "mode": "aram" } })),
            "ARAM"
        );
        assert_eq!(
            recommendation_mode(&json!({ "context": { "queue": "SR" } })),
            "RIFT"
        );
        assert_eq!(recommendation_mode(&json!({ "queue": "MAYHEM" })), "MAYHEM");
        assert_eq!(
            recommendation_mode(&json!({ "position": "SUPPORT" })),
            "RIFT"
        );
        assert_eq!(recommendation_mode(&json!({})), "");
    }

    #[test]
    fn a_recommendation_must_answer_the_asked_champion_mode_and_lane() {
        let rec = rec_for(131);
        assert!(recommendation_matches(&rec, &context(Some(131))));
        assert!(!recommendation_matches(&rec, &context(Some(222))));
        assert!(!recommendation_matches(&rec, &context(None)));
        let aram = QuickPickContext::browse(Some(131), "aram", "AUTO", "GLOBAL", "emerald", None);
        assert!(!recommendation_matches(&rec, &aram));
        let top = QuickPickContext::browse(Some(131), "rift", "TOP", "GLOBAL", "emerald", None);
        assert!(
            !recommendation_matches(&rec, &top),
            "lane MID answers no TOP request"
        );
        let mid = QuickPickContext::browse(Some(131), "rift", "mid", "GLOBAL", "emerald", None);
        assert!(recommendation_matches(&rec, &mid));
        let mut with_variant = rec;
        with_variant["context"]["modeVariant"] = json!("jade");
        assert!(!recommendation_matches(&with_variant, &context(Some(131))));
    }

    #[test]
    fn a_context_without_a_champion_asks_for_nothing() {
        let mut quick = QuickPick::default();
        assert_eq!(quick.request(&context(None), 0), None);
        assert_eq!(quick.status(), QuickPickStatus::Unavailable);
    }

    #[test]
    fn one_request_serves_the_context_until_it_expires() {
        let mut quick = QuickPick::default();
        let ctx = context(Some(131));
        let seq = quick
            .request(&ctx, 1_000)
            .expect("the first request fetches");
        assert_eq!(quick.status(), QuickPickStatus::Loading);
        // A running request is never repeated, however late.
        assert_eq!(quick.request(&ctx, 9_999_999), None);
        assert!(quick.arrive(seq, &ctx, &ctx, Ok(rec_for(131)), 2_000));
        assert_eq!(quick.status(), QuickPickStatus::Loaded);
        assert_eq!(quick.request(&ctx, 2_000 + FRESH_MS - 1), None);
        assert!(quick.request(&ctx, 2_000 + FRESH_MS).is_some());
    }

    #[test]
    fn a_newer_request_drops_the_older_answer() {
        let mut quick = QuickPick::default();
        let first = context(Some(131));
        let second = context(Some(222));
        let old = quick.request(&first, 0).expect("fetch");
        let new = quick.request(&second, 1).expect("fetch");
        assert!(!quick.arrive(old, &first, &second, Ok(rec_for(131)), 2));
        assert_eq!(quick.status(), QuickPickStatus::Loading);
        assert!(!quick.arrive(old, &first, &second, Err("late".to_owned()), 2));
        assert!(quick.arrive(new, &second, &second, Ok(rec_for(222)), 3));
        assert_eq!(quick.rec(), Some(&rec_for(222)));
    }

    #[test]
    fn an_answer_for_a_page_that_moved_on_is_dropped() {
        let mut quick = QuickPick::default();
        let asked = context(Some(131));
        let seq = quick.request(&asked, 0).expect("fetch");
        let now_shown =
            QuickPickContext::browse(Some(131), "aram", "AUTO", "GLOBAL", "emerald", None);
        assert!(!quick.arrive(seq, &asked, &now_shown, Ok(rec_for(131)), 1));
        assert_eq!(quick.rec(), None);
    }

    #[test]
    fn a_failure_is_remembered_for_a_minute() {
        let mut quick = QuickPick::default();
        let ctx = context(Some(131));
        let seq = quick.request(&ctx, 0).expect("fetch");
        assert!(quick.arrive(seq, &ctx, &ctx, Err("down".to_owned()), 10));
        assert_eq!(quick.status(), QuickPickStatus::Error);
        assert_eq!(quick.request(&ctx, 10 + RETRY_MS - 1), None);
        assert!(quick.request(&ctx, 10 + RETRY_MS).is_some());
    }

    #[test]
    fn an_answer_for_another_champion_counts_as_a_failure() {
        let mut quick = QuickPick::default();
        let ctx = context(Some(131));
        let seq = quick.request(&ctx, 0).expect("fetch");
        assert!(quick.arrive(seq, &ctx, &ctx, Ok(rec_for(222)), 1));
        assert_eq!(quick.status(), QuickPickStatus::Error);
        assert_eq!(quick.rec(), None);
    }

    #[test]
    fn the_empty_hint_follows_the_status() {
        assert_eq!(
            quick_pick_empty_key(QuickPickStatus::Loading, true),
            "builds.popularityLoading"
        );
        assert_eq!(
            quick_pick_empty_key(QuickPickStatus::Error, true),
            "builds.popularityError"
        );
        assert_eq!(
            quick_pick_empty_key(QuickPickStatus::Loaded, true),
            "builds.popularityIncluded"
        );
        assert_eq!(
            quick_pick_empty_key(QuickPickStatus::Loaded, false),
            "builds.popularityUnavailable"
        );
        assert_eq!(
            quick_pick_empty_key(QuickPickStatus::Unavailable, false),
            "builds.popularityUnavailable"
        );
    }

    #[test]
    fn the_label_follows_the_metric_of_the_first_row() {
        assert_eq!(quick_pick_label_key(Some("buy-rate")), "builds.itemQp");
        assert_eq!(
            quick_pick_label_key(Some("last-item-pick-rate")),
            "builds.lastItemPicks"
        );
        assert_eq!(
            quick_pick_label_key(Some("item-pick-rate")),
            "builds.itemPickRate"
        );
        assert_eq!(quick_pick_label_key(None), "builds.itemPopularity");
        assert_eq!(quick_pick_label_key(Some("other")), "builds.itemPopularity");
    }

    #[test]
    fn rows_with_a_string_id_parse_and_unreadable_ones_drop() {
        let rows = popularity_rows(&json!({ "itemPopularity": [
            { "id": "3003", "pickRate": 0.5, "metric": "item-pick-rate" },
            { "id": null, "pickRate": 0.5, "metric": "item-pick-rate" },
            { "id": 3040, "pickRate": "x", "metric": "item-pick-rate" },
        ] }));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, 3003);
        assert!(rows[1].pick_rate.is_nan());
        assert!(popularity_rows(&json!({})).is_empty());
    }
}
