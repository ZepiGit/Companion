//! The Mayhem augment hub (`#ov-mayhem-host`) and the augment detail drawer
//! (`#deep-dive-drawer`). The hub lists the general ARAM pool or, with a
//! champion chosen, that champion's augments: a window of ten cards before the
//! list scrolls (the CSS cap), a search, and the detail drawer a card opens.
//! The loads and their sequence numbers are `MayhemHub` of the model.

use std::borrow::Cow;

use companion_core::champs_model::{
    deep_dive_content, AugmentCard, ChampRef, ChampSel, DeepDiveContent, HubView, ScopeNote,
};
use companion_core::i18n::Lang;
use companion_core::shell::Mode;
use dioxus::prelude::*;

use super::escape;
use super::picker::ChampAutocomplete;
use super::{ChampsCtx, DrawerState, GameImg};
use crate::i18n_ctx;
use crate::state::AppState;
use crate::state_card::StateCard;

/// The inline styles of the toolbar and the champion filter, as the old
/// markup carries them.
const TOOLBAR_STYLE: &str = "display: flex; gap: 8px; margin-bottom: 16px; flex-wrap: wrap;";
const CHAMP_BOX_STYLE: &str = "flex: 1; min-width: 200px; margin: 0; position: relative;";
const CHAMP_INPUT_STYLE: &str = "width: 100%; border: 1px solid var(--line); border-radius: var(--r-sm); padding: 4px 8px; background: var(--bg-3); color: var(--text);";

#[component]
pub(crate) fn MayhemHubHost() -> Element {
    let state = use_context::<AppState>();
    let ctx = use_context::<ChampsCtx>();
    let champs = state.data.champs.clone();
    let lang = state.lang();
    let mode = state.mode();

    let search = champs.hub_search.read().clone();
    let fallback = i18n_ctx::tr(lang, "mayhem.augment");
    let (view, champion) = {
        let hub = champs.hub.read();
        (hub.view(&search, &fallback), hub.champion().cloned())
    };
    let drawer = champs.drawer.read().clone();

    let pick_champs = champs.clone();
    let clear_champs = champs.clone();
    let retry_champs = champs.clone();
    let card_champs = champs.clone();
    let search_champs = champs.clone();
    let champion_scope = champion.is_some();
    rsx! {
        div { id: "ov-mayhem-host", hidden: mode != Mode::Mayhem,
            div { class: "rec-head",
                h2 { "data-i18n": "mayhem.title", {i18n_ctx::tr(lang, "mayhem.title").as_ref()} }
            }
            p { class: "settings-hint", "data-i18n": "mayhem.hint", {i18n_ctx::tr(lang, "mayhem.hint").as_ref()} }
            div { class: "mayhem-toolbar", style: TOOLBAR_STYLE,
                div { class: "search-box search-box-grow",
                    input {
                        class: "view-search-input",
                        "type": "text",
                        id: "mayhem-search",
                        placeholder: "{i18n_ctx::tr(lang, \"mayhem.search\")}",
                        aria_label: "{i18n_ctx::tr(lang, \"mayhem.search\")}",
                        "data-i18n-ph": "mayhem.search",
                        "data-i18n-aria": "mayhem.search",
                        value: "{search}",
                        oninput: move |event| {
                            let mut hub_search = search_champs.hub_search;
                            hub_search.set(event.value());
                        },
                    }
                }
                div { class: "search-box", style: CHAMP_BOX_STYLE,
                    ChampAutocomplete {
                        input_id: "mayhem-champ".to_owned(),
                        listbox_id: "mayhem-champ-ac".to_owned(),
                        value: champs.hub_input,
                        placeholder_key: "mayhem.champPlaceholder".to_owned(),
                        aria_label_key: Some("mayhem.champPlaceholder".to_owned()),
                        input_style: Some(CHAMP_INPUT_STYLE.to_owned()),
                        lang,
                        on_pick: move |picked: ChampRef| {
                            let slug = ctx.slug_of(&picked);
                            pick_champs.pick_hub_champion(ChampSel { id: picked.id, name: picked.name, slug });
                        },
                    }
                }
                button {
                    "type": "button",
                    id: "mayhem-champ-clear",
                    class: "mini",
                    "data-i18n": "mayhem.champClear",
                    "data-i18n-aria": "mayhem.champClear",
                    aria_label: "{i18n_ctx::tr(lang, \"mayhem.champClear\")}",
                    hidden: !champion_scope,
                    onclick: move |_| clear_champs.clear_hub_champion(),
                    {i18n_ctx::tr(lang, "mayhem.champClear").as_ref()}
                }
            }
            div { id: "mayhem-champ-bar", hidden: !champion_scope,
                if let Some(champion) = champion.clone() {
                    div { class: "mayhem-champ-summary",
                        GameImg { url: ctx.icon_of(champion.id), class: "mayhem-champ-icon".to_owned(), title: Some(champion.name.clone()) }
                        div { style: "display: flex; flex-direction: column;",
                            strong { "{champion.name}" }
                            span { class: "settings-hint", {i18n_ctx::tr(lang, "mayhem.champ.note").as_ref()} }
                        }
                    }
                }
            }
            HubBody {
                view,
                lang,
                drawer,
                shown: mode == Mode::Mayhem,
                on_retry: move |_| retry_champs.retry_hub(),
                on_card: move |card: AugmentCard| card_champs.toggle_drawer(card.entry, champion_scope),
            }
        }
    }
}

