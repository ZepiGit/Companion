//! The controls above the champion lists (`.rec-controls`): the search with
//! its autocomplete, the rank dropdown, the customize switch with its section
//! toggles and the position tabs. The autocomplete is the ARIA combobox of
//! `attachChampAutocomplete`; the same component serves the Mayhem hub's
//! champion filter.

use companion_core::champs_model::{
    champ_by_name, filter_champs, rank_option, ChampRef, PosText, RankOption, POS_TABS,
    RANK_OPTIONS,
};
use companion_core::i18n::Lang;
use companion_core::rec_model::{element_key, element_on};
use companion_core::shell::{roving_next, RovingKey};
use dioxus::html::Key;
use dioxus::prelude::*;

use super::{current_rank, focus_selector, select_champion, ChampsCtx, GameImg};
use crate::i18n_ctx;
use crate::image::sleep_ms;
use crate::state::AppState;

/// Suggestions of the autocomplete lists.
const AUTOCOMPLETE_HITS: usize = 8;
/// The pause before a blur closes the list, so a click on an option wins
/// against the blur of the input.
const BLUR_CLOSE_MS: u64 = 120;

/// The magnifier of the champion search; the builds search draws the same icon.
#[component]
pub(crate) fn ChampSearchIcon() -> Element {
    rsx! {
        svg {
            class: "champ-search-icon",
            view_box: "0 0 24 24",
            "aria-hidden": "true",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            circle { cx: "11", cy: "11", r: "8" }
            path { d: "m21 21-4.3-4.3" }
        }
    }
}

#[component]
pub(crate) fn RecControls() -> Element {
    let state = use_context::<AppState>();
    let champs = state.data.champs.clone();
    let ctx = use_context::<ChampsCtx>();
    let lang = state.lang();

    let pick_state = state.clone();
    let change_state = state.clone();
    let change_input = champs.rec_input;
    rsx! {
        div { class: "rec-controls",
            // Champion search: the magnifier icon and the custom autocomplete.
            div { class: "champ-search",
                ChampSearchIcon {}
                ChampAutocomplete {
                    input_id: "rec-champ".to_owned(),
                    listbox_id: "rec-champ-ac".to_owned(),
                    value: champs.rec_input,
                    placeholder_key: "champions.search".to_owned(),
                    lang,
                    on_pick: move |champion: ChampRef| select_champion(&pick_state, &champion),
                    // `change`: a typed name resolves without a dropdown pick
                    // (blur or Enter). A champion that is already selected is
                    // not selected again, which prevents a double load after
                    // a pick.
                    on_change: move |_| {
                        let typed = change_input.peek().clone();
                        let Some(found) = champ_by_name(&ctx.champs.peek(), &typed) else { return };
                        let current = change_state.data.champion.current.peek().as_ref().map(|pick| pick.id);
                        if current != Some(found.id) {
                            select_champion(&change_state, &found);
                        }
                    },
                }
            }
            RankDropdown {}
            CustomizeToggles {}
            PosTabs {}
        }
    }
}

