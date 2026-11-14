//! Rules of the item half of `LolData` (`load`, ui/shared.js:331-396) and the
//! live-tick retry of the overlay (ui/overlay.js:753-761), one rule per test.
//! The JS scripts themselves (`item-load-*` in the `overlay_next_buy` golden)
//! run end to end through the real loader in
//! `crates/companion-backend/tests/item_freshness.rs`.

use companion_core::item_status::{
    evidence_next_check_ms, failed_until_ms, merge_item_rows, next_check_ms, CatalogStatus,
    FailureReport, Installed, ItemAsk, ItemLoads, ItemReport, Manifest, ManifestNews,
    REVALIDATE_BACKOFF_MS, VERSION_TTL_MS,
};
use serde_json::json;

const NEW: &str = "16.19.1";
const OLD: &str = "16.18.1";
const EN: &str = "en_US";
const DE: &str = "de_DE";
const T0: u64 = 1_000_000;

fn news(version: &str) -> ManifestNews {
    ManifestNews {
        version: Some(version.to_owned()),
        stale: false,
        recheck_after_ms: Some(VERSION_TTL_MS),
    }
}

fn report(version: &str, manifest: &str, complete: bool) -> ItemReport {
    ItemReport {
        version: Some(version.to_owned()),
        manifest: Some(news(manifest)),
        evidence_complete: complete,
        retry_after_ms: None,
        evidence_recheck_after_ms: None,
    }
}

/// The consumer: the books and what the answers told about the manifest.
#[derive(Default)]
struct Books {
    loads: ItemLoads<String>,
    manifest: Manifest,
}

impl Books {
    fn request(&mut self, locale: &str, now: u64) -> ItemAsk {
        self.loads.request(locale.to_owned(), &self.manifest, now)
    }

    fn begin(&mut self, locale: &str, now: u64) -> u64 {
        match self.request(locale, now) {
            ItemAsk::Begin(generation) => generation,
            other => panic!("the request must load, got {other:?}"),
        }
    }

    /// One load of `locale` at `now` that installs `report`.
    fn install(&mut self, locale: &str, report: &ItemReport, now: u64) -> bool {
        let generation = self.begin(locale, now);
        self.answer(generation, report, now)
    }

    fn answer(&mut self, generation: u64, report: &ItemReport, now: u64) -> bool {
        let order = self.manifest.call();
        if let Some(news) = &report.manifest {
            if self.manifest.hear(order, news, now) {
                self.loads.heard(&self.manifest);
            }
        }
        self.loads
            .installed(generation, report, &self.manifest, now)
            .is_table()
    }

    fn fail(&mut self, generation: u64, failure: &FailureReport, now: u64) -> bool {
        let order = self.manifest.call();
        if let Some(news) = &failure.manifest {
            if self.manifest.hear(order, news, now) {
                self.loads.heard(&self.manifest);
            }
        }
        self.loads.failed(generation, failure, &self.manifest, now)
    }

    fn tick_due_after(&self, now: u64) -> Option<u64> {
        self.loads
            .tick_due_ms(&self.manifest)
            .map(|due| due.saturating_sub(now))
    }
}

/// A failed load as the host reports it: with a patch the documents failed,
/// without one the manifest did, and then the host checks it again after the
/// backoff or the server's longer wait.
fn failure(manifest: Option<&str>, retry_after_ms: Option<u64>) -> FailureReport {
    FailureReport {
        manifest: Some(ManifestNews {
            version: manifest.map(str::to_owned),
            stale: false,
            recheck_after_ms: Some(if manifest.is_some() {
                VERSION_TTL_MS
            } else {
                REVALIDATE_BACKOFF_MS.max(retry_after_ms.unwrap_or(0))
            }),
        }),
        retry_after_ms,
    }
}

