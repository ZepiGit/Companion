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
            {"puuid":"foreign", "championId": 99}, {"puuid":"own", "championId":103}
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
    show(&mut page, &state, TabId::Patch);
    replies.release(&mut page, CommandName::GetDataDragonVersion, Ok(manifest()));
    show(&mut page, &state, TabId::Live);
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
