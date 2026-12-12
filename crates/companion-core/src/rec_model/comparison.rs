//! The build source comparison (`07-build-source-comparison`): the bounded
//! per-provider core rows the backend resolver snapshots into the
//! `fetch_recommendations` answer (`sources`) become a small typed view —
//! one row per compatible source, at most three core items beside each
//! other, shared items marked as shared and differing ones as differing.
//!
//! Compatibility is re-checked here from the typed rows with the same
//! refusal set the resolver uses: champion, mode (including the variant),
//! queue and the actual resolved lane must match. Region, tier and patch
//! are labels of the row, never a barrier — op.gg EUW and Lolalytics GLOBAL
//! are populations a reader may legitimately want side by side. Stale rows
//! stay visible with their status, but they never count as counter-evidence:
//! only fresh rows decide agreement. Rows without a valid core never parse,
//! so an incomplete row is absence, not a differing recommendation. No rates
//! are averaged and no ranking is built.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{json, Value};

use super::js::truthy;
use super::render::{icon_row, Img, RenderCtx};

/// Hard bounds, mirrored from the backend snapshot: at most five provider
/// rows and at most three core ids per row. A row beyond the core bound
/// loses its row, not the whole comparison.
const MAX_ROWS: usize = 5;
const MAX_CORE_IDS: usize = 3;
const LANES: [&str; 5] = ["TOP", "JUNGLE", "MID", "ADC", "SUPPORT"];
const QUEUES: [&str; 4] = ["SR", "ARAM", "ARENA", "MAYHEM"];

/// Whether the comparison compares at least two fresh rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ComparisonStatus {
    /// No compatible source row (old cache without `sources`, or every row
    /// refused): the page shows nothing.
    Empty,
    /// One compatible row at most is comparable: a status line, no claims.
    Single,
    /// Two or more fresh rows are compared core item by core item.
    Compared,
}

/// One compatible source of the comparison, in the order the resolver
/// fetched its candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceRowView {
    pub provider: String,
    /// The row's own population labels "region · tier · patch", each part
    /// only when the candidate reported it. Missing stays missing.
    pub context: String,
    pub stale: bool,
    /// Fresh enough to decide agreement.
    pub compared: bool,
}

/// One core item of a row with its agreement mark: the shared icon (`img`)
/// and the item name as `text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComparedToken {
    pub img: Option<Img>,
    pub text: String,
    /// The item is part of every compared row's core.
    pub shared: bool,
}

/// The single difference the core comparison can make: the compared cores
/// differ, or they hold the same items in another order. At most one hint
/// is ever produced — inside the spec's budget of two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ComparisonHint {
    CoreDiffers,
    CoreOrderOnly,
}

impl ComparisonHint {
    /// The existing i18n key of the hint text.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::CoreDiffers => "rec.sources.coreDiffers",
            Self::CoreOrderOnly => "rec.sources.coreOrderOnly",
        }
    }
}

/// The whole comparison under the recommendation header.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComparisonView {
    pub status: ComparisonStatus,
    pub rows: Vec<SourceRowView>,
    /// The compared core cells, aligned with `rows` (`None` for a row that
    /// is not compared). Empty while fewer than two rows are comparable.
    pub core: Vec<Option<Vec<ComparedToken>>>,
    /// Every compared row shows the same core in the same order.
    pub agree: bool,
    /// The same core items in a different order: only the order differs.
    pub order_only: bool,
    pub hints: Vec<ComparisonHint>,
}

impl Default for ComparisonView {
    fn default() -> Self {
        Self {
            status: ComparisonStatus::Empty,
            rows: Vec::new(),
            core: Vec::new(),
            agree: false,
            order_only: false,
            hints: Vec::new(),
        }
    }
}

/// One validated `sources` row before the refusal check.
#[derive(Debug, Clone, PartialEq)]
struct SourceEvidence {
    provider: String,
    champion_id: Option<i64>,
    mode: Option<String>,
    mode_variant: Option<String>,
    queue: Option<String>,
    position: Option<String>,
    region: Option<String>,
    tier: Option<String>,
    patch: Option<String>,
    stale: bool,
    core: Vec<i64>,
}

