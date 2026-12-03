//! The backup flows of the settings card: export and import run against a fake
//! backend whose answers the test releases one at a time, so a slow earlier
//! action can finish after a newer one. Only the newest action may write the
//! status line; the work every action was started for (the confirmed import,
//! the download) happens exactly once regardless.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use companion_app::settings::backup::{export, import, BackupSurface, PickedFile};
use companion_core::i18n::Lang;
use companion_core::sequence::LoadSequence;
use companion_core::settings_model::BackupStatus;
use companion_ipc::backend::Backend;
use companion_ipc::{AppEvent, CommandName};
use serde_json::{json, Value};

/// Pending until the test releases it.
struct Gate(Rc<Cell<bool>>);

impl Future for Gate {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if self.0.get() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

/// Answers the n-th command once its gate opens.
struct FakeBackend {
    calls: RefCell<Vec<(String, Value)>>,
    gates: Vec<Rc<Cell<bool>>>,
    answers: Vec<Result<Value, String>>,
}

impl FakeBackend {
    fn new(answers: Vec<Result<Value, String>>) -> Self {
        Self {
            calls: RefCell::default(),
            gates: answers.iter().map(|_| Rc::default()).collect(),
            answers,
        }
    }

    fn release(&self, call: usize) {
        self.gates[call].set(true);
    }

    fn commands(&self) -> Vec<String> {
        self.calls.borrow().iter().map(|c| c.0.clone()).collect()
    }
}

impl Backend for FakeBackend {
    async fn invoke(&self, cmd: CommandName, args: Value) -> Result<Value, String> {
        let n = {
            let mut calls = self.calls.borrow_mut();
            calls.push((cmd.as_str().to_owned(), args));
            calls.len() - 1
        };
        Gate(self.gates[n].clone()).await;
        self.answers[n].clone()
    }

    fn subscribe(&self) -> impl futures_util::Stream<Item = AppEvent> {
        futures_util::stream::empty()
    }
}

/// The page: the status line, the dialogs, the download and the counter.
#[derive(Default)]
struct FakePage {
    shown: RefCell<Vec<String>>,
    confirms: RefCell<Vec<String>>,
    answers: RefCell<VecDeque<bool>>,
    downloads: RefCell<Vec<String>>,
    seq: Cell<LoadSequence>,
    /// How often an import handed the stored settings to the page.
    imported: Cell<usize>,
}

impl FakePage {
    fn confirming(answers: &[bool]) -> Self {
        let page = Self::default();
        page.answers.borrow_mut().extend(answers.iter().copied());
        page
    }

    fn shown(&self) -> Vec<String> {
        self.shown.borrow().clone()
    }
}

impl BackupSurface for FakePage {
    fn lang(&self) -> Lang {
        Lang::En
    }

    fn begin(&self) -> u64 {
        let mut seq = self.seq.get();
        let issued = seq.begin();
        self.seq.set(seq);
        issued
    }

    fn is_current(&self, seq: u64) -> bool {
        self.seq.get().is_current(seq)
    }

    fn show(&self, status: BackupStatus) {
        self.shown.borrow_mut().push(status.text);
    }

    async fn confirm(&self, message: &str) -> bool {
        self.confirms.borrow_mut().push(message.to_owned());
        self.answers.borrow_mut().pop_front().unwrap_or(false)
    }

    async fn download(&self, content: &str) -> Result<(), String> {
        self.downloads.borrow_mut().push(content.to_owned());
        Ok(())
    }

