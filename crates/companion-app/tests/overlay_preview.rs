//! The preview follows the page through the real wiring: the effect of
//! `use_preview_page` runs inside a mounted component, and the live events
//! reach it through `events::live`, the way the pump delivers them. A
//! preview-only target (the hotkey diagram buttons) lasts until the next live
//! snapshot of a running game, whatever that snapshot says.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_app::data::static_data::{CatalogState, StaticDataState};
use companion_app::settings::log::{provide_diagnostic_log, DiagLog};
use companion_app::settings::overlay::events;
use companion_app::settings::overlay::host::AppHost;
use companion_app::settings::overlay::preview::use_preview_page;
use companion_app::settings::overlay::runtime;
use companion_app::AppState;
use companion_core::assets_url::{parse_item_db, ChampionAsset, StaticMeta};
use companion_core::items::ItemDb;
use companion_core::overlay_cards::preview::Body;
use dioxus::prelude::*;
use serde_json::{json, Value};

const VERSION: &str = "16.18.1";

fn item_rows() -> Value {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../companion-core/tests/fixtures/items-16.18.1.json"
    ))
    .expect("the item fixture parses");
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        VERSION,
        "en_US",
    )
    .expect("the fixture normalizes");
    serde_json::to_value(db.items()).expect("rows serialize")
}

fn meta() -> StaticMeta {
    StaticMeta {
        version: VERSION.to_owned(),
        champions: BTreeMap::from([(
            131,
            ChampionAsset {
                slug: "Diana".to_owned(),
                name: "Diana".to_owned(),
                title: String::new(),
                abilities: BTreeMap::new(),
            },
        )]),
        runes: BTreeMap::new(),
        spells: BTreeMap::new(),
        rune_trees: None,
    }
}

/// A snapshot of a running Rift game; equal calls give equal snapshots.
fn live_snapshot() -> String {
    json!({
        "inGame": true, "mode": "RIFT", "gameMode": "CLASSIC", "queueId": 420, "mapId": 11,
        "championId": 131, "champion": "Diana", "gold": 500.0, "items": [],
    })
    .to_string()
}

/// A page with the cards bound, the catalogs loaded and a build of two open
/// targets stored for the pick: Tiamat, then Ravenous Hydra.
struct Page {
    dom: VirtualDom,
    state: AppState,
    host: AppHost,
}

fn page() -> Page {
    type Shared = Rc<RefCell<Option<(AppState, AppHost)>>>;
    let shared: Shared = Rc::default();
    let slot = shared.clone();
    let mut dom = VirtualDom::new_with_props(
        move |_| {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            provide_diagnostic_log();
            let host = AppHost::new(state.clone(), use_context::<DiagLog>());
            use_hook({
                let (state, host) = (state.clone(), host.clone());
                move || {
                    let mut prefs = state.prefs();
                    {
                        let mut store = prefs.write();
                        store.set_item(
                            "builds_v2",
                            &json!({
                                "default": { "builds": [{ "name": "Standard", "items": [], "off": [] }], "active": 0 },
                                "perChamp": { "131": { "builds": [
                                    { "name": "Mond", "items": [3077, 3074], "off": [], "fav": true }
                                ], "active": 0 } },
                            })
                            .to_string(),
                        );
                        store.set_item(
                            "currentChamp",
                            &json!({ "id": 131, "name": "Diana" }).to_string(),
                        );
                    }
                    let mut catalogs = state.data.static_data.state;
                    let mut loaded = StaticDataState::default();
                    let rows = item_rows();
                    loaded.items = CatalogState::Ready(parse_item_db(&rows).expect("rows parse"));
                    loaded.item_rows = Some(rows);
                    loaded.meta = CatalogState::Ready(meta());
                    catalogs.set(loaded);
                    state.overlay.modify(|model| {
                        model
                            .control
                            .control
                            .accept(&json!({ "enabled": true, "revision": 0 }))
                    });
                    runtime::bind(&host);
                }
            });
            use_preview_page(&state);
            *slot.borrow_mut() = Some((state, host));
            rsx! {}
        },
        (),
    );
    dom.rebuild_in_place();
    let (state, host) = shared.borrow_mut().take().expect("the component ran");
    Page { dom, state, host }
}