/// The request a comparison is refused against, read from the answer's
/// own context (`context` first, then `requestedContext`).
#[derive(Debug, Clone, PartialEq)]
struct RefusalContext {
    champion_id: Option<i64>,
    queue: String,
    mode: String,
    mode_variant: Option<String>,
    /// The resolved lane for SR (`context.position`); `None` when the
    /// answer names a lane only as AUTO, which refuses every SR row that
    /// cannot prove it serves the same lane.
    position: Option<String>,
}

fn text_of(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn field_of<'a>(values: &[&'a Value], key: &str) -> Option<&'a Value> {
    values
        .iter()
        .find_map(|value| value.get(key))
        .filter(|value| truthy(value))
}

fn refusal_context(rec: &Value) -> Option<RefusalContext> {
    let mut both: Vec<&Value> = Vec::new();
    for key in ["context", "requestedContext"] {
        if let Some(value) = rec.get(key).filter(|value| value.is_object()) {
            both.push(value);
        }
    }
    both.push(rec);
    let queue = field_of(&both, "queue")?.as_str()?.to_owned();
    if !QUEUES.contains(&queue.as_str()) {
        return None;
    }
    let position = field_of(&both, "position").and_then(text_of);
    let position = if queue == "SR" {
        // Under an AUTO request the answer's context names the resolved
        // lane the primary build serves; only that lane is comparable.
        position.filter(|lane| LANES.contains(&lane.as_str()))
    } else {
        position
    };
    Some(RefusalContext {
        champion_id: field_of(&both, "championId").and_then(Value::as_i64),
        mode: if queue == "SR" {
            "RIFT".to_owned()
        } else {
            queue.clone()
        },
        queue,
        mode_variant: field_of(&both, "modeVariant").and_then(text_of),
        position,
    })
}

/// The core ids of a wire row: one to `MAX_CORE_IDS` positive ids. A row
/// without a valid core is incomplete and contributes nothing.
fn core_ids(row: &Value) -> Option<Vec<i64>> {
    let ids = row.get("core")?.as_array()?;
    if ids.is_empty() || ids.len() > MAX_CORE_IDS {
        return None;
    }
    let mut parsed = Vec::with_capacity(ids.len());
    for id in ids {
        match id.as_i64() {
            Some(id) if id > 0 => parsed.push(id),
            _ => return None,
        }
    }
    Some(parsed)
}

/// The validated `sources` rows of an answer: at most `MAX_ROWS` unique
/// providers (first row wins), each with a valid core.
fn parse_rows(rec: &Value) -> Vec<SourceEvidence> {
    let Some(rows) = rec.get("sources").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut parsed = Vec::new();
    for row in rows {
        if parsed.len() >= MAX_ROWS {
            break;
        }
        let Some(provider) = row.get("provider").and_then(text_of) else {
            continue;
        };
        if seen.contains(&provider) {
            continue;
        }
        let Some(core) = core_ids(row) else {
            continue;
        };
        seen.insert(provider.clone());
        let opt = |key: &str| row.get(key).and_then(text_of);
        parsed.push(SourceEvidence {
            provider,
            champion_id: row.get("championId").and_then(Value::as_i64),
            mode: opt("mode"),
            mode_variant: opt("modeVariant"),
            queue: opt("queue"),
            position: opt("position"),
            region: opt("region"),
            tier: opt("tier"),
            patch: opt("patch"),
            stale: row.get("stale").and_then(Value::as_bool).unwrap_or(false),
            core,
        });
    }
    parsed
}

impl SourceEvidence {
    /// The trial the resolver already refuses by: champion, mode and
    /// variant, queue and the resolved lane must match. Region, tier and
    /// patch never refuse.
    fn compatible(&self, context: &RefusalContext) -> bool {
        if self.champion_id != context.champion_id || context.champion_id.is_none() {
            return false;
        }
        if self.queue.as_deref() != Some(context.queue.as_str())
            || self.mode.as_deref() != Some(context.mode.as_str())
            || self.mode_variant != context.mode_variant
        {
            return false;
        }
        if context.queue == "SR" {
            let lane = self.position.as_deref();
            return lane.is_some_and(|lane| LANES.contains(&lane))
                && context.position.as_deref() == lane;
        }
        // Outside SR the row either names no lane or the queue itself.
        self.position.is_none() || self.position == context.position
    }