#[test]
fn the_times_are_the_ones_of_the_old_data_layer() {
    // REVALIDATE_BACKOFF_MS and VERSION_TTL_MS of ui/shared.js.
    assert_eq!(REVALIDATE_BACKOFF_MS, 60_000);
    assert_eq!(VERSION_TTL_MS, 6 * 60 * 60 * 1000);
    assert_eq!(next_check_ms(true, T0), T0 + VERSION_TTL_MS);
    assert_eq!(next_check_ms(false, T0), T0 + 60_000);
    assert_eq!(failed_until_ms(T0, None), T0 + 60_000);
    assert_eq!(
        failed_until_ms(T0, Some(30_000)),
        T0 + 60_000,
        "the backoff at least"
    );
    assert_eq!(
        failed_until_ms(T0, Some(300_000)),
        T0 + 300_000,
        "a longer wait wins"
    );
    assert_eq!(failed_until_ms(u64::MAX - 5, None), u64::MAX, "no overflow");
}

#[test]
fn nothing_loaded_is_unavailable_and_the_first_request_loads() {
    let mut books = Books::default();
    assert_eq!(books.loads.status(), CatalogStatus::Unavailable);
    assert_eq!(books.request(EN, T0), ItemAsk::Begin(1));
    assert!(books.loads.is_running());
    assert_eq!(
        books.request(EN, T0),
        ItemAsk::Join(1),
        "the same language joins"
    );
}

#[test]
fn a_complete_table_of_the_newest_patch_is_ready_and_fresh_for_six_hours() {
    let mut books = Books::default();
    assert!(books.install(EN, &report(NEW, NEW, true), T0));
    assert_eq!(books.loads.status(), CatalogStatus::Ready);
    assert_eq!(books.loads.table_version(), Some(NEW));
    assert_eq!(books.loads.table_locale().map(String::as_str), Some(EN));
    assert_eq!(
        books.tick_due_after(T0),
        None,
        "a ready table needs no evidence"
    );
    assert_eq!(books.request(EN, T0 + VERSION_TTL_MS - 1), ItemAsk::Fresh);
    assert!(matches!(
        books.request(EN, T0 + VERSION_TTL_MS),
        ItemAsk::Begin(_)
    ));
}

#[test]
fn a_partial_table_is_asked_for_again_a_minute_after_its_load() {
    let mut books = Books::default();
    books.install(EN, &report(NEW, NEW, false), T0);
    assert_eq!(books.loads.status(), CatalogStatus::Partial);
    assert_eq!(books.tick_due_after(T0), Some(60_000));
    assert_eq!(books.request(EN, T0 + 59_999), ItemAsk::Fresh);
    assert_eq!(
        books.loads.status(),
        CatalogStatus::Partial,
        "fresh keeps the status"
    );
    assert!(matches!(books.request(EN, T0 + 60_000), ItemAsk::Begin(_)));
}

#[test]
fn a_table_of_the_previous_patch_is_stale_and_blocks_its_key_for_the_backoff() {
    let mut books = Books::default();
    books.install(EN, &report(OLD, NEW, true), T0);
    assert_eq!(
        books.loads.status(),
        CatalogStatus::Stale,
        "the fallback is stale"
    );
    assert_eq!(books.loads.table_version(), Some(OLD));
    assert_eq!(books.manifest.version(), Some(NEW));
    // The next check of a stale table is the block of its key, not the TTL.
    assert_eq!(books.tick_due_after(T0), Some(60_000));
    assert_eq!(books.request(EN, T0 + 59_999), ItemAsk::Blocked);
    assert!(matches!(books.request(EN, T0 + 60_000), ItemAsk::Begin(_)));
}

#[test]
fn a_fallback_with_a_retry_after_waits_for_the_server() {
    let mut books = Books::default();
    let mut fallback = report(OLD, NEW, true);
    fallback.retry_after_ms = Some(300_000);
    books.install(EN, &fallback, T0);
    assert_eq!(books.tick_due_after(T0), Some(300_000));
    assert_eq!(books.request(EN, T0 + 299_999), ItemAsk::Blocked);
}

#[test]
fn the_newest_patch_replaces_the_fallback_and_ends_the_block() {
    let mut books = Books::default();
    books.install(EN, &report(OLD, NEW, true), T0);
    assert!(books.install(EN, &report(NEW, NEW, true), T0 + 60_000));
    assert_eq!(books.loads.status(), CatalogStatus::Ready);
    assert_eq!(books.loads.table_version(), Some(NEW));
    assert_eq!(books.tick_due_after(T0 + 60_000), None);
    assert_eq!(books.request(EN, T0 + 60_001), ItemAsk::Fresh);
}

