//! The collection sub-tab (`collectionView` of ui/profile-view.js): the
//! skins, profile icons, ward skins and emotes of the account, with a top bar
//! (category and grouping), a rail (counts, rarity grid, search, champion
//! picker) and the content (a header with the hit count and the "show all
//! skins" switch, then the groups of cards). What the page shows for a state of
//! its controls is `companion_core::profile_collection::page_view`; the load
//! chains with their identities are [`collection_state`]; this lays the result
//! out and wires the controls.
//!
//! The controls live as long as the page: opening the sub-tab again starts from
//! the defaults, while the answers of the session stay cached. A render of the
//! old page rebuilds every card and so builds every image source anew from the
//! catalog of that moment; the page keeps that catalog until its next render
//! (a control changes, data arrives), so a catalog that arrives late never moves
//! the source of a card that is on the page.
//!
//! [`collection_state`]: super::collection_state

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::i18n::Lang;
use companion_core::profile_collection::view::{
    Card, ChampChip, ChampFilter, ContentView, Env, Inputs, PageView, PlainCard, RailView,
    SkinCard, ToggleButton,
};
use companion_core::profile_collection::{
    collation_names, lightbox_view, page_view, Category, Collator, Grouping,
};
use companion_core::sequence::LoadSequence;
use dioxus::dioxus_core::spawn_forever;
use dioxus::prelude::*;

use crate::champs::name_order::{run_name_order, sorted_by_webview};
use crate::i18n_ctx;
use crate::image::{sleep_ms, FallbackImg};
use crate::profile::collection_state::{run_fetch, run_ward, Fetch, Phase};
use crate::profile::lightbox::OpenLightbox;
use crate::profile::{host_of, AssetsMemo};
use crate::remount::Remount;
use crate::state::AppState;
use crate::state_card::StateCard;

/// The pause after the last keystroke before the search applies
/// (`setTimeout(…, 150)` of the old input handler).
const SEARCH_DEBOUNCE_MS: u64 = 150;

/// Starts one request of the page as a task of its own: the chain outlives the
/// component that started it, and the state decides who still gets the answer.
fn spawn_fetch(app: &AppState, page: u64, fetch: Fetch) {
    let host = host_of(app);
    spawn_forever(async move {
        run_fetch(&host, host.app.profile.backend.as_ref(), page, fetch).await;
    });
}

/// The emblem request of one ward card.
fn spawn_ward(app: &AppState, request: u64, ward_id: i64) {
    let host = host_of(app);
    spawn_forever(async move {
        run_ward(&host, host.app.profile.backend.as_ref(), request, ward_id).await;
    });
}

/// The champion catalog as it is now: the sources of what the next render
/// builds.
fn fresh_assets(live: AssetsMemo) -> Rc<Assets> {
    Rc::clone(&live.peek().0)
}

/// `.col-page`: the sub-tab. A new component per opening of the sub-tab
/// (`collectionView(puuid)` builds a new page each time).
#[component]
pub fn CollectionTab(puuid: Option<String>, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let live = use_context::<AssetsMemo>();
    // The page number belongs to this component: its leaving ends the page.
    let page = use_hook({
        let app = app.clone();
        move || {
            let mut collection = app.profile.collection;
            let (page, fetch) = collection
                .write()
                .begin_page(puuid.as_deref(), fresh_assets(live));
            if let Some(fetch) = fetch {
                spawn_fetch(&app, page, fetch);
            }
            page
        }
    });
    use_drop({
        let app = app.clone();
        move || {
            let mut collection = app.profile.collection;
            collection.write().end_page(page);
        }
    });
    rsx! { CollectionPage { page, lang } }
}