impl Page {
    /// Lets the effects and the memos behind them run.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.dom.process_events();
            self.dom.render_immediate_to_vec();
        }
    }

    /// The target the preview box shows now: `None` for the sample.
    fn shown(&self) -> Option<String> {
        self.state
            .overlay
            .peek(|model| match &model.preview.frame().body {
                Body::Target(target) => Some(target.name.clone()),
                Body::Sample => None,
            })
    }

    fn preview_target(&self) -> Option<i64> {
        self.state
            .overlay
            .peek(|model| model.preview.dataset_target())
    }

    fn live(&mut self, payload: &str, was_in_game: bool) {
        let (state, payload) = (self.state.clone(), payload.to_owned());
        self.dom.in_scope(ScopeId::ROOT, || {
            events::live(&state, &payload, was_in_game, true)
        });
        self.settle();
    }

    fn cycle(&mut self) {
        let host = self.host.clone();
        self.dom
            .in_scope(ScopeId::ROOT, || runtime::cycle_preview(&host, 1));
        self.settle();
    }
}

#[test]
fn a_live_snapshot_of_a_running_game_replaces_a_preview_only_target_even_when_nothing_changed() {
    let mut page = page();
    page.settle();
    // The real target of the build: its next open entry is Tiamat first, the
    // finished item Ravenous Hydra is what the old page resolves.
    let first = page.shown().expect("a build target");
    assert_eq!(first, "Ravenous Hydra");

    page.live(&live_snapshot(), false);
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));

    // The diagram buttons move the preview to another entry of the build.
    page.cycle();
    assert_eq!(
        page.shown().as_deref(),
        Some("Tiamat"),
        "the preview-only target"
    );

    // The same snapshot again: the old page runs `updateGoldTarget` on every
    // live event of a running game and the real target is back.
    page.live(&live_snapshot(), true);
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));

    // The box keeps the target the last cycle stored (`dataset.previewTarget`),
    // so the next click goes on from it: Tiamat, forward, wraps to Hydra.
    assert_eq!(page.preview_target(), Some(3077));
    page.cycle();
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));
    assert_eq!(page.preview_target(), Some(3074));
    page.live(&live_snapshot(), true);
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));
}

impl Page {
    fn chain(&self) -> Vec<String> {
        self.state.overlay.peek(|model| {
            model
                .preview
                .diagram()
                .chips
                .iter()
                .map(|chip| chip.name.clone())
                .collect()
        })
    }

    fn store(&mut self, key: &str, value: &str) {
        // The mirror only: the test backend refuses writes and would roll the
        // value back, which is not what the preview is asked about here.
        let mut prefs = self.state.prefs();
        self.dom.in_scope(ScopeId::ROOT, || {
            prefs.write().set_item(key, value);
        });
        self.settle();
    }
}

/// The seam of the live lifecycle: what the old `main.js` keeps in variables
/// the preview reads is, here, shared state. The pick, the skipped steps and
/// the manual target are stored values; the rule context of the match is a
/// slot of the overlay facts. Whoever ports the lifecycle only writes them.
#[test]
fn the_preview_follows_the_shared_state_the_live_lifecycle_writes() {
    let mut page = page();
    page.settle();
    page.live(&live_snapshot(), false);
    assert_eq!(page.chain(), ["Tiamat", "Ravenous Hydra"]);
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));

    // `skips_v1`: a skipped step leaves the build.
    page.store("skips_v1", "[3077]");
    assert_eq!(page.chain(), ["Ravenous Hydra"]);
    page.store("skips_v1", "[]");
    assert_eq!(page.chain(), ["Tiamat", "Ravenous Hydra"]);

    // `targetMode_v1` and `flexTarget_v1`: the manual target wins.
    page.store("flexTarget_v1", "3077");
    page.store("targetMode_v1", "manual");
    assert_eq!(page.shown().as_deref(), Some("Tiamat"));
    page.store("targetMode_v1", "build");
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));

    // `currentChamp`: the build of another pick (here one without builds, so
    // the default build, which is empty) replaces the favourite's.
    page.store("currentChamp", r#"{"id":222,"name":"Jinx"}"#);
    assert_eq!(page.shown(), None, "no open target: the sample");
    page.store("currentChamp", r#"{"id":131,"name":"Diana"}"#);
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));

    // The match context slot: the rules of the running mode decide what is a
    // legal target (nothing of Rift's build is one in Arena).
    let state = page.state.clone();
    page.dom.in_scope(ScopeId::ROOT, || {
        state.overlay.set_facts(|facts| {
            facts.match_context = Some(companion_core::items::ItemContext {
                mode: companion_core::items::ItemMode::Arena,
                ..Default::default()
            });
        });
    });
    page.settle();
    assert_eq!(page.shown(), None);
}