/// The scope note, the state cards and the augment list. `shown` is whether
/// the hub is the selected mode: only then are the cards built. The pool holds
/// every augment of the mode (about 240 cards, 60 % of the document at start
/// in the default mode); the containers stay either way, so the ids do too.
#[component]
pub fn HubBody(
    view: HubView,
    lang: Lang,
    drawer: DrawerState,
    #[props(default = true)] shown: bool,
    on_retry: EventHandler<()>,
    on_card: EventHandler<AugmentCard>,
) -> Element {
    let note = match &view {
        HubView::NoData { note } | HubView::Cards { note, .. } => {
            Some(note_text(note, lang).into_owned())
        }
        _ => None,
    };
    rsx! {
        div { id: "mayhem-scope-note", class: "mayhem-scope-note", hidden: note.is_none(),
            if let Some(note) = note.clone() {
                "{note}"
            }
        }
        div { id: "mayhem-augment-grid", class: "augment-grid mayhem-augment-scroll",
            match view {
                HubView::Loading { champion: None } => rsx! {
                    StateCard { kind: "loading".to_owned(), title_key: "state.loading".to_owned(), body_key: Some("mayhem.status.loading".to_owned()), lang }
                },
                // The message names the champion, so its text is built here and
                // carries no translation key.
                HubView::Loading { champion: Some(champion) } => rsx! {
                    div { class: "state-card state-card--loading", role: "status",
                        span { class: "state-card-label", "data-i18n": "state.loading", {i18n_ctx::tr(lang, "state.loading").as_ref()} }
                        p { class: "state-card-body",
                            {companion_core::champs_model::replace_tokens(&i18n_ctx::tr(lang, "mayhem.champ.loading"), &[("champion", champion.as_str())])}
                        }
                    }
                },
                HubView::Error { champion } => rsx! {
                    StateCard {
                        kind: "error".to_owned(),
                        title_key: "state.error".to_owned(),
                        body_key: Some((if champion { "mayhem.champ.failed" } else { "mayhem.status.error" }).to_owned()),
                        action_label_key: Some("state.retry".to_owned()),
                        on_action: Some(Callback::new(move |_| on_retry.call(()))),
                        lang,
                    }
                },
                HubView::Unavailable => rsx! {
                    StateCard { kind: "unavailable".to_owned(), title_key: "state.unavailable".to_owned(), body_key: Some("mayhem.champ.unavailable".to_owned()), lang }
                },
                HubView::NoData { .. } => rsx! {
                    StateCard { kind: "nodata".to_owned(), title_key: "state.nodata".to_owned(), body_key: Some("mayhem.empty".to_owned()), lang }
                },
                HubView::Cards { cards, .. } => rsx! {
                    if shown {
                        for card in cards {
                            AugmentCardView {
                                key: "{card.key}",
                                expanded: drawer.key.as_deref() == Some(card.key.as_str()) && drawer.open,
                                card,
                                lang,
                                on_card,
                            }
                        }
                    }
                },
            }
        }
    }
}

