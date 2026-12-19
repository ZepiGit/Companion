//! The markup of `div#live-rec`: the hidden compatibility hosts, the two
//! columns with the five reorderable cards and the Mayhem card, the customize
//! controls `setupDashboard` puts on every card, and the no-game hint.

use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::live_board::mayhem::OfferKey;
use companion_core::live_board::{
    Dashboard, Freshness, Hosts, MatchupsCard, MayhemView, NextBuyView, PanelView, SourceMark,
    MAYHEM_CARD,
};
use dioxus::prelude::*;

use super::{matchups, mayhem, next_buy, power, runes, skills, spells};
use crate::champs::detail::items::OptionRows;
use crate::i18n_ctx;
use crate::remount::Remount;

/// What a control of the board asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum CardAction {
    /// The ✕ of a card.
    Hide(&'static str),
    /// ▲ (−1) or ▼ (1).
    Move(&'static str, i64),
    /// The "Add" of a drawer entry.
    Restore(String),
    /// A button of the source switch.
    Source(String),
    /// A tab of the rune pages.
    RunePage(usize),
    /// "Have it".
    Skip,
    /// Open the global live data disclosure.
    ShowStatus,
    /// Mark one slot in the current augment offer.
    MarkPick {
        key: OfferKey,
        slot: u8,
        offer_revision: u64,
    },
    /// Remove a marked augment offer.
    UnmarkPick {
        key: OfferKey,
    },
    /// The hidden "Save as build" of the compatibility host.
    Save,
    /// The hidden overlay button of the compatibility host.
    Overlay,
    /// The two buttons of the no-game hint.
    BrowseChampions,
    OpenBuilds,
}

fn base_class(id: &str) -> &'static str {
    match id {
        "live-runes-card" => "card live-runes-card",
        "live-skills-card" => "card live-skills-card",
        "live-matchups" => "card live-matchups-card",
        "live-card" => "card key live-nextbuy-card",
        "live-spells-card" => "card live-spells-card",
        _ => "card",
    }
}

/// `div#live-rec` with its columns in `left`/`right` (the order the board
/// mounted with).
#[component]
pub fn BoardView(
    dashboard: Dashboard,
    panel: PanelView,
    matchups: MatchupsCard,
    next: NextBuyView,
    mayhem: MayhemView,
    hosts: Hosts,
    lang: Lang,
    left: Vec<String>,
    right: Vec<String>,
    mayhem_first: bool,
    on_action: EventHandler<CardAction>,
) -> Element {
    let panel = Rc::new(panel);
    let matchups = Rc::new(matchups);
    let next = Rc::new((next, hosts));
    let card = |id: &String| {
        let Some(id) = companion_core::layout::LAYOUT_DEFAULT
            .into_iter()
            .find(|known| *known == id)
        else {
            return rsx! {};
        };
        let content = match id {
            "live-matchups" => CardContent::Matchups(matchups.clone()),
            "live-card" => CardContent::Build(next.clone(), panel.clone()),
            _ => CardContent::Panel(panel.clone()),
        };
        rsx! {
            Card {
                key: "{id}",
                id,
                content,
                hidden: dashboard.is_hidden(id),
                set_up: dashboard.order_epoch > 0,
                dragging: dashboard.dragging.as_deref() == Some(id),
                drop_target: dashboard.drop_target.as_deref() == Some(id),
                lang,
                on_action,
            }
        }
    };
    let mayhem_spotlight = mayhem.spotlight;
    let mayhem_card = rsx! {
        mayhem::MayhemCard {
            hidden: dashboard.is_hidden(MAYHEM_CARD),
            view: mayhem,
            lang,
            on_action,
        }
    };
    rsx! {
        div { class: "live-board", id: "live-rec", hidden: dashboard.board_hidden,
            Compat { panel: panel.clone(), on_action }
            LiveDataStatus { panel: panel.clone(), lang }
            div { class: "live-column", "data-live-column": "left",
                for id in left.iter() {
                    {card(id)}
                }
            }
            div { class: "live-column", "data-live-column": "right",
                if mayhem_first && !mayhem_spotlight {
                    {mayhem_card.clone()}
                }
                for id in right.iter() {
                    {card(id)}
                }
                if !mayhem_first && !mayhem_spotlight {
                    {mayhem_card}
                }
            }
        }
    }
}

