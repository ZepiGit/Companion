//! The running match is shared state: the champion select writes it, and the
//! overlay preview of the settings reads it (`activeMatchContext ||
//! buildsDataContext()` of the old page). Browsing stays on Summoner's Rift
//! while the client sits in an Arena champion select with a build that only
//! Arena allows: the preview shows that build's Arena target, and the end of
//! the champion select takes the match away again.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use companion_app::data::static_data::{CatalogState, StaticDataState};
use companion_app::settings::log::{provide_diagnostic_log, DiagLog};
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

/// The champ-select snapshot of an Arena (`queueId` 1700) or Rift draft
/// with Diana picked.
fn champ_select(seq: i64, queue: i64, game_mode: &str, map: i64) -> Value {
    json!({
        "seq": seq, "active": true, "championId": 131, "name": "Diana",
        "mode": if queue == 1700 { "ARENA" } else { "RIFT" }, "gameMode": game_mode,
        "queueId": queue, "mapId": map, "gameId": null, "gamePatch": null, "modeVariant": null,
        "contextGeneration": 4, "role": null, "position": null,
        "allies": [], "enemies": [], "enemyPositions": [],
    })
}

struct Page {
    dom: VirtualDom,
    state: AppState,
}

/// The settings preview bound, the catalogs loaded, the browse mode on Rift
/// and the pick's only build made of the Arena Ravenous Hydra.
fn page() -> Page {
    type Shared = Rc<RefCell<Option<AppState>>>;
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
                        store.set_item("mode_v1", "rift");
                        store.set_item(
                            "builds_v2",
                            &json!({
                                "default": { "builds": [{ "name": "Standard", "items": [], "off": [] }], "active": 0 },
                                "perChamp": { "131": { "builds": [
                                    { "name": "Arena", "items": [223074], "off": [], "fav": true }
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
            *slot.borrow_mut() = Some(state);
            rsx! {}
        },
        (),
    );
    dom.rebuild_in_place();
    let state = shared.borrow_mut().take().expect("the component ran");
    Page { dom, state }
}

impl Page {
    fn settle(&mut self) {
        for _ in 0..3 {
            self.dom.process_events();
            self.dom.render_immediate_to_vec();
        }
    }

    fn shown(&self) -> Option<String> {
        self.state
            .overlay
            .peek(|model| match &model.preview.frame().body {
                Body::Target(target) => Some(target.name.clone()),
                Body::Sample => None,
            })
    }

    fn run(&mut self, apply: impl FnOnce(&AppState)) {
        let state = self.state.clone();
        self.dom.in_scope(ScopeId::ROOT, || apply(&state));
        self.settle();
    }
}

#[test]
fn an_arena_champion_select_gives_the_preview_the_arena_target_while_browsing_rift() {
    let mut page = page();
    page.settle();
    assert_eq!(
        page.shown(),
        None,
        "browsing Rift, the Arena item is no target: the sample"
    );

    page.run(|state| state.live.gameflow(state, "ChampSelect"));
    page.run(|state| {
        state
            .live
            .champ_select(state, &champ_select(1, 1700, "CHERRY", 30))
    });
    assert_eq!(
        page.shown().as_deref(),
        Some("Ravenous Hydra"),
        "the Arena champ select decides the item rules"
    );
    let context = page
        .state
        .overlay
        .facts_peek()
        .match_context
        .expect("a match");
    assert_eq!(context.mode, companion_core::items::ItemMode::Arena);
    assert_eq!(context.champion_id, Some(131));
    assert_eq!(context.map_id, Some(30));

    // A "no game" marker without a game before it ends nothing.
    page.run(|state| state.live.live(state, &json!({ "inGame": false })));
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));

    // The end of the champ select ends the match.
    page.run(|state| {
        state
            .live
            .champ_select(state, &json!({ "seq": 2, "active": false }))
    });
    assert!(page.state.overlay.facts_peek().match_context.is_none());
    assert_eq!(page.shown(), None, "back to the browse rules");
}

#[test]
fn a_gameflow_outside_the_match_ends_it_and_an_older_snapshot_cannot_bring_it_back() {
    let mut page = page();
    page.settle();
    page.run(|state| state.live.gameflow(state, "ChampSelect"));
    page.run(|state| {
        state
            .live
            .champ_select(state, &champ_select(5, 1700, "CHERRY", 30))
    });
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));
    // The game starts: the match stays through the loading screen.
    page.run(|state| state.live.gameflow(state, "GameStart"));
    assert!(page.state.overlay.facts_peek().match_context.is_some());
    page.run(|state| state.live.gameflow(state, "Lobby"));
    assert!(page.state.overlay.facts_peek().match_context.is_none());
    assert_eq!(page.shown(), None);
    // A late snapshot of the old draft is older than the newest one seen.
    page.run(|state| {
        state
            .live
            .champ_select(state, &champ_select(4, 1700, "CHERRY", 30))
    });
    assert!(
        page.state.overlay.facts_peek().match_context.is_none(),
        "the seq rule drops it"
    );
    assert_eq!(page.shown(), None);
}

#[test]
fn a_running_game_writes_the_match_and_its_end_takes_it() {
    let mut page = page();
    page.settle();
    let live = json!({
        "inGame": true, "mode": "ARENA", "gameMode": "CHERRY", "queueId": 1700, "mapId": 30,
        "championId": 131, "champion": "Diana", "gold": 500.0, "items": [], "sessionKey": "s1",
    });
    page.run(|state| state.live.live(state, &live));
    assert_eq!(page.shown().as_deref(), Some("Ravenous Hydra"));
    page.run(|state| state.live.live(state, &json!({ "inGame": false })));
    assert!(page.state.overlay.facts_peek().match_context.is_none());
    assert_eq!(page.shown(), None);
}