#[test]
fn a_failure_keeps_the_table_stale_and_without_one_is_unavailable() {
    let mut books = Books::default();
    let first = books.begin(EN, T0);
    assert!(books.fail(first, &failure(Some(OLD), None), T0));
    assert_eq!(books.loads.status(), CatalogStatus::Unavailable);
    assert_eq!(
        books.manifest.version(),
        Some(OLD),
        "the failure still told the patch"
    );
    assert_eq!(books.tick_due_after(T0), Some(60_000));
    assert_eq!(books.request(EN, T0 + 59_999), ItemAsk::Blocked);

    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    let german = books.begin(DE, T0 + 1);
    assert!(books.fail(german, &failure(Some(OLD), None), T0 + 1));
    assert_eq!(books.loads.status(), CatalogStatus::Stale);
    assert_eq!(
        books.loads.table_locale().map(String::as_str),
        Some(EN),
        "the English table stays in use"
    );
    assert_eq!(books.tick_due_after(T0 + 1), Some(60_000));
    assert_eq!(books.request(DE, T0 + 60_000), ItemAsk::Blocked);
    assert!(matches!(books.request(DE, T0 + 60_001), ItemAsk::Begin(_)));
}

#[test]
fn the_block_belongs_to_the_patch_and_the_language_of_the_failure() {
    let mut books = Books::default();
    let first = books.begin(EN, T0);
    books.fail(first, &failure(Some(OLD), None), T0);
    assert!(
        matches!(books.request(DE, T0 + 1), ItemAsk::Begin(_)),
        "another language loads"
    );
    // The manifest moved: the old patch's block does not hold the new one.
    let mut books = Books::default();
    let first = books.begin(EN, T0);
    books.fail(first, &failure(Some(OLD), None), T0);
    let order = books.manifest.call();
    books.manifest.hear(order, &news(NEW), T0 + 1);
    assert!(matches!(books.request(EN, T0 + 2), ItemAsk::Begin(_)));
}

#[test]
fn a_failed_manifest_blocks_the_language_without_a_patch() {
    let mut books = Books::default();
    let first = books.begin(EN, T0);
    books.fail(first, &failure(None, Some(120_000)), T0);
    assert_eq!(books.manifest.version(), None);
    assert_eq!(books.loads.status(), CatalogStatus::Unavailable);
    // The manifest's own window and the failure's wait: the later one.
    assert_eq!(books.tick_due_after(T0), Some(120_000));
    assert_eq!(books.request(EN, T0 + 119_999), ItemAsk::Blocked);
    assert_eq!(
        books.request(EN, T0 + 120_000),
        ItemAsk::Begin(2),
        "the manifest is due"
    );
}

#[test]
fn while_the_manifest_is_due_the_host_is_asked_even_for_a_fresh_table() {
    // `load` runs `loadVersion` first: a recheck may name a new patch.
    let mut books = Books::default();
    let mut short = report(NEW, NEW, true);
    short.manifest.as_mut().unwrap().recheck_after_ms = Some(1_000);
    books.install(EN, &short, T0);
    assert_eq!(books.request(EN, T0 + 999), ItemAsk::Fresh);
    assert!(matches!(books.request(EN, T0 + 1_000), ItemAsk::Begin(_)));
    // An older host never says: nothing is due.
    let mut books = Books::default();
    books.install(
        EN,
        &ItemReport {
            version: None,
            manifest: None,
            evidence_complete: true,
            retry_after_ms: None,
            evidence_recheck_after_ms: None,
        },
        T0,
    );
    assert_eq!(books.request(EN, T0 + VERSION_TTL_MS - 1), ItemAsk::Fresh);
}

#[test]
fn a_failed_manifest_recheck_makes_the_table_stale_until_it_answers_again() {
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    let mut stale = report(OLD, OLD, true);
    stale.manifest = Some(ManifestNews {
        version: Some(OLD.to_owned()),
        stale: true,
        recheck_after_ms: Some(60_000),
    });
    let at = T0 + VERSION_TTL_MS;
    assert!(books.install(EN, &stale, at));
    assert_eq!(books.loads.status(), CatalogStatus::Stale);
    // Stale ignores the next check; the manifest's recheck decides.
    assert_eq!(books.tick_due_after(at), Some(60_000));
    assert!(
        matches!(books.request(EN, at + 60_000), ItemAsk::Begin(_)),
        "the manifest is due"
    );
}