/// The champion autocomplete: an input, and the listbox that follows it. The
/// suggestions are `filter_champs`; keyboard (arrows, Enter, Escape) and
/// mouse (mousedown, so the pick lands before the blur) both pick.
#[component]
pub(crate) fn ChampAutocomplete(
    input_id: String,
    listbox_id: String,
    value: Signal<String>,
    placeholder_key: String,
    lang: Lang,
    on_pick: EventHandler<ChampRef>,
    on_change: Option<EventHandler<()>>,
    aria_label_key: Option<String>,
    input_style: Option<String>,
) -> Element {
    let ctx = use_context::<ChampsCtx>();
    let mut open = use_signal(|| false);
    let mut active = use_signal(|| 0_usize);
    let mut items = use_signal(Vec::<ChampRef>::new);
    // Bumped by every blur and every open; a delayed close only applies while
    // it still carries the current number.
    let mut blur_phase = use_signal(|| 0_u64);

    let mut close = move || {
        open.set(false);
        items.set(Vec::new());
        active.set(0);
    };
    let mut open_list = move |query: String| {
        blur_phase += 1;
        let hits = filter_champs(
            &ctx.champs.peek(),
            &query,
            AUTOCOMPLETE_HITS,
            Some(&ctx.ranks.peek()),
        );
        if hits.is_empty() {
            close();
        } else {
            items.set(hits);
            active.set(0);
            open.set(true);
        }
    };
    let mut pick = move |champion: ChampRef| {
        value.set(champion.name.clone());
        blur_phase += 1;
        close();
        on_pick.call(champion);
    };

    let hits = items.read().clone();
    let active_index = *active.read();
    let is_open = *open.read();
    let placeholder = i18n_ctx::tr(lang, &placeholder_key).into_owned();
    let aria_label = aria_label_key
        .as_ref()
        .map(|key| i18n_ctx::tr(lang, key).into_owned());
    let active_id =
        (is_open && !hits.is_empty()).then(|| format!("{listbox_id}-opt-{active_index}"));

    let keydown_list_len = hits.len();
    let listbox_for_scroll = listbox_id.clone();
    let on_keydown_pick = hits.clone();
    rsx! {
        input {
            id: "{input_id}",
            "type": "text",
            autocomplete: "off",
            placeholder: "{placeholder}",
            "data-i18n-ph": "{placeholder_key}",
            aria_label: aria_label.clone(),
            "data-i18n-aria": if aria_label.is_some() { aria_label_key.clone() } else { None },
            style: input_style.clone(),
            role: "combobox",
            aria_autocomplete: "list",
            aria_expanded: if is_open { "true" } else { "false" },
            aria_controls: "{listbox_id}",
            aria_activedescendant: active_id,
            value: "{value}",
            oninput: move |event| {
                let text = event.value();
                value.set(text.clone());
                open_list(text);
            },
            onfocus: move |_| {
                blur_phase += 1;
                let text = value.peek().clone();
                if !text.is_empty() {
                    open_list(text);
                }
            },
            onblur: move |_| {
                blur_phase += 1;
                let phase = *blur_phase.peek();
                spawn(async move {
                    sleep_ms(BLUR_CLOSE_MS).await;
                    if *blur_phase.peek() == phase {
                        close();
                    }
                });
            },
            onchange: move |_| {
                if let Some(on_change) = on_change {
                    on_change.call(());
                }
            },
            onkeydown: move |event| {
                if event.is_auto_repeating() {
                    return;
                }
                let key = event.key();
                if key == Key::ArrowDown {
                    event.prevent_default();
                    if !*open.peek() {
                        open_list(value.peek().clone());
                    } else if keydown_list_len > 0 {
                        let next = (*active.peek() + 1) % keydown_list_len;
                        active.set(next);
                        scroll_option_into_view(&listbox_for_scroll, next);
                    }
                } else if key == Key::ArrowUp {
                    if !*open.peek() || keydown_list_len == 0 {
                        return;
                    }
                    event.prevent_default();
                    let next = (*active.peek() + keydown_list_len - 1) % keydown_list_len;
                    active.set(next);
                    scroll_option_into_view(&listbox_for_scroll, next);
                } else if key == Key::Enter {
                    if *open.peek() {
                        // Read the index first: a guard held across the pick
                        // would still be borrowed when the pick resets it.
                        let index = *active.peek();
                        if let Some(champion) = on_keydown_pick.get(index) {
                            event.prevent_default();
                            pick(champion.clone());
                        }
                    }
                } else if key == Key::Escape && *open.peek() {
                    event.prevent_default();
                    close();
                }
            },
        }
        div {
            id: "{listbox_id}",
            class: "champ-ac",
            role: "listbox",
            hidden: !is_open,
            for (index , champion) in hits.iter().enumerate() {
                {
                    let champion_for_pick = champion.clone();
                    let selected = index == active_index;
                    rsx! {
                        div {
                            key: "{champion.id}",
                            id: "{listbox_id}-opt-{index}",
                            class: if selected { "champ-ac-opt active" } else { "champ-ac-opt" },
                            role: "option",
                            aria_selected: if selected { "true" } else { "false" },
                            // mousedown instead of click: the click must not
                            // trigger blur and close the list before the pick.
                            onmousedown: move |event| {
                                event.prevent_default();
                                pick(champion_for_pick.clone());
                            },
                            GameImg { url: ctx.icon_of(champion.id), class: "champ-ac-icon".to_owned(), title: Some(champion.name.clone()) }
                            span { class: "champ-ac-name", "{champion.name}" }
                        }
                    }
                }
            }
        }
    }
}

/// `scrollIntoView({ block: "nearest" })` of the active option.
fn scroll_option_into_view(listbox_id: &str, index: usize) {
    let id = format!("{listbox_id}-opt-{index}");
    let script = format!(
        "document.getElementById({})?.scrollIntoView?.({{ block: 'nearest' }});",
        serde_json::to_string(&id).expect("an id serializes")
    );
    spawn(async move {
        let _ = dioxus::document::eval(&script).await;
    });
}

/// The English name of a rank (the crest title): the label without the plus.
fn rank_name(option: &RankOption) -> String {
    option
        .label
        .map(|label| label.trim_end_matches('+').to_owned())
        .unwrap_or_default()
}