/// The page as the state holds it.
#[component]
pub(super) fn CollectionPage(page: u64, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();

    // The names the page compares, sorted once by the WebView's own collation
    // (the champion lists of the old UI call `localeCompare` without a
    // locale); the table is asked for again only when the names change.
    let names = use_memo({
        let app = app.clone();
        move || {
            let state = app.profile.collection.read();
            match state.page().filter(|open| open.id == page) {
                Some(open) => match &open.phase {
                    Phase::Ready(data) => collation_names(
                        data,
                        open.catalog.as_deref().map(Vec::as_slice),
                        &open.assets,
                        &open.picker_assets,
                    ),
                    _ => Vec::new(),
                },
                None => Vec::new(),
            }
        }
    });
    use_effect({
        let app = app.clone();
        move || {
            let names = names();
            let mut ranks = app.profile.name_ranks;
            let seq = ranks.write().request(&names);
            if names.is_empty() {
                return;
            }
            spawn(async move {
                run_name_order(&ranks, seq, sorted_by_webview(&names)).await;
            });
        }
    });

    let open = app
        .profile
        .collection
        .read()
        .page()
        .filter(|open| open.id == page)
        .cloned();
    let Some(open) = open else {
        return rsx! {};
    };
    let view = match &open.phase {
        Phase::Ready(data) => {
            let ranks = app.profile.name_ranks.read();
            let names = names();
            let collator = Collator::for_names(Some(&ranks), names.iter().map(String::as_str));
            let tr = |key: &str| i18n_ctx::tr(lang, key).into_owned();
            let env = Env {
                assets: &open.assets,
                picker_assets: &open.picker_assets,
                collator: &collator,
                t: &tr,
            };
            let inputs = Inputs {
                data,
                catalog: open.catalog.as_deref().map(Vec::as_slice),
            };
            Some(page_view(&inputs, &open.view, &env))
        }
        _ => None,
    };
    let epoch = open.build;
    let (topbar, rail, content) = match view {
        Some(PageView {
            categories,
            groupings,
            rail,
            content,
        }) => (Some((categories, groupings)), Some(rail), Some(content)),
        None => (None, None, None),
    };
    rsx! {
        section { class: "col-page", aria_label: t("profile.tabs.collection"),
            div { class: "col-topbar",
                if let Some((categories, groupings)) = topbar {
                    TopBar { page, categories, groupings, lang }
                }
            }
            div { class: "col-body",
                aside { class: "col-rail", aria_label: t("profile.col.railAria"),
                    if let Some(rail) = rail {
                        Rail {
                            page,
                            rail,
                            search_epoch: open.search_epoch,
                            picker_epoch: open.picker_build,
                            lang,
                        }
                    }
                }
                div { class: "col-content",
                    match (&open.phase, content) {
                        (Phase::Loading, _) => rsx! {
                            StateCard {
                                kind: "loading".to_owned(),
                                title_key: "profile.tabs.collection".to_owned(),
                                body_key: Some("profile.collection.loading".to_owned()),
                                lang,
                            }
                        },
                        (Phase::Unavailable, _) => rsx! {
                            StateCard {
                                kind: "unavailable".to_owned(),
                                title_key: "profile.tabs.collection".to_owned(),
                                body_key: Some("profile.collection.unavailable".to_owned()),
                                lang,
                            }
                        },
                        (Phase::Empty, _) => rsx! {
                            StateCard {
                                kind: "nodata".to_owned(),
                                title_key: "profile.tabs.collection".to_owned(),
                                body_key: Some("profile.collection.empty".to_owned()),
                                lang,
                            }
                        },
                        (Phase::Ready(_), Some(content)) => rsx! { Content { page, epoch, content, lang } },
                        (Phase::Ready(_), None) => rsx! {},
                    }
                }
            }
        }
    }
}

/// One `.col-seg` group of `renderTopbar`: its buttons report their index
/// through `on_select`.
#[component]
fn SegmentRow(
    class: &'static str,
    aria: String,
    buttons: Vec<ToggleButton>,
    on_select: Callback<usize>,
) -> Element {
    rsx! {
        div { class: "{class}", role: "group", aria_label: "{aria}",
            for (index, button) in buttons.iter().enumerate() {
                button {
                    key: "{button.key}",
                    "type": "button",
                    "data-i18n": "{button.key}",
                    aria_pressed: if button.pressed { "true" } else { "false" },
                    onclick: move |_| on_select.call(index),
                    "{button.text}"
                }
            }
        }
    }
}