#[test]
fn a_new_patch_heard_from_another_answer_makes_the_table_stale() {
    // ui/shared.js:231: `loadVersion` of the meta load names a newer patch.
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    let order = books.manifest.call();
    assert!(books.manifest.hear(order, &news(NEW), T0 + 1));
    books.loads.heard(&books.manifest);
    assert_eq!(books.loads.status(), CatalogStatus::Stale);
    assert_eq!(books.tick_due_after(T0 + 1), Some(0), "the next tick asks");
    // The same patch heard again changes nothing.
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    books.loads.heard(&books.manifest);
    assert_eq!(books.loads.status(), CatalogStatus::Ready);
}

#[test]
fn an_older_reply_never_names_an_older_patch_over_a_newer_one() {
    let mut manifest = Manifest::default();
    let old_call = manifest.call();
    let new_call = manifest.call();
    assert!(manifest.hear(new_call, &news(NEW), T0));
    assert!(
        !manifest.hear(old_call, &news(OLD), T0 + 1),
        "the slow old reply"
    );
    assert_eq!(manifest.version(), Some(NEW));
    let newest_call = manifest.call();
    assert!(
        manifest.hear(newest_call, &news(OLD), T0 + 2),
        "a newer call may"
    );
    assert_eq!(manifest.version(), Some(OLD));
}

#[test]
fn a_manifest_without_a_recheck_time_is_never_due() {
    let mut manifest = Manifest::default();
    assert!(!manifest.is_due(u64::MAX));
    let order = manifest.call();
    manifest.hear(
        order,
        &ManifestNews {
            version: Some(OLD.to_owned()),
            stale: false,
            recheck_after_ms: None,
        },
        T0,
    );
    assert!(!manifest.is_due(u64::MAX));
    assert_eq!(manifest.recheck_at_ms(), None);
}

#[test]
fn a_load_another_language_replaced_installs_nothing() {
    let mut books = Books::default();
    let german = books.begin(DE, T0);
    let english = books.begin(EN, T0 + 1);
    assert!(!books.answer(german, &report(OLD, OLD, true), T0 + 2));
    assert_eq!(books.loads.status(), CatalogStatus::Unavailable);
    assert!(books.loads.is_running(), "the newer load still runs");
    assert!(
        !books.fail(german, &failure(Some(OLD), None), T0 + 3),
        "nor fails anything"
    );
    assert!(books.answer(english, &report(OLD, OLD, true), T0 + 4));
    assert_eq!(books.loads.table_locale().map(String::as_str), Some(EN));
}

#[test]
fn a_load_whose_patch_the_manifest_moved_past_installs_nothing() {
    // `version === this.version` guard: a newer call told a newer patch while
    // this load ran.
    let mut books = Books::default();
    let load = books.begin(EN, T0);
    let older = books.manifest.call();
    let newer = books.manifest.call();
    books.manifest.hear(newer, &news(NEW), T0 + 1);
    books.manifest.hear(older, &news(OLD), T0 + 2);
    assert_eq!(
        books
            .loads
            .installed(load, &report(OLD, OLD, true), &books.manifest, T0 + 2),
        Installed::Overtaken
    );
    assert!(!books.loads.is_running(), "it is no longer on its way");
    assert!(matches!(books.request(EN, T0 + 3), ItemAsk::Begin(_)));
}

#[test]
fn the_tick_runs_the_load_rule_for_the_language_asked_for_last() {
    let mut books = Books::default();
    books.install(EN, &report(NEW, NEW, false), T0);
    assert_eq!(books.loads.tick(&books.manifest, T0 + 59_999), None);
    let generation = books
        .loads
        .tick(&books.manifest, T0 + 60_000)
        .expect("due after a minute");
    assert!(books.loads.is_current(generation));
    assert_eq!(
        books.loads.tick(&books.manifest, T0 + 60_000),
        None,
        "one runs"
    );
    books.answer(generation, &report(NEW, NEW, true), T0 + 60_000);
    assert_eq!(
        books.loads.tick(&books.manifest, T0 + 10 * VERSION_TTL_MS),
        None,
        "ready"
    );
}

