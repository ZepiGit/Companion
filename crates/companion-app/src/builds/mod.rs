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

use std::cell::RefCell;
use std::rc::Rc;

use companion_core::assets_url::Assets;
use companion_core::build::BuildData;
use companion_core::builds_model::{
    filter_champions, BuildAction, BuildList, ProLoad, QuickPick, QuickPickContext,
};
use companion_core::i18n::Lang;
use companion_core::items::{ItemContext, ItemDb, ItemMode};
use companion_core::prefs::keys as PrefKeys;
use companion_core::shell::Mode;
use companion_ipc::payloads::ProBuildsResponse;
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use serde_json::Value;

use crate::champs::picker::ChampSearchIcon;
use crate::data::builds as store_builds;
use crate::data::static_data::CatalogState;
use crate::data::Peek;
use crate::i18n_ctx;
use crate::image::FallbackImg;
use crate::state::AppState;
use companion_core::champs_model::{rec_region, rec_tier, ChampRef};

pub mod escape;
pub mod import_export;
pub mod list;
pub mod probuilds_card;
pub mod search;

#[cfg(test)]
pub(crate) mod image_tests;
#[cfg(test)]
mod lane_tests;
#[cfg(test)]
mod patch_tests;

/// The catalog of the builds tests: Diana at the given patch.
#[cfg(test)]
pub(crate) fn test_meta(version: &str) -> companion_core::assets_url::StaticMeta {
    companion_core::assets_url::StaticMeta {
        version: version.to_owned(),
        champions: std::collections::BTreeMap::from([(
            131,
            companion_core::assets_url::ChampionAsset {
                slug: "Diana".to_owned(),
                name: "Diana".to_owned(),
                title: String::new(),
                abilities: std::collections::BTreeMap::new(),
            },
        )]),
        runes: std::collections::BTreeMap::new(),
        spells: std::collections::BTreeMap::new(),
        rune_trees: None,
    }
}

/// The item rows of the fixture at the given patch, as the catalogs hold them.
#[cfg(test)]
pub(crate) fn test_item_rows(version: &str) -> Value {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../companion-core/tests/fixtures/items-16.18.1.json"
    ))
    .expect("the item fixture parses");
    let db = companion_core::items::ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        version,
        "en_US",
    )
    .expect("the fixture normalizes");
    serde_json::to_value(db.items()).expect("rows serialize")
}

/// Loads the test catalogs into `state` and picks Diana, the way the shell
/// mounts the builds tab (the seeding of the builds test pages).
#[cfg(test)]
pub(crate) fn seed_test_catalogs(state: &AppState, version: &str) {
    use companion_core::assets_url::parse_item_db;

    use crate::data::champion::SelectOptions;
    use crate::data::static_data::StaticDataState;

    let mut catalogs = state.data.static_data.state;
    let mut loaded = StaticDataState::default();
    let rows = test_item_rows(version);
    loaded.items = CatalogState::Ready(parse_item_db(&rows).expect("rows parse"));
    loaded.item_rows = Some(rows);
    loaded.meta = CatalogState::Ready(test_meta(version));
    catalogs.set(loaded);
    state
        .data
        .champion
        .select(state, 131, "Diana", SelectOptions::default());
}

/// Signals need a runtime; a rebuilt virtual DOM provides one. Dioxus
/// swallows a panic inside a component, so the outcome is carried out and
/// re-raised: a failing assertion must fail the test. Test scaffolding: the
/// overlay chain integration tests reach it through `test-support`.
#[cfg(any(test, feature = "test-support"))]
pub fn in_runtime(check: impl Fn() + Clone + 'static) {
    let outcome = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = outcome.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            *slot.borrow_mut() = Some(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                &check,
            )));
            rsx! {}
        },
        (),
    );
    dom.rebuild_in_place();
    let outcome = outcome.borrow_mut().take();
    match outcome {
        Some(Ok(())) => {}
        Some(Err(panic)) => std::panic::resume_unwind(panic),
        None => panic!("the check never ran"),
    }
}

use import_export::ImportBox;
use list::{BuildChips, BuildOrder, TagRow};
use probuilds_card::ProBuildsCard;
use search::ItemSearch;

/// A catalog or document shared between components. Equality is identity:
/// the shared values keep their `Rc` until what they are built from changed,
/// and comparing thousands of rows on every render would cost more than the
/// re-render it saves.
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