    async fn settings_imported(&self) {
        self.imported.set(self.imported.get() + 1);
    }
}

/// A picked file of its own: the content it was picked with.
struct File(&'static str);

impl PickedFile for File {
    async fn read_text(&self) -> Result<String, String> {
        Ok(self.0.to_owned())
    }
}

type Action<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

/// Polls an action once; `true` when it finished.
fn step(action: &mut Action<'_>) -> bool {
    action
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
        .is_ready()
}

fn imported(count: u64) -> Result<Value, String> {
    Ok(json!({ "imported": count }))
}

const FILE_A: &str = r#"{"version":1,"keys":{"a":"1"}}"#;
const FILE_B: &str = r#"{"version":1,"keys":{"b":"1","c":"2","d":"3"}}"#;

fn args_of(backend: &FakeBackend, call: usize) -> Value {
    backend.calls.borrow()[call].1.clone()
}

#[test]
fn a_slow_older_import_cannot_overwrite_the_status_of_the_newer_one() {
    let backend = FakeBackend::new(vec![imported(1), imported(3)]);
    // The first import is confirmed as replace, the second stays a merge.
    let page = FakePage::confirming(&[true, false]);
    let (file_a, file_b) = (File(FILE_A), File(FILE_B));
    let mut a: Action<'_> = Box::pin(import(&backend, &page, &file_a));
    let mut b: Action<'_> = Box::pin(import(&backend, &page, &file_b));
    assert!(!step(&mut a) && !step(&mut b), "both wait for the backend");

    // Each import carries its own file and its own mode.
    assert_eq!(
        args_of(&backend, 0),
        json!({ "jsonStr": FILE_A, "mode": "replace" })
    );
    assert_eq!(
        args_of(&backend, 1),
        json!({ "jsonStr": FILE_B, "mode": "merge" })
    );

    backend.release(1);
    assert!(step(&mut b));
    let after_newer = page.shown();
    assert_eq!(after_newer.len(), 1);
    assert!(after_newer[0].contains('3'), "{after_newer:?}");

    backend.release(0);
    assert!(step(&mut a));
    assert_eq!(
        page.shown(),
        after_newer,
        "the older answer arrives late and stays off the status line"
    );
    // The confirmed write ran once each; the late answer fired nothing again.
    assert_eq!(backend.commands(), ["import_settings", "import_settings"]);
    assert_eq!(page.confirms.borrow().len(), 2);
}

#[test]
fn an_older_answer_is_dropped_even_while_the_newer_one_is_still_pending() {
    let backend = FakeBackend::new(vec![imported(1), imported(3)]);
    let page = FakePage::confirming(&[false, false]);
    let (file_a, file_b) = (File(FILE_A), File(FILE_B));
    let mut a: Action<'_> = Box::pin(import(&backend, &page, &file_a));
    let mut b: Action<'_> = Box::pin(import(&backend, &page, &file_b));
    step(&mut a);
    step(&mut b);

    backend.release(0);
    assert!(step(&mut a));
    assert!(page.shown().is_empty(), "only the newest answer renders");

    backend.release(1);
    assert!(step(&mut b));
    assert_eq!(page.shown().len(), 1);
    assert!(page.shown()[0].contains('3'));
}

#[test]
fn actions_that_finish_one_after_the_other_each_show_their_status() {
    let backend = FakeBackend::new(vec![imported(1), imported(3)]);
    let page = FakePage::confirming(&[false, false]);
    let (file_a, file_b) = (File(FILE_A), File(FILE_B));

    backend.release(0);
    backend.release(1);
    let mut a: Action<'_> = Box::pin(import(&backend, &page, &file_a));
    assert!(step(&mut a));
    let mut b: Action<'_> = Box::pin(import(&backend, &page, &file_b));
    assert!(step(&mut b));
    assert_eq!(page.shown().len(), 2);
    assert!(page.shown()[0].contains('1') && page.shown()[1].contains('3'));
}

#[test]
fn a_slow_export_still_downloads_but_leaves_the_newer_import_status_alone() {
    let backend = FakeBackend::new(vec![Ok(json!("{\"version\":1}")), imported(3)]);
    let page = FakePage::confirming(&[false]);
    let file_b = File(FILE_B);
    let mut exporting: Action<'_> = Box::pin(export(&backend, &page));
    let mut importing: Action<'_> = Box::pin(import(&backend, &page, &file_b));
    step(&mut exporting);
    step(&mut importing);

    backend.release(1);
    assert!(step(&mut importing));
    let imported_status = page.shown();
    assert_eq!(imported_status.len(), 1);

    backend.release(0);
    assert!(step(&mut exporting));
    assert_eq!(
        page.shown(),
        imported_status,
        "the export finished late and shows nothing"
    );
    assert_eq!(
        page.downloads.borrow().as_slice(),
        ["{\"version\":1}"],
        "the file the user asked for is still saved, exactly once"
    );
}

#[test]
fn a_late_failure_of_an_older_action_stays_off_the_status_line_too() {
    let backend = FakeBackend::new(vec![Err("kaputt".to_owned()), imported(3)]);
    let page = FakePage::confirming(&[false, false]);
    let (file_a, file_b) = (File(FILE_A), File(FILE_B));
    let mut a: Action<'_> = Box::pin(import(&backend, &page, &file_a));
    let mut b: Action<'_> = Box::pin(import(&backend, &page, &file_b));
    step(&mut a);
    step(&mut b);
    backend.release(1);
    step(&mut b);
    backend.release(0);
    step(&mut a);
    assert_eq!(page.shown().len(), 1);
    assert!(!page.shown()[0].contains("kaputt"));
}

/// The import writes SQLite without a change event per key: every import
/// that wrote hands the stored settings to the page, the late one included,
/// so no later edit saves the settings of before it over the imported ones.
/// A failed import changed nothing and hands nothing over.
#[test]
fn every_import_that_wrote_hands_the_stored_settings_to_the_page() {
    let backend = FakeBackend::new(vec![imported(1), Err("kaputt".to_owned()), imported(3)]);
    let page = FakePage::confirming(&[true, false, false]);
    let (file_a, file_b) = (File(FILE_A), File(FILE_B));
    let mut a: Action<'_> = Box::pin(import(&backend, &page, &file_a));
    let mut failed: Action<'_> = Box::pin(import(&backend, &page, &file_b));
    let mut b: Action<'_> = Box::pin(import(&backend, &page, &file_b));
    step(&mut a);
    step(&mut failed);
    step(&mut b);
    assert_eq!(page.imported.get(), 0, "nothing is written yet");

    backend.release(2);
    assert!(step(&mut b));
    assert_eq!(page.imported.get(), 1);
    backend.release(1);
    assert!(step(&mut failed));
    assert_eq!(page.imported.get(), 1, "the failed import wrote nothing");
    backend.release(0);
    assert!(step(&mut a));
    assert_eq!(
        page.imported.get(),
        2,
        "the late replace changed the storage too"
    );
    assert_eq!(page.shown().len(), 1, "its status stays off the line");
}

#[test]
fn a_lone_action_shows_its_status() {
    let backend = FakeBackend::new(vec![Err("kaputt".to_owned())]);
    let page = FakePage::confirming(&[false]);
    let file = File(FILE_A);
    backend.release(0);
    let mut only: Action<'_> = Box::pin(import(&backend, &page, &file));
    assert!(step(&mut only));
    assert_eq!(page.shown(), ["Backup failed: kaputt"]);
}
