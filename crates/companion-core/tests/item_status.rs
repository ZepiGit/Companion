//! Rules of the item half of `LolData` (`load`, ui/shared.js:331-396) and the
//! live-tick retry of the overlay (ui/overlay.js:753-761), one rule per test.
//! Every request runs the manifest step first, as `load` awaits
//! `loadVersion()`: the books here answer each manifest call at once with
//! what their host says (`companion_core::catalog_loads`). The JS scripts
//! themselves (`item-load-*` in the `overlay_next_buy` golden) run end to end
//! through the real loader in `crates/companion-backend/tests/item_freshness.rs`.

use companion_core::catalog_loads::{CatalogLoads, ItemStep, ManifestFailure};
use companion_core::item_status::{
    evidence_next_check_ms, failed_until_ms, merge_item_rows, next_check_ms, CatalogStatus,
    FailureReport, Installed, ItemAsk, ItemReport, Manifest, ManifestNews, REVALIDATE_BACKOFF_MS,
    VERSION_TTL_MS,
};
use serde_json::json;

const NEW: &str = "16.19.1";
const OLD: &str = "16.18.1";
const EN: &str = "en_US";
const DE: &str = "de_DE";
const T0: u64 = 1_000_000;

fn news_after(version: &str, recheck_after_ms: u64) -> ManifestNews {
    ManifestNews {
        version: Some(version.to_owned()),
        stale: false,
        recheck_after_ms: Some(recheck_after_ms),
        previous: None,
    }
}