/// `renderTopbar`: the category and, for skins, the grouping.
#[component]
fn TopBar(
    page: u64,
    categories: Vec<ToggleButton>,
    groupings: Option<Vec<ToggleButton>>,
    lang: Lang,
) -> Element {
    let app = use_context::<AppState>();
    let live = use_context::<AssetsMemo>();
    let on_category = {
        let app = app.clone();
        Callback::new(move |index| {
            let mut collection = app.profile.collection;
            collection
                .write()
                .set_category(page, Category::ALL[index], fresh_assets(live));
        })
    };
    let on_grouping = {
        let app = app.clone();
        Callback::new(move |index| {
            let mut collection = app.profile.collection;
            collection
                .write()
                .set_grouping(page, Grouping::ALL[index], fresh_assets(live));
        })
    };
    rsx! {
        SegmentRow {
            class: "col-seg",
            aria: i18n_ctx::tr(lang, "profile.col.catAria").into_owned(),
            buttons: categories,
            on_select: on_category,
        }
        if let Some(groupings) = groupings {
            SegmentRow {
                class: "col-seg right",
                aria: i18n_ctx::tr(lang, "profile.col.groupAria").into_owned(),
                buttons: groupings,
                on_select: on_grouping,
            }
        }
    }
}

/// `renderRail`: the counts, the rarity grid, the search and the champion
/// picker.
#[component]
fn Rail(page: u64, rail: RailView, search_epoch: u64, picker_epoch: u64, lang: Lang) -> Element {
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    rsx! {
        div { class: "col-sum",
            for (index, sum) in rail.sum.iter().enumerate() {
                div { key: "{index}",
                    div { class: "col-sum-label", "{sum.label}" }
                    div { class: "col-sum-val",
                        "{sum.value}"
                        if let Some(unit) = sum.unit.clone() {
                            small { "{unit}" }
                        }
                    }
                }
            }
        }
        if let Some(cells) = rail.rarity.clone() {
            // The real distribution of the owned skins: unfiltered on purpose,
            // a fixed figure for the rail rather than a search result.
            div { class: "col-rarity-grid", role: "list", aria_label: t("profile.col.rarityAria"),
                for cell in cells {
                    div {
                        key: "{cell.rarity.class()}",
                        class: if cell.count > 0 { "col-rarity-cell r-{cell.rarity.class()}" } else { "col-rarity-cell r-{cell.rarity.class()} zero" },
                        role: "listitem",
                        span { class: "col-gem", aria_hidden: "true" }
                        b { "{cell.count}" }
                        span { "{cell.label}" }
                    }
                }
            }
        }
        // The reset builds the input anew, so it shows the empty text.
        Remount { epoch: search_epoch,
            SearchBox {
                page,
                placeholder: rail.search_placeholder.clone(),
                lang,
            }
        }
        if let Some(chips) = rail.champs.clone() {
            div { class: "col-rail-label", {t("profile.col.champLabel")} }
            div { class: "col-champ-grid", role: "group", aria_label: t("profile.col.champAria"),
                for (index, chip) in chips.into_iter().enumerate() {
                    ChampChipView { key: "{picker_epoch}-{index}", page, chip }
                }
            }
        }
    }
}

/// `.col-search`: the debounced search. The input keeps what is typed: it has
/// no `value` of its own, because the renderer sets a bound value again on
/// every render and would overwrite what was typed since the debounce started.
/// An input is only ever built empty — the page starts without a search, and the
/// reset of the empty state builds the input anew.
#[component]
fn SearchBox(page: u64, placeholder: String, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let live = use_context::<AssetsMemo>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    // Each keystroke starts a new debounce; only the last one applies.
    let ticks = use_hook(|| Rc::new(RefCell::new(LoadSequence::default())));
    rsx! {
        input {
            class: "col-search",
            r#type: "text",
            autocomplete: "off",
            spellcheck: "false",
            placeholder: "{placeholder}",
            aria_label: t("profile.col.search.generic"),
            oninput: move |event| {
                let text = event.value();
                let tick = ticks.borrow_mut().begin();
                let (app, ticks) = (app.clone(), ticks.clone());
                spawn(async move {
                    sleep_ms(SEARCH_DEBOUNCE_MS).await;
                    if ticks.borrow().is_current(tick) {
                        let mut collection = app.profile.collection;
                        collection.write().set_query(page, text, fresh_assets(live));
                    }
                });
            },
        }
    }
}