/// The last parse of the builds document, with the stored text it was read
/// from.
type ParsedBuilds = (store_builds::BuildsSource, Shared<BuildData>);
type ProRedraw = (Option<i64>, bool, u64, Lang, u64);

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
    pub scope: Signal<Option<ChampRef>>,
    /// The item table with the shop rules, once both catalogs are loaded.
    pub db: Memo<Option<Shared<ItemDb>>>,
    /// The URL builders over the loaded catalogs.
    pub assets: Memo<Shared<Assets>>,
    /// The stored builds document.
    pub data: Memo<Shared<BuildData>>,
    /// The selected mode (`mode_v1`), so a reader follows the mode and not
    /// every write of the store.
    pub mode: Memo<Mode>,
    /// Whether the mode is Summoner's Rift (the pro card exists only there).
    pub rift: Memo<bool>,
    /// The quick pick's request for the current page, once it can be asked.
    pub quick_request: Memo<Option<QuickRequest>>,
    pub quick: Signal<QuickPick>,
    import_text: Signal<String>,
    item_query: Signal<String>,
    pub pro: Signal<ProLoad<ProBuildsResponse>>,
    /// The pro list shows all rows, not just the first six.
    pub pro_expanded: Signal<bool>,
    /// The pro row whose detail is open (an accordion: at most one).
    pub pro_open: Signal<Option<usize>>,
    /// Counts the pro answers that rendered: each one is a new list.
    pub pro_gen: Signal<u64>,
    pro_redraw: Signal<Option<ProRedraw>>,
    champion_query: Signal<String>,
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
        BuildList::of(&self.data.read().0, self.champion_id().unwrap_or(0))
    }

    /// `buildsDataContext`: the mode and champion the item rules judge in.
    pub fn item_context(&self) -> ItemContext {
        item_context_of(
            *self.mode.read(),
            item_version(self.db.read().as_ref().map(|db| &*db.0)),
            self.champion_id(),
        )
    }

    /// Applies one action to the stored document and saves it when it
    /// changed. Refused actions save nothing.
    pub fn dispatch(&self, action: BuildAction) {
        store_builds::dispatch(&self.state, action);
    }
}

