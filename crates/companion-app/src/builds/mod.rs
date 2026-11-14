//! The Builds tab: `#tab-builds` of ui/index.html. Several builds per
//! champion, the item search and quick pick, drag-and-drop ordering, the gold
//! total, text and item-set import, `Active in Live & overlay` and the pro
//! builds card.
//!
//! Every decision lives in `companion_core::builds_model` (the mutations on
//! `builds_v2`, the row and chip models, the quick pick cache, the pro load
//! chain); the components render those models and turn events into
//! [`BuildAction`]s. The document is read and written through the data
//! layer's `builds_v2` bridge, so the stored bytes stay readable for the old
//! UI and the overlays.

use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::build::BuildData;
use companion_core::builds_model::{
    apply, filter_champions, item_db_from_catalog_at, BuildAction, BuildList, ProLoad, QuickPick,
    QuickPickContext,
};
use companion_core::i18n::Lang;
use companion_core::items::{ItemContext, ItemDb, ItemMode};
use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::Mode;
use companion_ipc::payloads::ProBuildsResponse;
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use serde_json::Value;

use crate::data::builds as store_builds;
use crate::data::champion::ChampionPick;
use crate::data::static_data::{CatalogState, StaticDataState};
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::state::AppState;

pub mod escape;
pub mod import_export;
pub mod list;
pub mod probuilds_card;
pub mod search;

#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod lane_tests;

use import_export::ImportBox;
use list::{BuildChips, BuildOrder, TagRow};
use probuilds_card::ProBuildsCard;
use search::ItemSearch;

/// A catalog shared between components. Equality is identity: the catalogs
/// are rebuilt only when a load finishes, and comparing thousands of rows on
/// every render would cost more than the re-render it saves.
#[derive(Debug)]
pub struct Shared<T>(pub Rc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What a quick pick request needs besides its key: the champion's slug.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickRequest {
    pub context: QuickPickContext,
    pub slug: String,
}

/// The state every part of the tab reads. Signals and memos are handles, so
/// the struct clones cheaply into event handlers.
#[derive(Clone)]
pub struct BuildsCtx {
    pub state: AppState,
    /// The champion whose builds are edited (`uiScope`).
    pub scope: Signal<Option<ChampionPick>>,
    /// The item table with the shop rules, once both catalogs are loaded.
    pub db: Memo<Option<Shared<ItemDb>>>,
    /// The URL builders over the loaded catalogs.
    pub assets: Memo<Shared<Assets>>,
    /// The stored builds document.
    pub data: Memo<BuildData>,
    /// Whether the mode is Summoner's Rift (the pro card exists only there).
    pub rift: Memo<bool>,
    /// The quick pick's request for the current page, once it can be asked.
    pub quick_request: Memo<Option<QuickRequest>>,
    pub quick: Signal<QuickPick>,
    pub pro: Signal<ProLoad<ProBuildsResponse>>,
    /// The pro list shows all rows, not just the first six.
    pub pro_expanded: Signal<bool>,
    /// The pro row whose detail is open (an accordion: at most one).
    pub pro_open: Signal<Option<usize>>,
    /// The time of day, asked at every render of the pro card.
    pub clock: Clock,
}

/// A source of epoch milliseconds; tests move it by hand.
pub type Clock = Rc<dyn Fn() -> u64>;

impl BuildsCtx {
    pub fn lang(&self) -> Lang {
        self.state.lang()
    }

    pub fn champion_id(&self) -> Option<i64> {
        self.scope.read().as_ref().map(|pick| pick.id)
    }

    /// The builds of the edited champion; empty without one.
    pub fn list(&self) -> BuildList {
        match self.champion_id() {
            Some(champion) => BuildList::of(&self.data.read(), champion),
            None => BuildList::of(&self.data.read(), 0),
        }
    }