/// The hidden hosts the old page keeps for its action and source logic.
#[component]
fn Compat(panel: Rc<PanelView>, on_action: EventHandler<CardAction>) -> Element {
    rsx! {
        div { class: "live-compat", hidden: true,
            span { id: "live-rec-meta", "{panel.meta}" }
            div { id: "live-source", hidden: panel.source.hidden,
                Remount { epoch: panel.source_renders,
                    for (id , label , on) in &panel.source.buttons {
                        button {
                            class: if *on { "live-src-btn on" } else { "live-src-btn" },
                            onclick: {
                                let id = id.clone();
                                move |_| on_action.call(CardAction::Source(id.clone()))
                            },
                            "{label}"
                        }
                    }
                }
            }
            button { id: "live-act-save", "type": "button", hidden: panel.save_hidden,
                onclick: move |_| on_action.call(CardAction::Save),
            }
            button { id: "live-act-overlay", "type": "button",
                onclick: move |_| on_action.call(CardAction::Overlay),
            }
            div { id: "live-items",
                Remount { epoch: panel.renders,
                    for group in &panel.items {
                        div { class: "item-group",
                            div { class: "item-group-label", "{group.label}" }
                            div {
                                OptionRows { rows: group.rows.clone() }
                            }
                        }
                    }
                }
            }
        }
    }
}

// Keep unrelated ticks out of the card's props. Only a card that actually
// renders needs to copy the owned model its child consumes.
#[derive(Clone, PartialEq)]
enum CardContent {
    Panel(Rc<PanelView>),
    Matchups(Rc<MatchupsCard>),
    Build(Rc<(NextBuyView, Hosts)>, Rc<PanelView>),
}

/// One reorderable card with the controls `setupDashboard` adds.
#[component]
fn Card(
    id: &'static str,
    content: CardContent,
    hidden: bool,
    set_up: bool,
    dragging: bool,
    drop_target: bool,
    lang: Lang,
    on_action: EventHandler<CardAction>,
) -> Element {
    // The controls and the class come with the dashboard's setup.
    let mut class = base_class(id).to_owned();
    if set_up {
        class.push_str(" reorder-card");
    }
    if dragging {
        class.push_str(" dragging");
    }
    if drop_target {
        class.push_str(" drop-target");
    }
    let marker = match &content {
        CardContent::Panel(panel) | CardContent::Build(_, panel) => panel.status.as_ref(),
        CardContent::Matchups(_) => None,
    }
    .and_then(|status| status.mark_for(id))
    // Confirmed current data has nothing to report; the global status says it once.
    .filter(|mark| mark.freshness != Freshness::Current)
    .map(|mark| source_mark(mark, lang, on_action))
    .unwrap_or_else(|| rsx! {});
    rsx! {
        section {
            class,
            id,
            "data-reorder": id,
            hidden,
            if set_up {
                Controls { id, lang, on_action }
            }
            match content {
                CardContent::Matchups(card) => rsx! { matchups::MatchupsCardView { card: (*card).clone(), lang } },
                CardContent::Build(next, panel) => rsx! {
                    h2 {
                        span { "data-i18n": "live.buildProgress", {i18n_ctx::tr(lang, "live.buildProgress").as_ref()} }
                        {marker}
                    }
                    if next.1.live {
                        next_buy::NextBuyCard { view: next.0.clone(), hosts: next.1.clone(), lang, on_action }
                    }
                    power::PowerCard { panel, remaining: next.0.spike_remaining, lang }
                },
                CardContent::Panel(panel) => match id {
                    "live-runes-card" => rsx! { runes::RunesCard { panel, lang, mark: marker, on_action } },
                    "live-skills-card" => rsx! { skills::SkillsCard { panel, lang, mark: marker } },
                    "live-spells-card" => rsx! { spells::SpellsCard { panel, lang, mark: marker } },
                    _ => rsx! {},
                },
            }
        }
    }
}