fn note_text(note: &ScopeNote, lang: Lang) -> Cow<'_, str> {
    match note {
        ScopeNote::Mode => i18n_ctx::tr(lang, "mayhem.scope.general"),
        ScopeNote::Champion(name) => Cow::Owned(companion_core::champs_model::replace_tokens(
            &i18n_ctx::tr(lang, "mayhem.scope.champion"),
            &[("champion", name.as_str())],
        )),
    }
}

/// The icon box of an augment card or of the detail drawer: the icon when
/// the source serves one, the sparkle symbol when it does not. The card grid
/// passes `loading: "lazy"`: it holds every augment of the mode in a window
/// of ten, and the Champions tab may be hidden while it fills.
#[component]
fn AugmentIcon(
    icon: Option<String>,
    name: String,
    box_class: &'static str,
    icon_class: &'static str,
    symbol_class: &'static str,
    loading: Option<&'static str>,
) -> Element {
    rsx! {
        div { class: "{box_class}",
            match icon {
                Some(icon) => rsx! {
                    GameImg { url: Some(icon), class: icon_class.to_owned(), title: Some(name), loading }
                },
                None => rsx! {
                    span { class: symbol_class, "✦" }
                },
            }
        }
    }
}

/// One augment card. It is a button that opens the detail drawer; the card
/// carries the drawer key so the focus can return to it.
#[component]
fn AugmentCardView(
    card: AugmentCard,
    expanded: bool,
    lang: Lang,
    on_card: EventHandler<AugmentCard>,
) -> Element {
    let kind = i18n_ctx::tr(lang, "mayhem.augment");
    let tier_text = card.tier.clone().unwrap_or_else(|| "–".to_owned());
    let badge_class = match &card.tier {
        Some(tier) => format!("tier-badge t-{tier}"),
        None => "tier-badge".to_owned(),
    };
    let pick_label = card
        .pick_rate
        .as_ref()
        .map(|rate| format!("{} {rate}", i18n_ctx::tr(lang, "stat.pickrateShort")));
    let for_click = card.clone();
    rsx! {
        button {
            class: "aug-card",
            "type": "button",
            "data-deep-dive-key": "{card.key}",
            aria_controls: "deep-dive-drawer",
            aria_expanded: if expanded { Some("true") } else { None },
            onclick: move |_| on_card.call(for_click.clone()),
            div { class: "aug-card-head",
                div { class: "aug-card-identity",
                    AugmentIcon {
                        icon: card.icon.clone(),
                        name: card.name.clone(),
                        box_class: "aug-card-iconbox",
                        icon_class: "aug-card-icon",
                        symbol_class: "aug-card-symbol",
                        loading: Some("lazy"),
                    }
                    span { class: "aug-card-labels",
                        span { class: "aug-card-name", "{card.name}" }
                        span { class: "aug-card-type", "{kind}" }
                    }
                }
                span { class: "{badge_class}", "{tier_text}" }
            }
            if let Some(label) = pick_label {
                div { class: "aug-card-stats",
                    span { class: "aug-stat", "{label}" }
                }
            }
        }
    }
}

/// The augment detail drawer. It is non-modal: the close button, Escape and
/// a second click on the same card close it. The aside sits below the title
/// bar (the stylesheet starts it there).
#[component]
pub fn DeepDiveDrawer() -> Element {
    let state = use_context::<AppState>();
    if *state.active_tab.read() != companion_core::shell::TabId::Recs {
        return rsx! {};
    }
    rsx! { DrawerContent {} }
}