/// One chip of the champion picker.
#[component]
fn ChampChipView(page: u64, chip: ChampChip) -> Element {
    let app = use_context::<AppState>();
    let live = use_context::<AssetsMemo>();
    let target = chip.target;
    let all = target == ChampFilter::All;
    rsx! {
        button {
            class: if chip.dim { "col-champ dim" } else { "col-champ" },
            "type": "button",
            title: "{chip.title}",
            aria_pressed: if chip.pressed { "true" } else { "false" },
            onclick: move |_| {
                let champion = match target {
                    ChampFilter::All => None,
                    ChampFilter::One(id) => Some(id),
                };
                let mut collection = app.profile.collection;
                collection.write().pick_champion(page, champion, fresh_assets(live));
            },
            if all {
                span { class: "all", aria_hidden: "true", "\u{2733}" }
            } else {
                FallbackImg { class: String::new(), title: String::new(), primary: chip.icon.clone(), loading: Some("lazy".to_owned()) }
            }
            span { "{chip.text}" }
        }
    }
}

/// `renderContent`: the header and the groups, the loading card of the catalog
/// or the empty state.
#[component]
fn Content(page: u64, epoch: u64, content: ContentView, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let live = use_context::<AssetsMemo>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let reset = use_callback({
        let app = app.clone();
        move |()| {
            let mut collection = app.profile.collection;
            collection.write().reset_search(page, fresh_assets(live));
        }
    });
    rsx! {
        div { class: "col-content-head",
            span { class: "cat", "{content.category_label}" }
            span { class: "hits", "{content.hits}" }
            if let Some(pressed) = content.show_all {
                // The "show all skins" switch sits in the header, for skins only.
                button {
                    class: "col-switch",
                    "type": "button",
                    aria_pressed: if pressed { "true" } else { "false" },
                    onclick: {
                        let app = app.clone();
                        move |_| {
                            let mut collection = app.profile.collection;
                            let fetch = collection.write().toggle_show_all(page, fresh_assets(live));
                            if let Some(fetch) = fetch {
                                spawn_fetch(&app, page, fetch);
                            }
                        }
                    },
                    {t("profile.col.showAll")}
                    i { aria_hidden: "true" }
                }
            }
        }
        if content.catalog_card {
            StateCard {
                kind: "loading".to_owned(),
                title_key: "profile.tabs.collection".to_owned(),
                body_key: Some("profile.col.catalogLoading".to_owned()),
                lang,
            }
        }
        if content.empty {
            StateCard {
                kind: "nodata".to_owned(),
                title_key: "profile.tabs.collection".to_owned(),
                body_key: Some("profile.collection.empty".to_owned()),
                action_label_key: Some("profile.col.resetSearch".to_owned()),
                on_action: Some(Callback::new(move |()| reset.call(()))),
                extra_class: Some("profile-state".to_owned()),
                lang,
            }
        }
        for (group_index, group) in content.groups.iter().enumerate() {
            section { key: "{group_index}", class: "col-group", aria_label: "{group.title}",
                div { class: "col-group-head",
                    h3 { class: "col-group-title", "{group.title}" }
                    span { class: "col-group-count", "{group.count}" }
                }
                div { class: "{group.grid_class}",
                    for (card_index, card) in group.cards.iter().enumerate() {
                        match card {
                            Card::Skin(skin) => rsx! {
                                SkinCardView { key: "{epoch}-{group_index}-{card_index}", card: skin.clone(), lang }
                            },
                            Card::Plain(plain) => rsx! {
                                PlainCardView { key: "{epoch}-{group_index}-{card_index}", card: plain.clone() }
                            },
                        }
                    }
                }
            }
        }
    }
}