fn news(version: &str) -> ManifestNews {
    news_after(version, VERSION_TTL_MS)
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

fn failure(retry_after_ms: Option<u64>) -> FailureReport {
    FailureReport {
        manifest: None,
        retry_after_ms,
    }
}

/// The consumer: the books, and what its host's manifest call answers.
struct Books {
    loads: CatalogLoads<String>,
    host: Result<ManifestNews, ManifestFailure>,
}

impl Default for Books {
    fn default() -> Self {
        Self {
            loads: CatalogLoads::default(),
            host: Ok(news(OLD)),
        }
    }
}

impl Books {
    /// `load()` of `locale` at `now`, the manifest call answered at once.
    fn step(&mut self, locale: &str, now: u64) -> ItemStep {
        match self.loads.ask_items(locale.to_owned(), now) {
            ItemStep::Waiting { number, call } => {
                let call = call.expect("nothing else asks the manifest");
                self.loads.manifest_answered(call, self.host.clone(), now);
                self.loads.take_items(number).expect("decided")
            }
            step => step,
        }
    }

    fn request(&mut self, locale: &str, now: u64) -> ItemAsk {
        match self.step(locale, now) {
            ItemStep::Ready(ask) => ask,
            other => panic!("the request must be decided, got {other:?}"),
        }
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
        self.installed(generation, report, now).is_table()
    }

    fn installed(&mut self, generation: u64, report: &ItemReport, now: u64) -> Installed {
        let manifest = self.loads.manifest().clone();
        self.loads
            .items_mut()
            .installed(generation, report, &manifest, now)
    }

    fn fail(&mut self, generation: u64, failure: &FailureReport, now: u64) -> bool {
        let manifest = self.loads.manifest().clone();
        self.loads
            .items_mut()
            .failed(generation, failure, &manifest, now)
    }

    /// Another load (the meta half) asks the manifest at `now`.
    fn manifest_asked(&mut self, now: u64) {
        if let companion_core::catalog_loads::MetaStep::Waiting {
            call: Some(call), ..
        } = self.loads.ask_meta(EN, now)
        {
            self.loads.manifest_answered(call, self.host.clone(), now);
        }
    }

    fn status(&self) -> CatalogStatus {
        self.loads.items().status()
    }

    fn tick_due_after(&self, now: u64) -> Option<u64> {
        self.loads
            .items()
            .tick_due_ms(self.loads.manifest())
            .map(|due| due.saturating_sub(now))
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
fn nothing_loaded_is_unavailable_and_the_first_request_asks_the_manifest_then_loads() {
    let mut books = Books::default();
    assert_eq!(books.status(), CatalogStatus::Unavailable);
    let ItemStep::Waiting {
        number,
        call: Some(call),
    } = books.loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("the first request asks the manifest");
    };
    assert!(books.loads.manifest_pending());
    books.loads.manifest_answered(call, Ok(news(OLD)), T0);
    assert_eq!(
        books.loads.take_items(number),
        Some(ItemStep::Ready(ItemAsk::Begin(1)))
    );
    assert_eq!(
        books.loads.items().load_of(1),
        Some((Some(OLD), true)),
        "cold: it may fall back"
    );
    assert_eq!(
        books.request(EN, T0),
        ItemAsk::Join(1),
        "the same key joins"
    );
}

#[test]
fn a_complete_table_of_the_newest_patch_is_ready_and_fresh_for_six_hours() {
    let mut books = Books::default();
    assert!(books.install(EN, &report(OLD, OLD, true), T0));
    assert_eq!(books.status(), CatalogStatus::Ready);
    assert_eq!(books.loads.items().table_version(), Some(OLD));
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
    books.install(EN, &report(OLD, OLD, false), T0);
    assert_eq!(books.status(), CatalogStatus::Partial);
    assert_eq!(books.tick_due_after(T0), Some(60_000));
    assert_eq!(books.request(EN, T0 + 59_999), ItemAsk::Fresh);
    assert!(matches!(books.request(EN, T0 + 60_000), ItemAsk::Begin(_)));
}

#[test]
fn a_table_of_the_previous_patch_is_stale_and_blocks_its_key_for_the_backoff() {
    let mut books = Books {
        host: Ok(news(NEW)),
        ..Books::default()
    };
    books.install(EN, &report(OLD, NEW, true), T0);
    assert_eq!(
        books.status(),
        CatalogStatus::Stale,
        "the fallback is stale"
    );
    assert_eq!(books.loads.items().table_version(), Some(OLD));
    assert_eq!(books.tick_due_after(T0), Some(60_000));
    assert_eq!(books.request(EN, T0 + 59_999), ItemAsk::Blocked);
    assert!(matches!(books.request(EN, T0 + 60_000), ItemAsk::Begin(_)));
}

#[test]
fn a_fallback_with_a_retry_after_waits_for_the_server() {
    let mut books = Books {
        host: Ok(news(NEW)),
        ..Books::default()
    };
    let mut fallback = report(OLD, NEW, true);
    fallback.retry_after_ms = Some(300_000);
    books.install(EN, &fallback, T0);
    assert_eq!(books.tick_due_after(T0), Some(300_000));
    assert_eq!(books.request(EN, T0 + 299_999), ItemAsk::Blocked);
}

#[test]
fn the_newest_patch_replaces_the_fallback_and_ends_the_block() {
    let mut books = Books {
        host: Ok(news(NEW)),
        ..Books::default()
    };
    books.install(EN, &report(OLD, NEW, true), T0);
    assert!(books.install(EN, &report(NEW, NEW, true), T0 + 60_000));
    assert_eq!(books.status(), CatalogStatus::Ready);
    assert_eq!(books.loads.items().table_version(), Some(NEW));
    assert_eq!(books.request(EN, T0 + 60_001), ItemAsk::Fresh);
}

#[test]
fn a_failure_keeps_the_table_stale_and_without_one_is_unavailable() {
    let mut books = Books::default();
    let first = books.begin(EN, T0);
    assert!(books.fail(first, &failure(None), T0));
    assert_eq!(books.status(), CatalogStatus::Unavailable);
    assert_eq!(books.tick_due_after(T0), Some(60_000));
    assert_eq!(books.request(EN, T0 + 59_999), ItemAsk::Blocked);

    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    let german = books.begin(DE, T0 + 1);
    assert!(books.fail(german, &failure(None), T0 + 1));
    assert_eq!(books.status(), CatalogStatus::Stale);
    assert_eq!(
        books.loads.items().table_locale().map(String::as_str),
        Some(EN)
    );
    assert_eq!(books.request(DE, T0 + 60_000), ItemAsk::Blocked);
    assert!(matches!(books.request(DE, T0 + 60_001), ItemAsk::Begin(_)));
}

#[test]
fn the_block_belongs_to_the_patch_and_the_language_of_the_failure() {
    let mut books = Books {
        host: Ok(news_after(OLD, 1_000)),
        ..Books::default()
    };
    let first = books.begin(EN, T0);
    books.fail(first, &failure(None), T0);
    assert!(
        matches!(books.request(DE, T0 + 1), ItemAsk::Begin(_)),
        "another language loads"
    );
    // The manifest moved: the old patch's block does not hold the new one.
    books.host = Ok(news(NEW));
    assert!(matches!(books.request(EN, T0 + 1_000), ItemAsk::Begin(_)));
}

#[test]
fn a_failed_manifest_blocks_the_language_and_fails_every_request_inside_its_window() {
    // `loadVersion()` rejects without a manifest; `load` blocks
    // `this.version + ":" + locale` (ui/shared.js:388-394), and until the
    // window opens again every request rejects at once (`_versionError`).
    let mut books = Books {
        host: Err(ManifestFailure {
            error: "versions.json: CDN HTTP 503".to_owned(),
            retry_after_ms: Some(120_000),
            recheck_after_ms: Some(120_000),
        }),
        ..Books::default()
    };
    assert_eq!(
        books.step(EN, T0),
        ItemStep::Failed("versions.json: CDN HTTP 503".to_owned())
    );
    assert_eq!(books.loads.manifest().version(), None);
    assert_eq!(books.status(), CatalogStatus::Unavailable);
    assert_eq!(books.tick_due_after(T0), Some(120_000));
    assert_eq!(
        books.loads.ask_items(EN.to_owned(), T0 + 119_999),
        ItemStep::Failed("versions.json: CDN HTTP 503".to_owned()),
        "no manifest call inside the window"
    );
    assert!(!books.loads.manifest_pending());
    books.host = Ok(news(OLD));
    assert!(matches!(books.request(EN, T0 + 120_000), ItemAsk::Begin(_)));
}

#[test]
fn a_failed_manifest_recheck_serves_the_known_patch_and_makes_the_table_stale() {
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    let at = T0 + VERSION_TTL_MS;
    books.host = Err(ManifestFailure {
        error: "versions.json: CDN HTTP 503".to_owned(),
        retry_after_ms: None,
        recheck_after_ms: Some(60_000),
    });
    let generation = books.begin(EN, at);
    assert_eq!(
        books.loads.manifest().version(),
        Some(OLD),
        "the known patch serves"
    );
    assert!(books.loads.manifest().is_stale());
    assert_eq!(books.status(), CatalogStatus::Stale);
    assert!(books.answer(generation, &report(OLD, OLD, true), at));
    assert_eq!(books.status(), CatalogStatus::Stale, "the recheck failed");
    assert_eq!(books.tick_due_after(at), Some(60_000));
}

#[test]
fn a_new_patch_named_by_another_manifest_call_makes_the_table_stale() {
    // ui/shared.js:231: `loadVersion` of the meta load names a newer patch.
    let mut books = Books {
        host: Ok(news_after(OLD, 1_000)),
        ..Books::default()
    };
    books.install(EN, &report(OLD, OLD, true), T0);
    books.host = Ok(news(NEW));
    books.manifest_asked(T0 + 1_000);
    assert_eq!(books.status(), CatalogStatus::Stale);
    assert_eq!(
        books.tick_due_after(T0 + 1_000),
        Some(0),
        "the next tick asks"
    );
}

#[test]
fn an_older_answer_never_names_an_older_patch_over_a_newer_one() {
    let mut manifest = Manifest::default();
    assert!(manifest.needs_check(T0), "nothing heard yet");
    let old_call = manifest.call();
    let new_call = manifest.call();
    assert!(manifest.hear(new_call, &news(NEW), T0));
    assert!(!manifest.needs_check(T0));
    assert!(
        !manifest.hear(old_call, &news(OLD), T0 + 1),
        "the slow old answer"
    );
    assert_eq!(manifest.version(), Some(NEW));
}

#[test]
fn a_load_of_a_language_no_longer_asked_for_installs_nothing() {
    let mut books = Books::default();
    let german = books.begin(DE, T0);
    let english = books.begin(EN, T0 + 1);
    assert!(!books.answer(german, &report(OLD, OLD, true), T0 + 2));
    assert_eq!(books.status(), CatalogStatus::Unavailable);
    assert!(
        books.loads.items().is_running(),
        "the newer load still runs"
    );
    let german = books.begin(DE, T0 + 3);
    assert_eq!(books.request(EN, T0 + 4), ItemAsk::Join(english));
    assert!(
        !books.fail(german, &failure(None), T0 + 5),
        "nor fails anything"
    );
    assert!(books.answer(english, &report(OLD, OLD, true), T0 + 6));
    assert_eq!(
        books.loads.items().table_locale().map(String::as_str),
        Some(EN)
    );
}

#[test]
fn back_to_a_language_whose_load_runs_joins_that_load() {
    // `_itemLoads` keeps every key on its way (ui/shared.js:348-350): EN, DE
    // and EN again of one patch joins the first EN load, which installs when
    // it ends; the DE load counts no more.
    let mut books = Books::default();
    let english = books.begin(EN, T0);
    let german = books.begin(DE, T0 + 1);
    assert_eq!(
        books.request(EN, T0 + 2),
        ItemAsk::Join(english),
        "no third load"
    );
    assert!(books.answer(english, &report(OLD, OLD, true), T0 + 3));
    assert_eq!(
        books.loads.items().table_locale().map(String::as_str),
        Some(EN)
    );
    assert_eq!(
        books.installed(german, &report(OLD, OLD, true), T0 + 4),
        Installed::Overtaken
    );
    assert!(!books.loads.items().is_running());
}

#[test]
fn a_load_whose_patch_the_manifest_moved_past_installs_nothing() {
    // `version === this.version` guard: another manifest call named a newer
    // patch while this load ran.
    let mut books = Books {
        host: Ok(news_after(OLD, 1_000)),
        ..Books::default()
    };
    let load = books.begin(EN, T0);
    books.host = Ok(news(NEW));
    books.manifest_asked(T0 + 1_000);
    assert_eq!(
        books.installed(load, &report(OLD, OLD, true), T0 + 1_001),
        Installed::Overtaken
    );
    assert!(
        !books.loads.items().is_running(),
        "it is no longer on its way"
    );
    assert!(matches!(books.request(EN, T0 + 1_002), ItemAsk::Begin(_)));
}

#[test]
fn an_item_request_after_another_manifest_call_named_the_new_patch_does_not_join_the_old_load() {
    // `_itemLoads.get(version + ":" + locale)` after `loadVersion()`
    // (ui/shared.js:335-350): the V1 load is not joined by the V2 request.
    let mut books = Books {
        host: Ok(news_after(OLD, 1_000)),
        ..Books::default()
    };
    let old = books.begin(EN, T0);
    books.host = Ok(news(NEW));
    books.manifest_asked(T0 + 1_000);
    let new = books.begin(EN, T0 + 1_001);
    assert_ne!(old, new);
    assert_eq!(
        books.installed(old, &report(OLD, OLD, true), T0 + 1_002),
        Installed::Overtaken
    );
    assert!(books.answer(new, &report(NEW, NEW, true), T0 + 1_003));
    assert_eq!(books.loads.items().table_version(), Some(NEW));
}

#[test]
fn the_tick_runs_the_load_rule_for_the_language_asked_for_last() {
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, false), T0);
    assert_eq!(books.loads.tick(T0 + 59_999), None);
    let Some(ItemStep::Ready(ItemAsk::Begin(generation))) = books.loads.tick(T0 + 60_000) else {
        panic!("due after a minute");
    };
    assert!(books.loads.items().is_current(generation));
    assert_eq!(books.loads.tick(T0 + 60_000), None, "one runs");
    books.answer(generation, &report(OLD, OLD, true), T0 + 60_000);
    assert_eq!(books.loads.tick(T0 + 60_001), None, "ready");
}