/// The icon of a rank option: the crest image, or the three dots of "all
/// ranks".
#[component]
fn RankIcon(option: RankOption) -> Element {
    match option.label {
        Some(_) => {
            let name = rank_name(&option);
            rsx! {
                img {
                    class: "dd-icon-img",
                    src: "assets/ranks/{option.value}.svg",
                    alt: "{name}",
                    title: "{name}",
                    decoding: "async",
                }
            }
        }
        None => rsx! {
            svg {
                class: "dd-icon-svg",
                view_box: "0 0 24 24",
                width: "18",
                height: "18",
                "aria-hidden": "true",
                circle { cx: "5", cy: "12", r: "2.1", fill: "currentColor" }
                circle { cx: "12", cy: "12", r: "2.1", fill: "currentColor" }
                circle { cx: "19", cy: "12", r: "2.1", fill: "currentColor" }
            }
        },
    }
}

fn rank_label(option: &RankOption, lang: Lang) -> String {
    match option.label {
        Some(label) => label.to_owned(),
        None => i18n_ctx::tr(lang, "champions.tier.all").into_owned(),
    }
}

/// The rank dropdown: the APG select-only combobox of `createIconDropdown`.
/// The stored value is `recTier_v1`; a change writes it and nothing else (the
/// lists that depend on it read the store).
#[component]
fn RankDropdown() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let current = current_rank(&state);
    let selected = rank_option(&current);
    let selected_index = RANK_OPTIONS
        .iter()
        .position(|option| option.value == selected.value)
        .unwrap_or(0);
    let mut open = use_signal(|| false);
    let mut active = use_signal(|| 0_usize);

    let label = i18n_ctx::tr(lang, "champions.tierLabel").into_owned();
    let is_open = *open.read();
    let active_index = *active.read();
    let choose_state = state.clone();
    let choose = use_callback(move |index: usize| {
        open.set(false);
        focus_selector("#rec-tier .dd-btn");
        let option = RANK_OPTIONS[index];
        if option.value != selected.value {
            choose_state
                .data
                .champs
                .choose_rank(&choose_state, option.value);
        }
    });
    let count = RANK_OPTIONS.len();
    rsx! {
        div { id: "rec-tier", class: "icon-dd",
            button {
                class: "dd-btn",
                "type": "button",
                role: "combobox",
                aria_haspopup: "listbox",
                aria_expanded: if is_open { "true" } else { "false" },
                aria_controls: "rec-tier-list",
                aria_activedescendant: if is_open { Some(format!("rec-tier-list-opt-{active_index}")) } else { None },
                title: "{label}",
                aria_label: "{label}",
                onclick: move |_| {
                    if *open.peek() {
                        open.set(false);
                    } else {
                        active.set(selected_index);
                        open.set(true);
                    }
                },
                onblur: move |_| open.set(false),
                onkeydown: move |event| {
                    if event.is_auto_repeating() {
                        return;
                    }
                    let key = event.key();
                    let is_open = *open.peek();
                    if key == Key::ArrowDown || key == Key::ArrowUp {
                        event.prevent_default();
                        if !is_open {
                            active.set(selected_index);
                            open.set(true);
                        } else {
                            let roving = if key == Key::ArrowDown {
                                RovingKey::ArrowDown
                            } else {
                                RovingKey::ArrowUp
                            };
                            let current = *active.peek();
                            if let Some(next) = roving_next(roving, current, count) {
                                active.set(next);
                            }
                        }
                    } else if key == Key::Home && is_open {
                        event.prevent_default();
                        active.set(0);
                    } else if key == Key::End && is_open {
                        event.prevent_default();
                        active.set(count - 1);
                    } else if key == Key::Enter || key == Key::Character(" ".to_owned()) {
                        event.prevent_default();
                        if !is_open {
                            active.set(selected_index);
                            open.set(true);
                        } else {
                            let index = *active.peek();
                            choose.call(index);
                        }
                    } else if key == Key::Escape && is_open {
                        event.prevent_default();
                        open.set(false);
                    } else if key == Key::Tab {
                        // Close, and let the focus move on normally.
                        open.set(false);
                    }
                },
                span { class: "dd-btn-icon", RankIcon { option: *selected } }
                span { class: "dd-btn-label", "{rank_label(selected, lang)}" }
                span { class: "dd-caret", "aria-hidden": "true", "▾" }
            }
            div {
                id: "rec-tier-list",
                class: "dd-list",
                role: "listbox",
                hidden: !is_open,
                if is_open {
                    for (index , option) in RANK_OPTIONS.iter().enumerate() {
                        div {
                            key: "{option.value}",
                            id: "rec-tier-list-opt-{index}",
                            class: {
                                let mut class = String::from("dd-opt");
                                if option.value == selected.value {
                                    class.push_str(" selected");
                                }
                                if index == active_index {
                                    class.push_str(" active");
                                }
                                class
                            },
                            role: "option",
                            aria_selected: if option.value == selected.value { "true" } else { "false" },
                            // mousedown instead of click: the click must not
                            // trigger a blur before the selection applies.
                            onmousedown: move |event| {
                                event.prevent_default();
                                choose.call(index);
                            },
                            span { class: "dd-opt-icon", RankIcon { option: *option } }
                            span { class: "dd-opt-label", "{rank_label(option, lang)}" }
                        }
                    }
                }
            }
        }
    }
}