/// ▲, ▼, the drag handle and ✕, in the order `insertBefore` leaves them.
#[component]
fn Controls(id: &'static str, lang: Lang, on_action: EventHandler<CardAction>) -> Element {
    let up = i18n_ctx::tr(lang, "customize.moveUp").into_owned();
    let down = i18n_ctx::tr(lang, "customize.moveDown").into_owned();
    let drag = i18n_ctx::tr(lang, "customize.dragHint").into_owned();
    let hide = i18n_ctx::tr(lang, "customize.hideWidget").into_owned();
    rsx! {
        button {
            class: "card-move-btn card-move-up",
            "type": "button",
            title: "{up}",
            "aria-label": "{up}",
            "data-i18n-title": "customize.moveUp",
            "data-i18n-aria": "customize.moveUp",
            onclick: move |_| on_action.call(CardAction::Move(id, -1)),
            "\u{25b2}"
        }
        button {
            class: "card-move-btn card-move-down",
            "type": "button",
            title: "{down}",
            "aria-label": "{down}",
            "data-i18n-title": "customize.moveDown",
            "data-i18n-aria": "customize.moveDown",
            onclick: move |_| on_action.call(CardAction::Move(id, 1)),
            "\u{25bc}"
        }
        div { class: "card-drag-handle", title: "{drag}", "data-i18n-title": "customize.dragHint", "\u{283f}" }
        button {
            class: "card-remove-btn",
            "type": "button",
            title: "{hide}",
            "aria-label": "{hide}",
            "data-i18n-title": "customize.hideWidget",
            "data-i18n-aria": "customize.hideWidget",
            onclick: move |_| on_action.call(CardAction::Hide(id)),
            "\u{2715}"
        }
    }
}

#[component]
fn LiveDataStatus(panel: Rc<PanelView>, lang: Lang) -> Element {
    let Some(status) = &panel.status else {
        return rsx! {};
    };
    let provenance = status
        .meta
        .provenance
        .as_ref()
        .filter(|p| !p.rows.is_empty());
    rsx! {
        details {
            id: "live-data-status",
            class: "live-data-status data-provenance full-width",
            "data-freshness": status.overall,
            summary {
                "{status.meta.text}"
                if status.overall == "partial" {
                    " · " {i18n_ctx::tr(lang, "live.status.partial").as_ref()}
                }
            }
            Remount { epoch: panel.renders,
                if let Some(sources) = provenance {
                    dl { class: "data-provenance-list", "aria-label": "{sources.summary}",
                        for (label, text) in &sources.rows {
                            dt { "{label}" }
                            dd { "{text}" }
                        }
                    }
                } else {
                    {i18n_ctx::tr(lang, "rec.sectionUnavailable").as_ref()}
                }
            }
        }
    }
}

fn source_mark(mark: &SourceMark, lang: Lang, on_action: EventHandler<CardAction>) -> Element {
    let freshness_label = i18n_ctx::tr(
        lang,
        match mark.freshness {
            Freshness::Current => "rec.current",
            Freshness::Stale => "rec.metaStale",
            Freshness::Unknown => "rec.freshnessUnknown",
        },
    );
    // A distinct glyph per state, so the state never rests on colour alone.
    let (freshness, symbol) = match mark.freshness {
        Freshness::Current => ("current", "M5 12l4 4 10-10"),
        Freshness::Stale => ("stale", "M12 5v9m0 4v1"),
        Freshness::Unknown => ("unknown", "M8 9a4 4 0 1 1 6 3.5Q12 14 12 15m0 3v1"),
    };
    let label = format!(
        "{freshness_label} · {}: {}",
        i18n_ctx::tr(lang, "rec.sources"),
        mark.text
    );
    rsx! {
        button {
            "type": "button",
            class: "live-source-mark {freshness}",
            "data-freshness": freshness,
            "aria-controls": "live-data-status",
            "aria-label": "{label}",
            title: "{label}",
            onclick: move |_| on_action.call(CardAction::ShowStatus),
            svg { view_box: "0 0 24 24", width: "14", height: "14", "aria-hidden": "true",
                path { d: symbol, fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round" }
            }
        }
    }
}

/// `section#live-empty`: the hint without a match, with the jumps to the
/// Champions and the Builds tab.
#[component]
pub fn LiveEmpty(hidden: bool, lang: Lang, on_action: EventHandler<CardAction>) -> Element {
    rsx! {
        section { class: "card full-width", id: "live-empty", hidden,
            div { class: "rec-empty", "data-i18n": "live.empty", {i18n_ctx::tr(lang, "live.empty").as_ref()} }
            div { class: "refined-recovery-strip",
                button {
                    "type": "button",
                    id: "live-browse-champions",
                    class: "mini",
                    "data-i18n": "live.browseChampions",
                    onclick: move |_| on_action.call(CardAction::BrowseChampions),
                    {i18n_ctx::tr(lang, "live.browseChampions").as_ref()}
                }
                button {
                    "type": "button",
                    id: "live-open-builds",
                    class: "mini",
                    "data-i18n": "live.openBuilds",
                    onclick: move |_| on_action.call(CardAction::OpenBuilds),
                    {i18n_ctx::tr(lang, "live.openBuilds").as_ref()}
                }
            }
        }
    }
}
