//! The pure side of the dashboard customize (`ui/main.js`, the
//! `liveLayout_v1`/`liveHidden_v1` block): one persisted, column-wise order
//! plus a hidden-widget set. The DOM wiring (drag, drawer, toasts) stays with
//! the render tickets; this port carries the storage contract: sanitize a
//! saved order, apply it on the flat fallback board, and compose the card
//! visibility from the user's choice and runtime availability.

/// The reference layout: the first three ids form the left column, the rest
/// the right one. Build progress owns the former power content.
pub const LAYOUT_DEFAULT: [&str; 5] = [
    "live-runes-card",
    "live-skills-card",
    "live-matchups",
    "live-card",
    "live-spells-card",
];

/// Cards of the left column.
pub const LIVE_LEFT_COUNT: usize = 3;

/// ui/main.js `sanitizeLiveOrder`: the persisted order wins for the known
/// cards it contains (duplicates drop), unknown ids drop, and the remaining
/// default cards append in reference order. `cards` is the set of cards the
/// DOM actually has; a candidate that is not an array degrades to empty.
pub fn sanitize_live_order(candidate: Option<&[String]>, cards: &[String]) -> Vec<String> {
    let ids: Vec<&str> = cards
        .iter()
        .map(String::as_str)
        .filter(|id| LAYOUT_DEFAULT.contains(id))
        .collect();
    let requested: &[String] = candidate.unwrap_or(&[]);
    let mut out: Vec<String> = Vec::new();
    for id in requested {
        if ids.contains(&id.as_str()) && !out.contains(id) {
            out.push(id.clone());
        }
    }
    for id in LAYOUT_DEFAULT {
        if ids.contains(&id) && !out.iter().any(|seen| seen == id) {
            out.push(id.to_string());
        }
    }
    out
}

/// The result of the flat fallback apply (the harness board without columns).
#[derive(Clone, Debug, PartialEq, Eq)]
// Replay/test support kept out of the shipped build.
#[cfg(any(test, feature = "test-support"))]
pub struct FlatLayout {
    /// The DOM order after the apply.
    pub order: Vec<String>,
    /// The ids the user hid (the drawer widgets), present in the DOM.
    pub user_hidden: Vec<String>,
}

/// ui/main.js `applyLayoutOrder` fallback branch: the saved order first (only
/// cards the DOM has), then the remaining visible default cards, while hidden
/// cards are marked. The JS re-appends only the final cards, so a hidden card
/// never moves — it keeps its old DOM slot ahead of the re-appended ones.
#[cfg(any(test, feature = "test-support"))]
pub fn flat_apply(saved: &[String], hidden: &[String], dom_ids: &[String]) -> FlatLayout {
    let mut final_order: Vec<String> = saved
        .iter()
        .filter(|id| dom_ids.contains(id))
        .cloned()
        .collect();
    for id in dom_ids {
        if !saved.contains(id) && !hidden.contains(id) && !final_order.contains(id) {
            final_order.push(id.clone());
        }
    }
    let final_set: std::collections::BTreeSet<&String> = final_order.iter().collect();
    let mut order: Vec<String> = dom_ids
        .iter()
        .filter(|id| !final_set.contains(*id))
        .cloned()
        .collect();
    order.extend(final_order);
    let user_hidden = hidden
        .iter()
        .filter(|id| dom_ids.contains(*id))
        .cloned()
        .collect();
    FlatLayout { order, user_hidden }
}

/// ui/main.js `applyDashboardCardVisibility`: the hidden attribute carries two
/// independent meanings — the user's choice wins, and outside edit mode a card
/// without runtime data is hidden too. A live tick must never overwrite the
/// user's choice.
pub fn card_hidden(user_hidden: bool, editing: bool, runtime_visible: bool) -> bool {
    user_hidden || (!editing && !runtime_visible)
}