#[test]
fn a_tick_for_a_table_of_another_language_than_the_one_asked_for_loads_that_one() {
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    let german = books.begin(DE, T0 + 1);
    books.fail(german, &failure(Some(OLD), None), T0 + 1);
    let retry = books
        .loads
        .tick(&books.manifest, T0 + 60_001)
        .expect("the stale table is retried");
    assert!(books.answer(retry, &report(OLD, OLD, true), T0 + 60_001));
    assert_eq!(books.loads.table_locale().map(String::as_str), Some(DE));
}

#[test]
fn a_report_of_an_older_host_lets_the_evidence_decide_and_keys_without_a_patch() {
    let mut books = Books::default();
    let bare = ItemReport {
        version: None,
        manifest: None,
        evidence_complete: false,
        retry_after_ms: None,
        evidence_recheck_after_ms: None,
    };
    assert!(!bare.is_fallback());
    books.install(EN, &bare, T0);
    assert_eq!(books.loads.status(), CatalogStatus::Partial);
    assert_eq!(books.manifest.version(), None);
    assert_eq!(books.request(EN, T0 + 1), ItemAsk::Fresh);
    assert_eq!(books.tick_due_after(T0), Some(60_000));
}

#[test]
fn a_table_set_by_hand_outdates_the_load_and_is_asked_for_by_the_first_tick_when_partial() {
    let mut loads = ItemLoads::<String>::default();
    let manifest = Manifest::default();
    let ItemAsk::Begin(running) = loads.request(EN.to_owned(), &manifest, T0) else {
        panic!("loads");
    };
    loads.set_by_hand(Some(OLD.to_owned()), false);
    assert!(!loads.is_current(running));
    assert_eq!(loads.status(), CatalogStatus::Partial);
    assert_eq!(loads.table_locale(), None);
    assert!(matches!(
        loads.request(EN.to_owned(), &manifest, T0),
        ItemAsk::Begin(_)
    ));
    let mut loads = ItemLoads::<String>::default();
    loads.set_by_hand(None, false);
    assert!(loads.tick_due_ms(&manifest).is_some_and(|due| due <= T0));
    loads.set_by_hand(None, true);
    assert_eq!(loads.status(), CatalogStatus::Ready);
    assert_eq!(loads.tick_due_ms(&manifest), None);
}

#[test]
fn only_a_cold_start_installs_the_table_of_the_predecessor() {
    // `!this.itemVersion && ...` (ui/shared.js:354-355): with a table in use a
    // load tries only the newest patch, so the predecessor's table the host
    // served is a failure of the newest patch.
    let mut books = Books::default();
    assert!(books.install(EN, &report(NEW, NEW, true), T0));
    let load = books.begin(DE, T0 + 1);
    let order = books.manifest.call();
    let fallback = report(OLD, NEW, true);
    books
        .manifest
        .hear(order, fallback.manifest.as_ref().unwrap(), T0 + 2);
    assert_eq!(
        books
            .loads
            .installed(load, &fallback, &books.manifest, T0 + 2),
        Installed::Refused
    );
    assert_eq!(books.loads.status(), CatalogStatus::Stale);
    assert_eq!(books.loads.table_version(), Some(NEW));
    assert_eq!(books.loads.table_locale().map(String::as_str), Some(EN));
    assert_eq!(
        books.request(DE, T0 + 2 + REVALIDATE_BACKOFF_MS - 1),
        ItemAsk::Blocked
    );
    assert!(matches!(
        books.request(DE, T0 + 2 + REVALIDATE_BACKOFF_MS),
        ItemAsk::Begin(_)
    ));

    // A cold start installs it, `stale`.
    let mut books = Books::default();
    assert!(books.install(EN, &report(OLD, NEW, true), T0));
    assert_eq!(books.loads.status(), CatalogStatus::Stale);
    assert_eq!(books.loads.table_version(), Some(OLD));
}