    /// `buildsDataContext`: the mode and champion the item rules judge in.
    pub fn item_context(&self) -> ItemContext {
        item_context_of(
            self.state.mode(),
            item_version(self.db.read().as_ref().map(|db| &*db.0)),
            self.champion_id(),
        )
    }

    /// Applies one action to the stored document and saves it when it
    /// changed. Refused actions save nothing.
    pub fn dispatch(&self, action: BuildAction) {
        self.state.with_store(|store| {
            let Ok(before) = serde_json::from_value::<BuildData>(store_builds::get_builds(store))
            else {
                return;
            };
            let after = apply(before.clone(), action);
            if after != before {
                if let Ok(value) = serde_json::to_value(&after) {
                    store_builds::save_builds(store, &value);
                }
            }
        });
    }
}

/// The rule context of a mode and champion, pinned to the item snapshot
/// (`buildsDataContext` of ui/main.js).
pub fn item_context_of(
    mode: Mode,
    asset_version: Option<String>,
    champion_id: Option<i64>,
) -> ItemContext {
    ItemContext {
        mode: match mode {
            Mode::Rift => ItemMode::Rift,
            Mode::Aram => ItemMode::Aram,
            Mode::Mayhem => ItemMode::Mayhem,
            Mode::Arena => ItemMode::Arena,
        },
        map_id: None,
        asset_version,
        mode_variant: None,
        champion_id,
    }
}

/// The snapshot version the item rows were published for, which pins the
/// asset version of the item context (`LolData.itemVersion`).
pub fn item_version(db: Option<&ItemDb>) -> Option<String> {
    db?.items()
        .values()
        .next()
        .map(|item| item.asset_version.clone())
        .filter(|version| !version.is_empty())
}

const EMPTY_DOCUMENT: &str =
    r#"{"default":{"builds":[{"name":"Standard","items":[],"off":[]}],"active":0},"perChamp":{}}"#;

/// The item table with the shop rules, once both catalogs are loaded
/// (`LolData.items`). Every reader keeps its own memo over the shared
/// catalogs.
pub fn use_item_db(state: &AppState) -> Memo<Option<Shared<ItemDb>>> {
    let catalogs = state.data.static_data.state;
    use_memo(move || item_db_of(&catalogs.read()).map(|db| Shared(Rc::new(db))))
}

/// The item table the rules of the tab read, from the catalogs in use: the
/// rows with the champion slugs, the newest patch (`LolData.version`, the
/// manifest's, which the meta of a predecessor patch does not name) and the
/// patch of the table in use (`LolData.itemVersion`), so a historic row the
/// newest table lacks is never sold.
pub fn item_db_of(loaded: &StaticDataState) -> Option<ItemDb> {
    let CatalogState::Ready(meta) = &loaded.meta else {
        return None;
    };
    let slugs = meta
        .champions
        .iter()
        .map(|(id, champ)| (*id, champ.slug.clone()))
        .collect();
    let latest = loaded
        .latest_patch()
        .unwrap_or_else(|| meta.version.clone());
    item_db_from_catalog_at(
        loaded.item_rows.as_ref()?,
        &latest,
        loaded.item_version(),
        slugs,
    )
    .ok()
}

/// Builds the tab's state, on the wall clock.
fn use_builds_ctx(state: &AppState) -> BuildsCtx {
    use_builds_ctx_with_clock(state, Rc::new(wall_clock_ms))
}

