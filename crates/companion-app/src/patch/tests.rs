use std::cell::RefCell;
use std::collections::BTreeMap;
use std::task::{Poll, Waker};

use companion_core::assets_url::{ChampionAsset, StaticMeta};
use companion_core::prefs::{keys as PrefKeys, RemoteChange};
use companion_ipc::AppEvent;
use futures_util::stream::Stream;

use super::*;
use crate::dom_tests::Page;

type Reply = (CommandName, Result<Value, String>);

#[derive(Default)]
struct Replies {
    calls: RefCell<Vec<CommandName>>,
    waiting: RefCell<Vec<(CommandName, Waker)>>,
    answers: RefCell<Vec<Reply>>,
}

impl Backend for Replies {
    async fn invoke(&self, command: CommandName, _: Value) -> Result<Value, String> {
        self.calls.borrow_mut().push(command);
        std::future::poll_fn(|cx| {
            let mut answers = self.answers.borrow_mut();
            if let Some(i) = answers.iter().position(|(cmd, _)| *cmd == command) {
                return Poll::Ready(answers.remove(i).1);
            }
            self.waiting
                .borrow_mut()
                .push((command, cx.waker().clone()));
            Poll::Pending
        })
        .await
    }

    fn subscribe(&self) -> impl Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

impl Replies {
    fn release(&self, page: &mut Page, command: CommandName, answer: Result<Value, String>) {
        self.answers.borrow_mut().push((command, answer));
        let mut waiting = self.waiting.borrow_mut();
        let i = waiting
            .iter()
            .position(|(cmd, _)| *cmd == command)
            .expect("command pending");
        waiting.remove(i).1.wake();
        drop(waiting);
        page.run_effects();
    }
}

fn mounted() -> (Page, AppState, Rc<Replies>) {
    let handle = Rc::new(RefCell::new(None));
    let backend = Rc::new(Replies::default());
    let mut page = Page::new({
        let handle = handle.clone();
        let backend = backend.clone();
        move || {
            let state = use_hook(AppState::new);
            use_context_provider(|| state.clone());
            *handle.borrow_mut() = Some(state.clone());
            patch_view(backend.clone(), state)
        }
    });
    page.run_effects();
    let state = handle.borrow().clone().expect("mounted state");
    page.update(|| {
        state.prefs().write().apply_remote_change(&RemoteChange {
            key: PrefKeys::PROFILE_OWN_ACCOUNT_V1.into(),
            value: Some(json!({"puuid": "own"}).to_string()),
            source_id: "backend".into(),
        });
    });
    page.run_effects();
    (page, state, backend)
}

fn show(page: &mut Page, state: &AppState, tab: TabId) {
    let mut active = state.active_tab;
    page.update(|| active.set(tab));
    page.run_effects();
}

fn article() -> Value {
    json!({
        "family":"16.24", "status":"fresh", "requestedLocale":"en-us", "indexPath":"/index",
        "release": {
            "family":"16.24", "display":"26.24", "locale":"en-us", "title":"Patch 26.24",
            "indexPath":"/index", "sourcePath":"/article",
            "blocks":[{"kind":"table", "rows":[["Gold", "500"]], "headers":[[true, false]]}],
            "championChanges":[{"title":"Ahri", "blocks":[{"kind":"paragraph", "text":"Charm damage"}]}]
        }
    })
}

fn manifest() -> Value {
    json!({"manifestVersion":"16.24.1", "manifestStale":false})
}

#[test]
fn a_late_catalog_fills_the_card_without_refetching_the_article_or_history() {
    let (mut page, state, replies) = mounted();
    assert!(replies.calls.borrow().is_empty());
    show(&mut page, &state, TabId::Patch);
    replies.release(&mut page, CommandName::GetDataDragonVersion, Ok(manifest()));
    replies.release(&mut page, CommandName::GetPatchNotes, Ok(article()));
    let html = page.html();
    assert!(html.contains("Patch 26.24"), "{html}");
    assert!(html.contains("<th>Gold</th><td>500</td>"), "{html}");
    assert!(html.contains("Loading your most-played champions"));
    assert!(!html.contains("No changes"));
    replies.release(
        &mut page,
        CommandName::GetMatchHistory,
        Ok(json!([
            {"puuid":"foreign", "gameId":1, "championId": 99},
            {"puuid":"own", "gameId":2, "championId":103}
        ])),
    );
    assert!(page.html().contains("Loading your most-played champions"));
    let mut catalogs = state.data.static_data.state;
    page.update(|| catalogs.write().meta = CatalogState::Error("offline".into()));
    page.run_effects();
    let html = page.html();
    assert!(html.contains("Could not load the champion list"), "{html}");
    assert!(html.contains("Patch 26.24"));
    assert!(!html.contains("No changes"));
    page.update(|| {
        catalogs.write().meta = CatalogState::Ready(StaticMeta {
            version: "16.24.1".into(),
            champions: BTreeMap::from([(
                103,
                ChampionAsset {
                    slug: "Ahri".into(),
                    name: "Ahri".into(),
                    title: String::new(),
                    abilities: BTreeMap::new(),
                },
            )]),
            ..StaticMeta::default()
        });
    });
    page.run_effects();
    let html = page.html();
    assert!(html.contains("Charm damage"), "{html}");
    assert!(!html.contains("#99"));
    assert_eq!(replies.calls.borrow().len(), 3);
}

#[test]
fn article_headings_show_catalog_icons_only_for_exact_identities() {
    let (mut page, state, replies) = mounted();
    show(&mut page, &state, TabId::Patch);
    replies.release(&mut page, CommandName::GetDataDragonVersion, Ok(manifest()));
    let mut value = article();
    value["release"]["blocks"] = json!([
        {"kind":"heading", "level":3, "text":"Ahri", "anchor":"patch-ahri"},
        {"kind":"heading", "level":4, "text":"Q", "abilityFile":"AhriQ.png"},
        {"kind":"heading", "level":4, "text":"W", "abilityFile":"AhriW.png"},
        {"kind":"paragraph", "text":"Body"}
    ]);
    value["release"]["championChanges"] = json!([{
        "slug":"ahri", "anchor":"patch-ahri", "title":"Ahri",
        "blocks":[{"kind":"paragraph", "text":"Charm damage"}]
    }]);
    replies.release(&mut page, CommandName::GetPatchNotes, Ok(value));
    let mut catalogs = state.data.static_data.state;
    page.update(|| {
        catalogs.write().meta = CatalogState::Ready(StaticMeta {
            version: "16.24.1".into(),
            champions: BTreeMap::from([(
                103,
                ChampionAsset {
                    slug: "Ahri".into(),
                    name: "Ahri".into(),
                    title: String::new(),
                    abilities: BTreeMap::from([("Q".to_owned(), "AhriQ.png".to_owned())]),
                },
            )]),
            ..StaticMeta::default()
        });
    });
    page.run_effects();
    let html = page.html();
    assert!(html.contains("/img/champion/Ahri.png"), "{html}");
    assert!(html.contains("/img/spell/AhriQ.png"), "{html}");
    // The article names AhriW.png, the catalog does not list it: no icon.
    assert!(!html.contains("AhriW.png"), "{html}");
}

fn impact_catalogs(page: &mut Page, state: &AppState) {
    let mut catalogs = state.data.static_data.state;
    page.update(|| {
        let mut data = catalogs.write();
        data.meta = CatalogState::Ready(StaticMeta {
            version: "16.24.1".into(),
            champions: [(103, "Ahri"), (222, "Jinx"), (99, "Lux"), (17, "Teemo")]
                .into_iter()
                .map(|(id, name)| {
                    (
                        id,
                        ChampionAsset {
                            slug: name.into(),
                            name: name.into(),
                            title: String::new(),
                            abilities: BTreeMap::new(),
                        },
                    )
                })
                .collect(),
            ..Default::default()
        });
        data.items = CatalogState::Ready(
            serde_json::from_value(json!({
                "3031": {"name":"Infinity Edge", "image":"3031.png"},
                "3006": {"name":"Berserker's Greaves", "image":"3006.png"},
                "1001": {"name":"Boots", "image":"1001.png"}
            }))
            .unwrap(),
        );
    });
    page.run_effects();
}

#[test]
fn impact_keeps_queues_separate_and_only_shows_confirmed_personal_changes() {
    let (mut page, state, replies) = mounted();
    show(&mut page, &state, TabId::Patch);
    replies.release(&mut page, CommandName::GetDataDragonVersion, Ok(manifest()));
    impact_catalogs(&mut page, &state);
    let mut notes = article();
    notes["release"]["championChanges"] = json!([
        {"title":"Ahri","blocks":[{"kind":"paragraph","text":"Charm damage"}]},
        {"title":"Jinx","blocks":[{"kind":"paragraph","text":"Zap damage"}]},
        {"title":"Lux","blocks":[{"kind":"paragraph","text":"Lux damage"}]},
        {"title":"Teemo","blocks":[{"kind":"paragraph","text":"Teemo damage"}]}
    ]);
    notes["release"]["blocks"] = json!([
        {"kind":"heading","level":2,"anchor":"patch-items","text":"Items"},
        {"kind":"heading","level":3,"text":"Klinge","itemId":3031},
        {"kind":"paragraph","text":"Changed crit"},
        {"kind":"heading","level":3,"text":"Boots"},
        {"kind":"paragraph","text":"Changed speed"},
        {"kind":"heading","level":3,"text":"Berserker's Greaves","itemId":9999},
        {"kind":"paragraph","text":"Wrong item ID"},
        {"kind":"heading","level":2,"text":"Other updates"},
        {"kind":"paragraph","text":"Full article only"}
    ]);
    replies.release(&mut page, CommandName::GetPatchNotes, Ok(notes));
    replies.release(&mut page, CommandName::GetMatchHistory, Ok(json!([
        {"gameId":1,"puuid":"own","queueId":420,"championId":103,"gameVersion":"16.23.1","win":false,"kills":2,"deaths":1,"assists":1,"opponentChampionIds":[222,222,99],"items":[1001,1001,3006]},
        {"gameId":2,"puuid":"own","queueId":420,"championId":103,"gameVersion":"16.24.1","win":true,"opponentChampionIds":[222]},
        {"gameId":3,"puuid":"own","queueId":440,"gameVersion":"16.24.1","win":false},
        {"gameId":4,"puuid":"own","queueId":420,"gameVersion":null},
        {"gameId":5,"puuid":"foreign","queueId":420,"championId":99,"opponentChampionIds":[99]},
        {"gameId":1,"puuid":"own","queueId":420,"championId":99,"opponentChampionIds":[99]},
        {"gameId":6,"puuid":"own","queueId":450,"championId":99},
        {"gameId":7,"puuid":"own","queueId":2400,"championId":99},
        {"gameId":8,"puuid":"own","queueId":1700,"championId":99}
    ])));
    page.update(|| {
        state.prefs().write().apply_remote_change(&RemoteChange {
            key: PrefKeys::BUILDS_V2.into(),
            value: Some(
                json!({
                    "default":{"builds":[{"name":"Crit plan","items":[3031,3031],"off":[]}]},
                    "perChamp":{"17":{"builds":[
                        {"name":"Disabled plan","items":[3031],"off":[0]},
                        {"name":"Lane plan","items":[3006],"off":[]}
                    ]}}
                })
                .to_string(),
            ),
            source_id: "backend".into(),
        });
    });
    page.run_effects();
    let html = page.html();
    let (personal, full) = html
        .split_once("class=\"patch-notes\"")
        .expect("full notes below impact");
    assert!(full.contains("Full article only"));
    for expected in [
        "Charm damage",
        "Zap damage",
        "Teemo damage",
        "Lane plan",
        "Changed crit",
        "Changed speed",
        "100.0% (n=1)",
        "3.00 (n=1)",
        "– (n=0)",
        "+100.0 pp",
        "Ranked Solo/Duo",
        "#440",
        "Games without a known patch: 1",
    ] {
        assert!(personal.contains(expected), "{expected}: {personal}");
    }
    assert_eq!(personal.matches("Crit plan").count(), 1);
    assert_eq!(personal.matches("patch-delta").count(), 1);
    for absent in [
        "Lux damage",
        "Disabled plan",
        "Wrong item ID",
        "Full article only",
        "patch.impact.",
    ] {
        assert!(!personal.contains(absent), "{absent}: {personal}");
    }
}

#[test]
fn saved_build_items_are_independent_of_history_and_react_to_removal() {
    let (mut page, state, replies) = mounted();
    show(&mut page, &state, TabId::Patch);
    replies.release(&mut page, CommandName::GetDataDragonVersion, Ok(manifest()));
    impact_catalogs(&mut page, &state);
    let mut notes = article();
    notes["release"]["blocks"] = json!([
        {"kind":"heading","level":2,"anchor":"patch-items","text":"Items"},
        {"kind":"heading","level":3,"text":"Infinity Edge"},
        {"kind":"paragraph","text":"Changed crit"}
    ]);
    replies.release(&mut page, CommandName::GetPatchNotes, Ok(notes));
    replies.release(
        &mut page,
        CommandName::GetMatchHistory,
        Err("offline".into()),
    );
    let saved = json!({"perChamp":{"222":{"builds":[{"name":"Marksman", "items":["3031"]}]}}});
    for value in [Some(saved.to_string()), None] {
        let present = value.is_some();
        page.update(|| {
            state.prefs().write().apply_remote_change(&RemoteChange {
                key: PrefKeys::BUILDS_V2.into(),
                value,
                source_id: "backend".into(),
            });
        });
        page.run_effects();
        let html = page.html();
        assert!(html.contains("Could not load your match history"));
        assert_eq!(html.contains("Marksman"), present, "{html}");
        assert_eq!(
            html.matches("Changed crit").count(),
            if present { 2 } else { 1 }
        );
    }
}

#[test]
fn cold_start_failure_is_retryable_and_failed_history_is_not_no_changes() {
    let (mut page, state, replies) = mounted();
    show(&mut page, &state, TabId::Patch);
    replies.release(
        &mut page,
        CommandName::GetDataDragonVersion,
        Err("offline".into()),
    );
    assert!(page
        .html()
        .contains("Could not determine the current patch"));
    page.click(0);
    page.run_effects();
    replies.release(&mut page, CommandName::GetDataDragonVersion, Ok(manifest()));
    replies.release(
        &mut page,
        CommandName::GetMatchHistory,
        Err("offline".into()),
    );
    replies.release(&mut page, CommandName::GetPatchNotes, Ok(article()));
    let html = page.html();
    assert!(html.contains("Could not load your match history"), "{html}");
    assert!(html.contains("Patch 26.24"));
    assert!(!html.contains("No changes"));
}

#[test]
fn hidden_tab_discards_pending_answers_and_defers_the_changed_family() {
    let (mut page, state, replies) = mounted();
    assert!(replies.calls.borrow().is_empty());
    assert!(!page.html().contains("patch-tab"));
    show(&mut page, &state, TabId::Patch);
    assert!(page.html().contains("patch-tab"));
    replies.release(&mut page, CommandName::GetDataDragonVersion, Ok(manifest()));
    show(&mut page, &state, TabId::Live);
    assert!(!page.html().contains("patch-tab"));
    replies.release(&mut page, CommandName::GetPatchNotes, Ok(article()));
    assert!(!page.html().contains("Patch 26.24"));
    let mut catalogs = state.data.static_data.state;
    page.update(|| {
        *catalogs.write() =
            crate::data::static_data::StaticDataState::knowing_manifest("16.25.1", 0);
    });
    page.run_effects();
    assert_eq!(replies.calls.borrow().len(), 3);
    show(&mut page, &state, TabId::Patch);
    assert_eq!(replies.calls.borrow().len(), 5);
}