#[test]
fn a_request_after_the_manifest_window_does_not_join_a_load_asked_before() {
    // `load` resolves `loadVersion()` before its key (ui/shared.js:333-336):
    // after the window the patch may have moved, so the load of the old
    // window is overtaken by a new one, and requests of the new window share
    // their load.
    let mut books = Books::default();
    let mut short = report(OLD, OLD, true);
    short.manifest.as_mut().unwrap().recheck_after_ms = Some(1_000);
    books.install(EN, &short, T0);
    let mut books = Books {
        loads: ItemLoads::default(),
        manifest: books.manifest,
    };
    let old = books.begin(EN, T0 + 10);
    let new = books.begin(EN, T0 + 1_000);
    assert_ne!(old, new);
    assert_eq!(books.request(EN, T0 + 1_001), ItemAsk::Join(new));
    assert!(!books.answer(old, &report(OLD, OLD, true), T0 + 1_002));
    assert!(books.answer(new, &report(NEW, NEW, true), T0 + 1_003));
    assert_eq!(books.loads.table_version(), Some(NEW));
}

#[test]
fn the_next_check_is_the_end_of_the_evidence_check_when_the_host_names_it() {
    // `_itemNextCheck = evidence.revalidateAt || ...` (ui/shared.js:380).
    assert_eq!(evidence_next_check_ms(false, Some(30_000), T0), T0 + 30_000);
    assert_eq!(evidence_next_check_ms(true, Some(5), T0), T0 + 5);
    assert_eq!(
        evidence_next_check_ms(false, None, T0),
        next_check_ms(false, T0)
    );
    assert_eq!(
        evidence_next_check_ms(true, None, T0),
        next_check_ms(true, T0)
    );
    let mut books = Books::default();
    let mut partial = report(OLD, OLD, false);
    partial.evidence_recheck_after_ms = Some(30_000);
    books.install(DE, &partial, T0);
    assert_eq!(books.tick_due_after(T0), Some(30_000));
    assert_eq!(books.request(DE, T0 + 29_999), ItemAsk::Fresh);
    assert!(matches!(books.request(DE, T0 + 30_000), ItemAsk::Begin(_)));
}

#[test]
fn the_rows_of_a_new_table_keep_the_ids_it_lacks_with_their_own_patch() {
    // `this.items = { ...(this.items || {}), ...next.items }`.
    let held = json!({
        "1001": { "name": "Boots", "assetVersion": OLD },
        "3074": { "name": "Hydra (old)", "assetVersion": OLD },
        "2003": { "name": "Potion" },
    });
    let next = json!({ "3074": { "name": "Hydra", "assetVersion": NEW } });
    let merged = merge_item_rows(Some(&held), Some(OLD), &next);
    assert_eq!(
        merged["3074"],
        json!({ "name": "Hydra", "assetVersion": NEW })
    );
    assert_eq!(
        merged["1001"],
        json!({ "name": "Boots", "assetVersion": OLD })
    );
    assert_eq!(
        merged["2003"],
        json!({ "name": "Potion", "assetVersion": OLD }),
        "a narrow row names the patch of the table it came from"
    );
    assert_eq!(merge_item_rows(None, None, &next), next);
    assert_eq!(merge_item_rows(Some(&json!([])), Some(OLD), &next), next);
}

fn fixture_table(version: &str) -> companion_core::items::ItemDb {
    let mut fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/items-16.18.1.json"))
            .expect("the item fixture parses");
    fixture["dataDragon"]["version"] = json!(version);
    companion_core::items::ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        version,
        "en_US",
    )
    .expect("the fixture normalizes")
}

fn rift() -> companion_core::items::ItemContext {
    companion_core::items::ItemContext::from_json(&json!({ "mode": "RIFT", "mapId": 11 }))
}

#[test]
fn a_merged_table_keeps_historic_rows_that_its_rules_never_sell() {
    use companion_core::items::{Purpose, Reason};
    let held = fixture_table(OLD).with_versions(Some(OLD.to_owned()), Some(OLD.to_owned()));
    let mut rows = serde_json::to_value(fixture_table(NEW).items()).expect("rows");
    let (gone, _) = held
        .items()
        .iter()
        .find(|(id, _)| {
            held.availability(**id, &rift(), Purpose::Shop).reason == Reason::DirectPurchase
        })
        .map(|(id, item)| (*id, item.name.clone()))
        .expect("a sold row");
    rows.as_object_mut()
        .expect("a table")
        .remove(&gone.to_string());
    let next = companion_core::overlay::next_buy::item_db_from_replies(&rows, None)
        .expect("a table")
        .with_versions(Some(NEW.to_owned()), Some(NEW.to_owned()));
    let merged = next.merged_over(&held);
    assert_eq!(merged.items().len(), held.items().len());
    assert_eq!(
        merged.item(gone).map(|item| item.asset_version.as_str()),
        Some(OLD)
    );
    assert_eq!(
        merged.availability(gone, &rift(), Purpose::Shop).reason,
        Reason::AssetVersionMismatch
    );
    assert_eq!(merged.item_version(), Some(NEW));
}