/// `skinCard`: the splash, the chroma badge, the name and the tier, and the
/// preview button that opens the lightbox.
#[component]
fn SkinCardView(card: SkinCard, lang: Lang) -> Element {
    let app = use_context::<AppState>();
    let live = use_context::<AssetsMemo>();
    let t = move |key: &str| i18n_ctx::tr(lang, key).into_owned();
    let trigger = card.skin_id.map(|id| id.to_string()).unwrap_or_default();
    let lightbox_skin = card.lightbox.clone();
    rsx! {
        article {
            class: if card.owned { "col-card r-{card.rarity.class()}" } else { "col-card r-{card.rarity.class()} not-owned" },
            div { class: "col-art",
                if let Some(splash) = card.splash.clone() {
                    FallbackImg { class: String::new(), title: card.alt.clone(), primary: splash, loading: Some("lazy".to_owned()) }
                }
                if let Some(badge) = card.chromas.clone() {
                    span { class: "col-badge", title: "{badge.title}", "{badge.text}" }
                }
                div { class: "col-cap",
                    div { class: "col-name", title: card.name_title.clone(), "{card.name}" }
                    div { class: "col-sub",
                        span { class: "col-gem", aria_hidden: "true" }
                        span { "{card.sub}" }
                    }
                }
            }
            button {
                class: "col-preview",
                "type": "button",
                aria_label: "{card.preview_aria}",
                "data-skin-id": "{trigger}",
                onclick: {
                    let trigger = trigger.clone();
                    move |_| {
                        // The splash source is built now, from the catalog of this
                        // moment, like the old lightbox does when it opens.
                        let assets = fresh_assets(live);
                        let tr = |key: &str| i18n_ctx::tr(lang, key).into_owned();
                        let view = lightbox_view(&lightbox_skin, &assets, &tr);
                        let mut open = app.profile.lightbox;
                        open.set(Some(OpenLightbox { view, trigger: trigger.clone() }));
                    }
                },
                em { "\u{25b6}" }
                {t("profile.col.preview")}
            }
        }
    }
}

/// `plainCard`: an icon, ward or emote.
#[component]
fn PlainCardView(card: PlainCard) -> Element {
    rsx! {
        article { class: "col-card", title: card.title.clone(),
            div { class: "{card.art_class}",
                // The emblem of a ward without an image path is fetched; it
                // joins the monogram, in front of it, when it arrives. The card is
                // built anew by every render of the content (its key carries the
                // epoch), and so asks anew.
                if let Some(ward_id) = card.hydrate {
                    WardEmblem { ward_id }
                }
                if let Some(img) = card.img.clone() {
                    FallbackImg { class: String::new(), title: card.alt.clone(), primary: img, loading: Some("lazy".to_owned()) }
                }
                if let Some(mono) = card.mono.clone() {
                    span { class: "col-mono", aria_hidden: "true", "{mono}" }
                }
                if card.name.is_some() || card.sub.is_some() {
                    div { class: "col-cap",
                        if let Some(name) = card.name.clone() {
                            div { class: "col-name", title: "{name}", "{name}" }
                        }
                        if let Some(sub) = card.sub.clone() {
                            div { class: "col-sub", span { "{sub}" } }
                        }
                    }
                }
            }
        }
    }
}

/// The emblem of one ward card (`hydrateWardImage`): the card is the host of
/// the request, and an answer for a card that is gone is dropped.
#[component]
fn WardEmblem(ward_id: i64) -> Element {
    let app = use_context::<AppState>();
    let request = use_hook({
        let app = app.clone();
        move || {
            let mut wards = app.profile.wards;
            let request = wards.write().begin();
            spawn_ward(&app, request, ward_id);
            request
        }
    });
    use_drop({
        let app = app.clone();
        move || {
            let mut wards = app.profile.wards;
            wards.write().end(request);
        }
    });
    let image = app.profile.wards.read().image(request).map(str::to_owned);
    rsx! {
        if let Some(uri) = image {
            FallbackImg { class: String::new(), title: String::new(), primary: uri }
        }
    }
}
