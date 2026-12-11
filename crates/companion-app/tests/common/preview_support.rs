//! The settings preview mounted the way both preview oracles mount it:
//! the effect of `use_preview_page` runs inside a mounted component, the
//! catalogs are loaded from the item fixture and the pick's stored build
//! is the one the caller names. Each preview test is its own crate and
//! includes this file as a module, like `dom_lines`; the stored build and
//! the browse mode are parameters because the two mounts seed different
//! builds (and only one of them browses Rift).

#![allow(dead_code)]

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
use serde_json::Value;

const VERSION: &str = "16.18.1";

fn item_rows() -> Value {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../companion-core/tests/fixtures/items-16.18.1.json"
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

/// A mounted preview page: the cards bound, the catalogs loaded and the
/// stored build of the pick in place.
pub struct Page {
    pub dom: VirtualDom,
    pub state: AppState,
    pub host: AppHost,
}

/// The settings preview bound, the catalogs loaded and `builds_v2`
/// stored; with `rift_mode` the browse mode is set to Rift before the
/// build is stored.
pub fn page(builds_v2: String, rift_mode: bool) -> Page {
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
                let (state, host, builds_v2) = (state.clone(), host.clone(), builds_v2.clone());
                move || {
                    let mut prefs = state.prefs();
                    {
                        let mut store = prefs.write();
                        if rift_mode {
                            store.set_item("mode_v1", "rift");
                        }
                        store.set_item("builds_v2", &builds_v2);
                        store.set_item(
                            "currentChamp",
                            &serde_json::json!({ "id": 131, "name": "Diana" }).to_string(),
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
                            .accept(&serde_json::json!({ "enabled": true, "revision": 0 }))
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
    pub fn settle(&mut self) {
        for _ in 0..3 {
            self.dom.process_events();
            self.dom.render_immediate_to_vec();
        }
    }

    /// The target the preview box shows now: `None` for the sample.
    pub fn shown(&self) -> Option<String> {
        self.state
            .overlay
            .peek(|model| match &model.preview.frame().body {
                Body::Target(target) => Some(target.name.clone()),
                Body::Sample => None,
            })
    }
}