/// Builds the tab's state over an explicit clock, so a test can move the time
/// between two renders of the pro card.
pub fn use_builds_ctx_with_clock(state: &AppState, clock: Clock) -> BuildsCtx {
    let current = state.data.champion.current;
    let mut scope = use_signal(move || current.peek().clone());
    // A pick made elsewhere (champions tab, champ select, the start restore)
    // moves the edited champion, like `selectChampion` sets `uiScope`.
    use_effect(move || {
        if let Some(pick) = current.read().clone() {
            scope.set(Some(pick));
        }
    });

    let catalogs = state.data.static_data.state;
    let db = use_item_db(state);
    let assets = use_memo(move || Shared(Rc::new(catalogs.read().assets())));

    let reader = state.clone();
    let data = use_memo(move || {
        serde_json::from_value::<BuildData>(store_builds::current(&reader))
            .unwrap_or_else(|_| serde_json::from_str(EMPTY_DOCUMENT).expect("the empty document"))
    });
    let mode_reader = state.clone();
    let rift = use_memo(move || mode_reader.mode() == Mode::Rift);

    let request_state = state.clone();
    let quick_request = use_memo(move || {
        let champion = scope.read().as_ref().map(|pick| pick.id)?;
        let loaded = catalogs.read();
        let CatalogState::Ready(meta) = &loaded.meta else {
            return None;
        };
        let slug = meta.champions.get(&champion)?.slug.clone();
        let version = item_version(db.read().as_ref().map(|db| &*db.0))?;
        let prefs = request_state.prefs();
        let prefs = prefs.read();
        let region = prefs
            .get(PrefKeys::REC_REGION_V1)
            .filter(|region| !region.is_empty())
            .unwrap_or("GLOBAL");
        let tier = prefs
            .get(PrefKeys::REC_TIER_V1)
            .filter(|tier| !tier.is_empty())
            .unwrap_or("emerald");
        // The lane is the one the champions tab chose (`recPos`), like
        // `browseDataContext` reads it; a change there asks again.
        let lane = request_state.data.champs.rec_pos.read().clone();
        let context = QuickPickContext::browse(
            Some(champion),
            request_state.mode().as_str(),
            &lane,
            region,
            tier,
            Some(&version),
        );
        Some(QuickRequest { context, slug })
    });

    let own_open = use_signal(|| None);
    let pro_open = try_consume_context::<ProRowOpen>().map_or(own_open, |shared| shared.0);

    BuildsCtx {
        state: state.clone(),
        scope,
        db,
        assets,
        data,
        rift,
        quick_request,
        quick: use_signal(QuickPick::default),
        pro: use_signal(ProLoad::default),
        pro_expanded: use_signal(|| false),
        pro_open,
        clock,
    }
}

/// The open pro row, shared through the context so the shell's key handlers
/// (see `escape::close_open_row_on_escape`) and the Escape bridge reach it
/// from anywhere.
#[derive(Clone, Copy)]
pub struct ProRowOpen(pub Signal<Option<usize>>);

/// Creates the shared open-row signal and provides it to the tree. The shell
/// calls this once; a tab rendered without a shell (the SSR tests) falls back
/// to a signal of its own.
pub fn provide_pro_row_open() -> Signal<Option<usize>> {
    let open = use_signal(|| None);
    use_context_provider(|| ProRowOpen(open));
    open
}

/// `prompt()` through the page, like the old handlers: `None` when the user
/// cancels or the page has no prompt.
pub(crate) async fn prompt(message: &str, default: &str) -> Option<String> {
    let script = format!(
        "return window.prompt({}, {});",
        Value::String(message.to_owned()),
        Value::String(default.to_owned())
    );
    match dioxus::document::eval(&script).await {
        Ok(Value::String(answer)) => Some(answer),
        _ => None,
    }
}

/// The wall clock in epoch milliseconds, read synchronously so a render can
/// ask for the time it is rendered at. The page's `Date.now()` in the web
/// build; the desktop webview runs on the same machine clock as the process.
#[cfg(target_arch = "wasm32")]
pub fn wall_clock_ms() -> u64 {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = Date, js_name = now)]
        fn date_now() -> f64;
    }
    date_now() as u64
}

/// The wall clock in epoch milliseconds (see the web build's twin).
#[cfg(not(target_arch = "wasm32"))]
pub fn wall_clock_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// `Date.now()` of the page: the core owns no clock.
pub(crate) async fn now_ms() -> u64 {
    match dioxus::document::eval("return Date.now();").await {
        Ok(Value::Number(now)) => now.as_f64().unwrap_or(0.0) as u64,
        _ => 0,
    }
}