#[component]
fn DrawerContent() -> Element {
    let state = use_context::<AppState>();
    let champs = state.data.champs.clone();
    let mut drawer_state = champs.drawer;
    use_drop(move || {
        if !drawer_state.peek().hidden {
            drawer_state.set(DrawerState::closed());
        }
    });
    let lang = state.lang();
    let drawer = champs.drawer.read().clone();
    let close_champs = champs.clone();
    let key_champs = champs.clone();
    let fallback = i18n_ctx::tr(lang, "mayhem.augment");
    let content = drawer
        .entry
        .as_ref()
        .map(|entry| deep_dive_content(entry, &fallback));
    rsx! {
        // Escape's bridge owns the close task until the slide-out finishes.
        if !drawer.hidden {
            DrawerKeys {}
        }
        aside {
            class: if drawer.open { "side-drawer open" } else { "side-drawer" },
            id: "deep-dive-drawer",
            role: "dialog",
            aria_labelledby: "deep-dive-title",
            hidden: drawer.hidden,
            // A press inside the drawer (the focus sits on its close button
            // right after it opens). The drawer holds no form field, so the
            // old handler's field exception cannot apply here; presses
            // outside the drawer take the document listener of `escape`.
            onkeydown: move |event| {
                if escape::closes_drawer(&event.key()) {
                    event.prevent_default();
                    key_champs.close_drawer();
                }
            },
            div { class: "deep-dive-header",
                h3 { id: "deep-dive-title", "data-i18n": "mayhem.detailsTitle", {i18n_ctx::tr(lang, "mayhem.detailsTitle").as_ref()} }
                button {
                    class: "mini deep-dive-close",
                    id: "close-deep-dive",
                    "type": "button",
                    "data-i18n": "common.close",
                    "data-i18n-aria": "mayhem.closeDetails",
                    aria_label: "{i18n_ctx::tr(lang, \"mayhem.closeDetails\")}",
                    onclick: move |_| close_champs.close_drawer(),
                    {i18n_ctx::tr(lang, "common.close").as_ref()}
                }
            }
            div { id: "deep-dive-content", class: "deep-dive-content",
                if let Some(content) = content {
                    DeepDiveBody { content, lang }
                }
            }
        }
    }
}

#[component]
fn DrawerKeys() -> Element {
    escape::use_escape_bridge(use_context::<AppState>().data.champs);
    rsx! {}
}

/// The content of an open drawer: hero, description, top champions and the
/// statistics or the honest note that the source serves none.
#[component]
pub fn DeepDiveBody(content: DeepDiveContent, lang: Lang) -> Element {
    let kind = i18n_ctx::tr(lang, "mayhem.augment");
    let tier_line = format!(
        "{kind} · {}",
        companion_core::champs_model::replace_tokens(
            &i18n_ctx::tr(lang, "mayhem.tier"),
            &[("tier", content.tier.as_str())]
        )
    );
    rsx! {
        div { class: "deep-dive-hero",
            AugmentIcon {
                icon: content.icon.clone(),
                name: content.name.clone(),
                box_class: "deep-dive-iconbox",
                icon_class: "deep-dive-icon",
                symbol_class: "deep-dive-symbol",
            }
            div { class: "deep-dive-labels",
                div { class: "deep-dive-name", "{content.name}" }
                div { class: "deep-dive-type", "{tier_line}" }
            }
        }
        if let Some(description) = content.description.clone() {
            div { class: "deep-dive-section",
                span { class: "deep-dive-stat-label", {i18n_ctx::tr(lang, "mayhem.description").as_ref()} }
                p { class: "deep-dive-description", "{description}" }
            }
        }
        if !content.top_champions.is_empty() {
            div { class: "deep-dive-section",
                span { class: "deep-dive-stat-label", {i18n_ctx::tr(lang, "mayhem.topChampions").as_ref()} }
                div { class: "deep-dive-top-champions",
                    for (index , champion) in content.top_champions.iter().enumerate() {
                        span { key: "{index}", class: "deep-dive-chip", "{champion}" }
                    }
                }
            }
        }
        match content.pick_rate.clone() {
            Some(rate) => rsx! {
                div { class: "deep-dive-stats",
                    div { class: "deep-dive-stat ",
                        span { class: "deep-dive-stat-label", {i18n_ctx::tr(lang, "stat.pickrate").as_ref()} }
                        strong { class: "deep-dive-stat-value", "{rate}" }
                    }
                }
            },
            None => rsx! {
                p { class: "deep-dive-note", {i18n_ctx::tr(lang, "mayhem.detailsNoStats").as_ref()} }
            },
        }
    }
}