#[test]
fn a_tick_for_a_table_of_another_language_than_the_one_asked_for_loads_that_one() {
    let mut books = Books::default();
    books.install(EN, &report(OLD, OLD, true), T0);
    let german = books.begin(DE, T0 + 1);
    books.fail(german, &failure(None), T0 + 1);
    let Some(ItemStep::Ready(ItemAsk::Begin(retry))) = books.loads.tick(T0 + 60_001) else {
        panic!("the stale table is retried");
    };
    assert!(books.answer(retry, &report(OLD, OLD, true), T0 + 60_001));
    assert_eq!(
        books.loads.items().table_locale().map(String::as_str),
        Some(DE)
    );
}

#[test]
fn a_table_set_by_hand_outdates_the_loads_and_is_asked_for_by_the_first_tick_when_partial() {
    let mut books = Books::default();
    let running = books.begin(EN, T0);
    books
        .loads
        .items_mut()
        .set_by_hand(Some(OLD.to_owned()), false);
    assert!(!books.loads.items().is_current(running));
    assert_eq!(books.status(), CatalogStatus::Partial);
    assert!(matches!(books.request(EN, T0), ItemAsk::Begin(_)));
}

#[test]
fn only_a_load_begun_without_a_table_may_take_the_predecessor() {
    // `!this.itemVersion && ...` when the task starts (ui/shared.js:354-355):
    // the load asks `allowFallback: false` with a table in use, and a
    // predecessor's table an older host served anyway is a failure of the
    // newest patch.
    let mut books = Books {
        host: Ok(news(NEW)),
        ..Books::default()
    };
    assert!(books.install(EN, &report(NEW, NEW, true), T0));
    let load = books.begin(DE, T0 + 1);
    assert_eq!(books.loads.items().load_of(load), Some((Some(NEW), false)));
    assert_eq!(
        books.installed(load, &report(OLD, NEW, true), T0 + 2),
        Installed::Refused
    );
    assert_eq!(books.status(), CatalogStatus::Stale);
    assert_eq!(books.loads.items().table_version(), Some(NEW));
    assert_eq!(
        books.loads.items().table_locale().map(String::as_str),
        Some(EN)
    );
    assert_eq!(
        books.request(DE, T0 + 2 + REVALIDATE_BACKOFF_MS - 1),
        ItemAsk::Blocked
    );
    assert!(matches!(
        books.request(DE, T0 + 2 + REVALIDATE_BACKOFF_MS),
        ItemAsk::Begin(_)
    ));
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
fn rows_without_an_installed_patch_are_judged_by_the_patch_most_of_them_name() {
    // A historic row that sorts first does not pin the table to its patch.
    use companion_core::builds_model::item_db_from_catalog_at;
    let mut rows = serde_json::to_value(fixture_table(NEW).items()).expect("rows");
    let first = rows
        .as_object()
        .expect("a table")
        .values()
        .next()
        .cloned()
        .expect("a row");
    let mut historic = first;
    historic["assetVersion"] = json!(OLD);
    rows.as_object_mut()
        .expect("a table")
        .insert("1".to_owned(), historic);
    let db = item_db_from_catalog_at(&rows, NEW, None, Default::default()).expect("a table");
    assert_eq!(db.items().keys().next(), Some(&1));
    assert_eq!(db.item_version(), Some(NEW));
    assert_eq!(db.rules_patch(), Some(NEW));
}