/// `showDashboardToast(key, false)`: fills the shell's `#dashboard-toast` hull
/// and hides it again after five seconds.
pub(crate) fn show_toast(lang: Lang, key: &'static str) {
    let text = i18n_ctx::tr(lang, key).into_owned();
    let script = format!(
        r#"(() => {{
    const host = document.getElementById("dashboard-toast");
    if (!host) return;
    clearTimeout(window.__dashboardToastTimer);
    host.textContent = "";
    const message = document.createElement("span");
    message.className = "dashboard-toast-msg";
    message.dataset.i18n = {key};
    message.textContent = {text};
    host.appendChild(message);
    host.hidden = false;
    window.__dashboardToastTimer = setTimeout(() => {{ host.hidden = true; }}, 5000);
}})();"#,
        key = Value::String(key.to_owned()),
        text = Value::String(text),
    );
    spawn_forever(async move {
        let _ = dioxus::document::eval(&script).await;
    });
}

/// Moves the keyboard focus to an element of the page.
pub(crate) fn focus_element(id: &'static str) {
    spawn_forever(async move {
        let _ = dioxus::document::eval(&format!(
            "document.getElementById({})?.focus();",
            Value::String(id.to_owned())
        ))
        .await;
    });
}

#[component]
pub fn BuildsTab() -> Element {
    let state = use_context::<AppState>();
    let ctx = use_builds_ctx(&state);
    use_context_provider(|| ctx.clone());
    search::use_quick_pick_loader(&ctx);
    probuilds_card::use_pro_loader(&ctx);

    let lang = ctx.lang();
    let has_champ = ctx.scope.read().is_some();
    rsx! {
        BuildsHead {}
        div {
            id: "build-empty",
            class: "state-card state-card--needs-context",
            role: "status",
            hidden: has_champ,
            span { class: "state-card-label", "data-i18n": "state.needsContext", {i18n_ctx::tr(lang, "state.needsContext").as_ref()} }
            p { class: "state-card-body", "data-i18n": "builds.empty", {i18n_ctx::tr(lang, "builds.empty").as_ref()} }
        }
        // Two columns: the numbered build order with the total on the left,
        // item search, quick pick and the pro builds on the right.
        div { id: "build-manager", class: "builds-split", hidden: !has_champ,
            section { class: "card builds-order-card",
                h2 { span { "data-i18n": "builds.orderTitle", {i18n_ctx::tr(lang, "builds.orderTitle").as_ref()} } }
                TagRow {}
                BuildOrder {}
                ImportBox {}
            }
            div { class: "builds-side",
                ItemSearch {}
                ProBuildsCard {}
            }
        }
    }
}