/// The section switches of the customize grid: (`data-elem`, i18n key).
const TOGGLES: [(&str, &str); 8] = [
    ("runes", "settings.elem.runes"),
    ("spells", "settings.elem.spells"),
    ("skills", "settings.elem.skills"),
    ("variants", "rec.variants"),
    ("starter", "items.starting"),
    ("completed", "items.completed"),
    ("probuilds", "settings.elem.probuilds"),
    ("matchups", "settings.elem.matchups"),
];

/// The customize button and the grid of section switches. The switches store
/// `recElem_<elem>_v1`; the edit mode also sets `champs-edit-mode` on the
/// body, which the section hide buttons of the build column key on.
#[component]
fn CustomizeToggles() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let mut editing = state.data.champs.editing;
    let is_editing = *editing.read();

    use_effect(move || {
        let on = *editing.read();
        spawn(async move {
            let _ = dioxus::document::eval(&format!(
                "document.body.classList.toggle('champs-edit-mode', {on});"
            ))
            .await;
        });
    });

    let key = if is_editing {
        "customize.done"
    } else {
        "champions.customize"
    };
    let prefs = state.prefs();
    rsx! {
        button {
            "type": "button",
            id: "champs-customize-btn",
            class: "mini",
            aria_expanded: if is_editing { "true" } else { "false" },
            aria_controls: "rec-toggles",
            aria_pressed: if is_editing { "true" } else { "false" },
            "data-i18n": "{key}",
            onclick: move |_| {
                let next = !*editing.peek();
                editing.set(next);
            },
            {i18n_ctx::tr(lang, key).as_ref()}
        }
        div { class: "toggle-grid", id: "rec-toggles", hidden: !is_editing,
            for (elem , label_key) in TOGGLES {
                {
                    let storage_key = element_key(elem);
                    let checked = element_on(prefs.read().get(&storage_key));
                    let write_state = state.clone();
                    rsx! {
                        label { key: "{elem}", class: "switch-row",
                            input {
                                "type": "checkbox",
                                role: "switch",
                                "data-elem": "{elem}",
                                checked,
                                onchange: move |event| {
                                    write_state.store_set(&storage_key, if event.checked() { "1" } else { "0" });
                                    write_state.data.champs.detail.apply_visibility(&write_state);
                                },
                            }
                            span { "data-i18n": "{label_key}", {i18n_ctx::tr(lang, label_key).as_ref()} }
                        }
                    }
                }
            }
        }
    }
}

/// The position tabs: AUTO, the five lanes and the two mode scopes. Which of
/// them show is a CSS matter of `body[data-mode]`.
#[component]
fn PosTabs() -> Element {
    let state = use_context::<AppState>();
    let lang = state.lang();
    let rec_pos = state.data.champs.rec_pos;
    let current = rec_pos.read().clone();
    rsx! {
        div { class: "pos-tabs", id: "pos-tabs",
            for tab in POS_TABS {
                button {
                    key: "{tab.pos}",
                    "data-pos": "{tab.pos}",
                    class: {
                        let mut class = String::from("pos-tab");
                        if tab.mode_tab {
                            class.push_str(" mode");
                        }
                        if current == tab.pos {
                            class.push_str(" active");
                        }
                        class
                    },
                    title: if tab.mode_tab { Some(match tab.text { PosText::Fixed(text) => text, PosText::Key(_) => "" }) } else { None },
                    "data-i18n": if let PosText::Key(key) = tab.text { Some(key) } else { None },
                    onclick: {
                        let state = state.clone();
                        move |_| state.data.champs.set_rec_pos(&state, tab.pos)
                    },
                    match tab.text {
                        PosText::Key(key) => rsx! { {i18n_ctx::tr(lang, key).as_ref()} },
                        PosText::Fixed(text) => rsx! { "{text}" },
                    }
                }
            }
        }
    }
}