/// The rule context of a mode and champion, pinned to the item snapshot
/// (`buildsDataContext` of ui/main.js).
pub(crate) fn item_context_of(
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

/// The patch the item rules judge with, which pins the asset version of the
/// item context: `LolData.itemVersion || LolData.version` (ui/main.js:
/// 1406-1411), see [`ItemDb::rules_patch`].
pub(crate) fn item_version(db: Option<&ItemDb>) -> Option<String> {
    db?.rules_patch().map(str::to_owned)
}

const EMPTY_DOCUMENT: &str =
    r#"{"default":{"builds":[{"name":"Standard","items":[],"off":[]}],"active":0},"perChamp":{}}"#;

/// The item table with the shop rules, once both catalogs are loaded
/// (`LolData.items`): the window's shared table, so the memo changes only
/// when a write changed the catalogs or the rows behind them.
pub(crate) fn use_item_db(state: &AppState) -> Memo<Option<Shared<ItemDb>>> {
    let reader = state.clone();
    use_memo(move || {
        if !crate::data::tab_visible(&reader) {
            return None;
        }
        reader.data.static_data.read_item_db().map(Shared)
    })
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
    // Another tab hands a champion over (the champion page's "Save as build").
    let mut champion_query = use_signal(|| {
        scope
            .peek()
            .as_ref()
            .map(|pick| pick.name.clone())
            .unwrap_or_default()
    });
    use_effect(move || {
        if let Some(pick) = scope.read().as_ref() {
            champion_query.set(pick.name.clone());
        }
    });
    let request = state.data.champion.scope_request;
    use_effect(move || {
        if let Some(pick) = request.read().clone() {
            scope.set(Some(pick));
        }
    });

    let reader = state.clone();
    let db = use_item_db(state);
    let assets = use_memo(move || {
        if crate::data::tab_visible(&reader) {
            Shared(reader.data.static_data.read_assets())
        } else {
            Shared(Rc::default())
        }
    });

    // Every write of the store wakes the memo; the document is parsed again
    // only when the text it is read from changed. The last parse lives in a
    // hook, because the memo's closure is replaced on every render.
    let reader = state.clone();
    let parsed = use_hook(|| Rc::new(RefCell::new(None::<ParsedBuilds>)));
    let data = use_memo(move || {
        if !crate::data::tab_visible(&reader) {
            return parsed
                .borrow()
                .as_ref()
                .map(|(_, data)| data.clone())
                .unwrap_or_else(|| {
                    Shared(Rc::new(
                        serde_json::from_str(EMPTY_DOCUMENT).expect("the empty document"),
                    ))
                });
        }
        let prefs = reader.prefs();
        let prefs = prefs.read();
        let mut parsed = parsed.borrow_mut();
        match parsed.as_ref() {
            Some((source, data)) if source.holds(&prefs) => data.clone(),
            _ => {
                let builds = store_builds::get_builds(&mut Peek(&prefs));
                let document = serde_json::from_value::<BuildData>(builds).unwrap_or_else(|_| {
                    serde_json::from_str(EMPTY_DOCUMENT).expect("the empty document")
                });
                let data = Shared(Rc::new(document));
                *parsed = Some((store_builds::BuildsSource::of(&prefs), data.clone()));
                data
            }
        }
    });
    let mode_reader = state.clone();
    let mode = use_memo(move || mode_reader.mode());
    let rift = use_memo(move || *mode.read() == Mode::Rift);

    let request_state = state.clone();
    let quick_request = use_memo(move || {
        let champion = scope.read().as_ref().map(|pick| pick.id)?;
        let slug = probuilds_card::slug_in(assets.read().0.champs.as_ref()?, champion)?;
        let version = item_version(db.read().as_ref().map(|db| &*db.0))?;
        let prefs = request_state.prefs();
        let prefs = prefs.read();
        let region = rec_region(prefs.get(PrefKeys::REC_REGION_V1));
        let tier = rec_tier(prefs.get(PrefKeys::REC_TIER_V1));
        // The lane is the one the champions tab chose (`recPos`), like
        // `browseDataContext` reads it; a change there asks again.
        let lane = request_state.data.champs.rec_pos.read().clone();
        let context = QuickPickContext::browse(
            Some(champion),
            mode.read().as_str(),
            &lane,
            &region,
            &tier,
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
        mode,
        rift,
        quick_request,
        import_text: use_signal(String::new),
        item_query: use_signal(String::new),
        quick: use_signal(QuickPick::default),
        pro: use_signal(ProLoad::default),
        pro_expanded: use_signal(|| false),
        pro_open,
        pro_gen: use_signal(|| 0),
        pro_redraw: use_signal(|| None),
        champion_query,
        clock,
    }
}

/// The open pro row, shared through the context so the shell's key handlers
/// (see `escape::close_open_row_on_escape`) and the Escape bridge reach it
/// from anywhere.
#[derive(Clone, Copy)]
pub(crate) struct ProRowOpen(pub(crate) Signal<Option<usize>>);

/// Creates the shared open-row signal and provides it to the tree. The shell
/// calls this once; a tab rendered without a shell (the SSR tests) falls back
/// to a signal of its own.
pub(crate) fn provide_pro_row_open() -> Signal<Option<usize>> {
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
pub(crate) fn wall_clock_ms() -> u64 {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = Date, js_name = now)]
        fn date_now() -> f64;
    }
    date_now() as u64
}

/// The wall clock in epoch milliseconds (see the web build's twin).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wall_clock_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// `showDashboardToast(key, false)`: the shell's toast shows the message for
/// five seconds. The toast renders in the language of the moment and follows
/// a language switch, like its `data-i18n` on the old page.
pub(crate) fn show_toast(key: &'static str) {
    if let Some(state) = try_consume_context::<AppState>() {
        crate::toast::show(&state, key, false, None);
    }
}

/// The icon of an item row: its own icon when the catalog has one, else the
/// item icon.
pub(crate) fn icon_fallback(assets: &Assets, id: i64) -> Option<String> {
    assets.icon_url(id).or_else(|| assets.item_icon_url(id))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildsView {
    Recommendations,
    Editor,
}

#[component]
pub fn BuildsTab() -> Element {
    let state = use_context::<AppState>();
    let ctx = use_builds_ctx(&state);
    use_context_provider(|| ctx.clone());
    crate::champs::use_picker_catalog(&state);
    if !crate::data::tab_visible(&state) {
        return rsx! {};
    }
    let mut view = state.data.builds_view;
    let editor = *view.read() == BuildsView::Editor;
    let lang = state.lang();
    let label = i18n_ctx::tr(lang, "tab.builds").into_owned();
    rsx! {
        nav { class: "browse-nav", aria_label: "{label}",
            button {
                id: "build-view-recommendations",
                class: if editor { "subtab" } else { "subtab active" },
                aria_pressed: (!editor).to_string(), aria_controls: "build-recommendations",
                onclick: move |_| view.set(BuildsView::Recommendations),
                {i18n_ctx::tr(lang, "builds.view.recommendations").as_ref()}
            }
            button {
                id: "build-view-editor",
                class: if editor { "subtab active" } else { "subtab" },
                aria_pressed: editor.to_string(), aria_controls: "build-editor",
                onclick: move |_| view.set(BuildsView::Editor),
                {i18n_ctx::tr(lang, "builds.view.editor").as_ref()}
            }
        }
        section { id: "build-recommendations", aria_labelledby: "build-view-recommendations", hidden: editor,
            if !editor {
                div { class: "champs-picker",
                    crate::champs::PickerControls {}
                    crate::champs::quick_pick::QuickPick {}
                }
                crate::champs::detail::DetailContent { builds: true }
            }
        }
        section { id: "build-editor", aria_labelledby: "build-view-editor", hidden: !editor,
            if editor { BuildsContent {} }
        }
    }
}

#[component]
fn BuildsContent() -> Element {
    let ctx = use_context::<BuildsCtx>();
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
            section { class: "card",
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
                            let proposed = companion_core::builds_model::default_new_name(&ctx.data.read().0, champion);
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
    let mut text = ctx.champion_query;
    let mut open = use_signal(|| false);
    let mut active = use_signal(|| 0usize);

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
            ChampSearchIcon {}
            input {
                id: "build-champ",
                "type": "text",
                autocomplete: "off",
                placeholder: "{placeholder}",
                "data-i18n-ph": "builds.champSearch",
                aria_label: "{placeholder}",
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
                    scope.set(Some(ChampRef { id: found.id, name: found.name }));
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
                                    scope.set(Some(ChampRef { id: hit.id, name: hit.name.clone() }));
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
                            let pick = ChampRef { id: hit.id, name: hit.name.clone() };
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