/// The header row: champion pill, search, chips and the actions.
#[component]
fn BuildsHead() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let lang = ctx.lang();
    let scope = ctx.scope.read().clone();
    let list = ctx.list();
    let champion_name = scope.as_ref().map(|pick| pick.name.clone());
    let icon = scope
        .as_ref()
        .and_then(|pick| ctx.assets.read().0.champ_icon_url(pick.id));
    let favorite_is_active = scope.is_some() && list.active_build().is_some_and(|build| build.fav);
    let origin = list
        .active_build()
        .and_then(companion_core::builds_model::origin_key)
        .filter(|_| scope.is_some());

    let new_ctx = ctx.clone();
    let rename_ctx = ctx.clone();
    let live_ctx = ctx.clone();
    let delete_ctx = ctx.clone();
    rsx! {
        div { class: "builds-head card",
            span { id: "build-champ-pill", class: "build-champ-pill", hidden: scope.is_none(),
                FallbackImg { id: Some("build-champ-pill-icon".to_owned()), class: String::new(), title: String::new(), primary: icon.clone() }
                strong { id: "build-champ-pill-name", {champion_name.clone().unwrap_or_default()} }
            }
            ChampionSearch {}
            BuildChips {}
            // Active-build marker: sets the active build as favorite (live and
            // overlay use it). Setting only; to unset, use the chip star.
            button {
                "type": "button",
                id: "build-set-live",
                class: if favorite_is_active { "build-live-btn is-active" } else { "build-live-btn" },
                hidden: scope.is_none(),
                "data-i18n": "builds.setLive",
                onclick: move |_| {
                    if let Some(champion) = live_ctx.champion_id() {
                        live_ctx.dispatch(BuildAction::SetLive { champion });
                    }
                },
                {i18n_ctx::tr(lang, "builds.setLive").as_ref()}
            }
            div { class: "build-bar-actions",
                span { id: "build-source", class: "tag", {champion_name.unwrap_or_else(|| "\u{2013}".to_owned())} }
                span { id: "build-origin", class: "tag origin", hidden: origin.is_none(),
                    {origin.map(|key| i18n_ctx::tr(lang, key).into_owned()).unwrap_or_default()}
                }
                button {
                    class: "mini",
                    id: "build-new",
                    "data-i18n": "builds.new",
                    onclick: move |_| {
                        let ctx = new_ctx.clone();
                        spawn(async move {
                            let Some(champion) = ctx.champion_id() else { return };
                            let proposed = companion_core::builds_model::default_new_name(&ctx.data.read(), champion);
                            let message = i18n_ctx::tr(ctx.lang(), "builds.newPrompt").into_owned();
                            let Some(name) = prompt(&message, &proposed).await else { return };
                            ctx.dispatch(BuildAction::New { champion, name });
                        });
                    },
                    {i18n_ctx::tr(lang, "builds.new").as_ref()}
                }
                button {
                    class: "mini",
                    id: "build-rename",
                    "data-i18n": "builds.rename",
                    onclick: move |_| {
                        let ctx = rename_ctx.clone();
                        spawn(async move {
                            let Some(champion) = ctx.champion_id() else { return };
                            let current = ctx.list().active_build().map(|build| build.name.clone());
                            let Some(current) = current else { return };
                            let message = i18n_ctx::tr(ctx.lang(), "builds.renamePrompt").into_owned();
                            let Some(name) = prompt(&message, &current).await else { return };
                            ctx.dispatch(BuildAction::Rename { champion, name });
                        });
                    },
                    {i18n_ctx::tr(lang, "builds.rename").as_ref()}
                }
                button {
                    class: "mini danger",
                    id: "build-delete",
                    "data-i18n": "builds.delete",
                    onclick: move |_| {
                        if let Some(champion) = delete_ctx.champion_id() {
                            delete_ctx.dispatch(BuildAction::Delete { champion });
                        }
                    },
                    {i18n_ctx::tr(lang, "builds.delete").as_ref()}
                }
            }
        }
    }
}