#[test]
fn the_builds_table_of_merged_rows_sells_and_finds_only_the_installed_patch() {
    use companion_core::builds_model::item_db_from_catalog_at;
    use companion_core::items::{Purpose, Reason};
    let mut held = serde_json::to_value(fixture_table(OLD).items()).expect("rows");
    let next = serde_json::to_value(fixture_table(NEW).items()).expect("rows");
    let ids: Vec<String> = next.as_object().expect("a table").keys().cloned().collect();
    let gone = ids[0].clone();
    let mut next = next;
    next.as_object_mut().expect("a table").remove(&gone);
    held.as_object_mut()
        .expect("a table")
        .retain(|id, _| *id == gone);
    let merged = merge_item_rows(Some(&held), Some(OLD), &next);
    let db = item_db_from_catalog_at(&merged, NEW, Some(NEW), Default::default()).expect("a table");
    let gone: i64 = gone.parse().expect("an id");
    assert_eq!(
        db.item(gone).map(|item| item.asset_version.as_str()),
        Some(OLD)
    );
    assert_eq!(
        db.availability(gone, &rift(), Purpose::Shop).reason,
        Reason::AssetVersionMismatch
    );
    assert!(db.name_index().values().flatten().all(|id| *id != gone));
    assert_eq!(db.item_version(), Some(NEW));
    // A narrow row names its own patch when it carries one.
    let narrow = json!({
        "1001": { "name": "Boots", "gold": 300, "maps": { "11": true }, "assetVersion": OLD },
        "1004": { "name": "Faerie Charm", "gold": 200, "maps": { "11": true } },
    });
    let db = item_db_from_catalog_at(&narrow, NEW, Some(NEW), Default::default()).expect("a table");
    assert_eq!(
        db.item(1001).map(|item| item.asset_version.as_str()),
        Some(OLD)
    );
    assert_eq!(
        db.item(1004).map(|item| item.asset_version.as_str()),
        Some(NEW)
    );
}

#[test]
fn an_item_request_after_another_answer_named_the_new_patch_does_not_join_the_old_load() {
    // `load` joins `_itemLoads.get(version + ":" + locale)` only after
    // `loadVersion()` named the patch (ui/shared.js:335-350): once the meta
    // answer told V2, a request of the language whose V1 load still runs
    // starts the V2 load instead of joining one that can only be dropped.
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, false), T0);
    let at = T0 + REVALIDATE_BACKOFF_MS;
    let old = books.begin(EN, at);
    let old_call = books.manifest.call();
    let meta_call = books.manifest.call();
    assert!(books.manifest.hear(meta_call, &news(NEW), at + 1));
    books.loads.heard(&books.manifest);
    let new = match books.request(EN, at + 2) {
        ItemAsk::Begin(generation) => generation,
        other => panic!("the V2 request must load V2, got {other:?}"),
    };
    let new_call = books.manifest.call();
    // The old answer arrives first and is dropped; the new one installs.
    books.manifest.hear(old_call, &news(OLD), at + 3);
    assert_eq!(
        books
            .loads
            .installed(old, &report(OLD, OLD, true), &books.manifest, at + 3),
        Installed::Overtaken
    );
    books.manifest.hear(new_call, &news(NEW), at + 4);
    assert_eq!(
        books
            .loads
            .installed(new, &report(NEW, NEW, true), &books.manifest, at + 4),
        Installed::Table
    );
    assert_eq!(books.loads.table_version(), Some(NEW));

    // A request of the patch the running load was asked for joins it.
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, false), T0);
    let running = books.begin(EN, at);
    assert_eq!(books.request(EN, at + 1), ItemAsk::Join(running));
}
