//! The markup of `div#live-rec`: the hidden compatibility hosts, the two
//! columns with the six reorderable cards and the Mayhem card, the customize
//! controls `setupDashboard` puts on every card, and the no-game hint.

use std::rc::Rc;

use companion_core::i18n::Lang;
use companion_core::live_board::{
    Dashboard, Hosts, MatchupsCard, MayhemView, NextBuyView, Note, PanelView, MAYHEM_CARD,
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
        _ => "card live-power-card",
    }
}

/// The card ids as the static strings the markup uses.
fn static_id(id: &str) -> &'static str {
    companion_core::live_board::CARDS
        .iter()
        .copied()
        .find(|known| *known == id)
        .unwrap_or("live-power-card")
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
        let id = static_id(id);
        let content = match id {
            "live-matchups" => CardContent::Matchups(matchups.clone()),
            "live-card" => CardContent::NextBuy(next.clone()),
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
    let mayhem_card = rsx! {
        mayhem::MayhemCard { hidden: dashboard.is_hidden(MAYHEM_CARD), view: mayhem, lang }
    };
    rsx! {
        div { class: "live-board", id: "live-rec", hidden: dashboard.board_hidden,
            Compat { panel: panel.clone(), on_action }
            div { class: "live-column", "data-live-column": "left",
                for id in left.iter() {
                    {card(id)}
                }
            }
            div { class: "live-column", "data-live-column": "right",
                if mayhem_first {
                    {mayhem_card.clone()}
                }
                for id in right.iter() {
                    {card(id)}
                }
                if !mayhem_first {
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
    NextBuy(Rc<(NextBuyView, Hosts)>),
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
    let note = match &content {
        CardContent::Panel(panel) => companion_core::live_board::panel::NOTE_CARDS
            .iter()
            .position(|(known, _)| *known == id)
            .and_then(|slot| panel.notes[slot].as_ref())
            .map(|note| (note.clone(), panel.renders)),
        _ => None,
    };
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
                CardContent::NextBuy(next) => rsx! { next_buy::NextBuyCard { view: next.0.clone(), hosts: next.1.clone(), lang, on_action } },
                CardContent::Panel(panel) => match id {
                    "live-runes-card" => rsx! { runes::RunesCard { panel, lang, on_action } },
                    "live-skills-card" => rsx! { skills::SkillsCard { panel, lang } },
                    "live-spells-card" => rsx! { spells::SpellsCard { panel, lang } },
                    _ => rsx! { power::PowerCard { panel, lang } },
                },
            }
            if let Some((note, epoch)) = note {
                SourceNote { note, epoch }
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

/// The source note of a card: the disclosure stays, its content is refilled
/// at every render of the panel.
#[component]
fn SourceNote(note: Note, epoch: u64) -> Element {
    rsx! {
        details { class: "data-source-note",
            Remount { epoch,
                summary { "{note.summary}" }
                span { "{note.text}" }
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