    /// Fresh rows decide agreement; stale rows are shown with their status
    /// but prove nothing.
    fn comparable(&self) -> bool {
        !self.stale
    }

    /// The row's own labels: region, tier and patch as reported, each part
    /// only when present.
    fn context_label(&self) -> String {
        [
            self.region.as_deref(),
            self.tier.as_deref(),
            self.patch.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
    }
}

fn row_views(rows: &[SourceEvidence], compared: &[bool]) -> Vec<SourceRowView> {
    rows.iter()
        .zip(compared)
        .map(|(row, compared)| SourceRowView {
            provider: row.provider.clone(),
            context: row.context_label(),
            stale: row.stale,
            compared: *compared,
        })
        .collect()
}

/// The icon and text alternative of one core id, from the shared item
/// icon row.
fn id_token_view(ctx: &RenderCtx<'_>, id: i64) -> ComparedToken {
    let parts = icon_row(ctx, &[json!(id)], false);
    let img = parts.iter().find_map(|part| match part {
        super::render::IconPart::Img(img) => Some(img.clone()),
        _ => None,
    });
    let text = img
        .as_ref()
        .and_then(|img| img.title.clone())
        .unwrap_or_else(|| id.to_string());
    ComparedToken {
        img: Some(img.unwrap_or_else(|| Img::new(None, None, Some(&text)))),
        text,
        shared: false,
    }
}

/// `sourceComparison(rec)`: the typed comparison of the answer's
/// `sources` rows under the recommendation header. An answer without
/// `sources` (an older cache entry) and an answer whose rows are all
/// refused compare to nothing.
pub fn source_comparison(ctx: &RenderCtx<'_>, rec: &Value) -> ComparisonView {
    let Some(context) = refusal_context(rec) else {
        return ComparisonView::default();
    };
    let rows: Vec<SourceEvidence> = parse_rows(rec)
        .into_iter()
        .filter(|row| row.compatible(&context))
        .collect();
    if rows.is_empty() {
        return ComparisonView::default();
    }
    let compared: Vec<bool> = rows.iter().map(SourceEvidence::comparable).collect();
    if compared.iter().filter(|compared| **compared).count() < 2 {
        return ComparisonView {
            status: ComparisonStatus::Single,
            rows: row_views(&rows, &compared),
            core: Vec::new(),
            agree: false,
            order_only: false,
            hints: Vec::new(),
        };
    }

    // The cores the compared (fresh) sources offer, in source order.
    let offered: Vec<&Vec<i64>> = rows
        .iter()
        .zip(&compared)
        .filter(|(_, compared)| **compared)
        .map(|(row, _)| &row.core)
        .collect();
    let shared: HashSet<i64> = offered
        .iter()
        .flat_map(|ids| ids.iter().copied())
        .filter(|id| offered.iter().all(|ids| ids.contains(id)))
        .collect();
    let sets_equal = offered
        .iter()
        .all(|ids| ids.iter().collect::<HashSet<_>>() == offered[0].iter().collect::<HashSet<_>>());
    let agree = offered.iter().all(|ids| *ids == offered[0].as_slice());
    let order_only = sets_equal && !agree;
    let hints = if agree {
        Vec::new()
    } else if order_only {
        vec![ComparisonHint::CoreOrderOnly]
    } else {
        vec![ComparisonHint::CoreDiffers]
    };
    let core = rows
        .iter()
        .zip(&compared)
        .map(|(row, compared)| {
            compared.then(|| {
                row.core
                    .iter()
                    .map(|id| {
                        let mut view = id_token_view(ctx, *id);
                        view.shared = shared.contains(id);
                        view
                    })
                    .collect()
            })
        })
        .collect();

    ComparisonView {
        status: ComparisonStatus::Compared,
        rows: row_views(&rows, &compared),
        core,
        agree,
        order_only,
        hints,
    }
}