/// The champion search of the header: a combobox with a filtered suggestion
/// list (icon and name), usable by keyboard. Picking one sets the edited
/// champion; it does not touch the champions tab's selection, like the old
/// page.
#[component]
fn ChampionSearch() -> Element {
    let ctx = use_context::<BuildsCtx>();
    let lang = ctx.lang();
    let mut scope = ctx.scope;
    let mut text = use_signal(|| {
        scope
            .peek()
            .as_ref()
            .map(|pick| pick.name.clone())
            .unwrap_or_default()
    });
    let mut open = use_signal(|| false);
    let mut active = use_signal(|| 0usize);
    // The field mirrors the edited champion whenever it moves.
    use_effect(move || {
        if let Some(pick) = scope.read().clone() {
            text.set(pick.name);
        }
    });

    let hits = {
        let loaded = ctx.state.data.static_data.state.read();
        match &loaded.meta {
            CatalogState::Ready(meta) if *open.read() => {
                filter_champions(&meta.champions, &text.read(), 6)
            }
            _ => Vec::new(),
        }
    };
    let list_open = *open.read() && !hits.is_empty();
    let selected = (*active.read()).min(hits.len().saturating_sub(1));
    let descendant = list_open.then(|| format!("build-champ-ac-opt-{selected}"));
    let hit_count = hits.len();
    let key_hits = hits.clone();
    let placeholder = i18n_ctx::tr(lang, "builds.champSearch").into_owned();
    let change_ctx = ctx.clone();

    rsx! {
        div { class: "champ-search",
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
            input {
                id: "build-champ",
                "type": "text",
                autocomplete: "off",
                placeholder: "{placeholder}",
                "data-i18n-ph": "builds.champSearch",
                role: "combobox",
                "aria-autocomplete": "list",
                "aria-expanded": if list_open { "true" } else { "false" },
                "aria-controls": "build-champ-ac",
                "aria-activedescendant": descendant,
                value: "{text}",
                oninput: move |event| {
                    text.set(event.value());
                    open.set(true);
                    active.set(0);
                },
                onfocus: move |_| {
                    if !text.read().is_empty() {
                        open.set(true);
                        active.set(0);
                    }
                },
                // Options take the mousedown (see below), so a blur never
                // swallows a click on a suggestion: closing at once is safe.
                onblur: move |_| open.set(false),
                onchange: move |_| {
                    // A typed name without a dropdown pick (blur or Enter).
                    let found = {
                        let loaded = change_ctx.state.data.static_data.state.read();
                        match &loaded.meta {
                            CatalogState::Ready(meta) => {
                                companion_core::builds_model::champion_by_name(&meta.champions, &text.read())
                            }
                            _ => None,
                        }
                    };
                    let Some(found) = found else { return };
                    text.set(found.name.clone());
                    if scope.peek().as_ref().is_some_and(|pick| pick.id == found.id) {
                        return;
                    }
                    scope.set(Some(ChampionPick { id: found.id, name: found.name }));
                },
                onkeydown: move |event| {
                    if event.data().is_auto_repeating() {
                        return;
                    }
                    match event.key() {
                        Key::ArrowDown => {
                            event.prevent_default();
                            if !*open.read() {
                                open.set(true);
                                active.set(0);
                            } else if hit_count > 0 {
                                active.set((selected + 1) % hit_count);
                            }
                        }
                        Key::ArrowUp => {
                            if !*open.read() || hit_count == 0 {
                                return;
                            }
                            event.prevent_default();
                            active.set((selected + hit_count - 1) % hit_count);
                        }
                        Key::Enter => {
                            if list_open {
                                if let Some(hit) = key_hits.get(selected) {
                                    event.prevent_default();
                                    text.set(hit.name.clone());
                                    open.set(false);
                                    scope.set(Some(ChampionPick { id: hit.id, name: hit.name.clone() }));
                                }
                            }
                        }
                        Key::Escape if list_open => {
                            event.prevent_default();
                            open.set(false);
                        }
                        _ => {}
                    }
                },
            }
            div { id: "build-champ-ac", class: "champ-ac", role: "listbox", hidden: !list_open,
                for (index, hit) in hits.iter().enumerate() {
                    div {
                        key: "{hit.id}",
                        id: "build-champ-ac-opt-{index}",
                        class: if index == selected { "champ-ac-opt active" } else { "champ-ac-opt" },
                        role: "option",
                        "aria-selected": if index == selected { "true" } else { "false" },
                        // mousedown instead of click: the click must not
                        // trigger blur and close the list before the pick.
                        onmousedown: {
                            let pick = ChampionPick { id: hit.id, name: hit.name.clone() };
                            move |event| {
                                event.prevent_default();
                                text.set(pick.name.clone());
                                open.set(false);
                                scope.set(Some(pick.clone()));
                            }
                        },
                        FallbackImg {
                            class: "champ-ac-icon".to_owned(),
                            title: hit.name.clone(),
                            primary: ctx.assets.read().0.champ_icon_url(hit.id),
                        }
                        span { class: "champ-ac-name", "{hit.name}" }
                    }
                }
            }
        }
    }
}
