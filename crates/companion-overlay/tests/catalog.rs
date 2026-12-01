//! Oracle for the item catalog the next-buy panel prices with: what the host is
//! asked for, that champion-bound items see their champion table, and that the
//! table follows the client language without a slow old answer overwriting a
//! newer one (ui/overlay.js:74-75 reloads on every `locale` event).
//!
//! The host is a fake that records its calls and answers from a table, with a
//! gate per locale to hold an answer back.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use companion_core::item_status::ManifestNews;
use companion_core::items::ItemDb;
use companion_core::overlay::item_diff::view::AssetVersions;
use companion_core::overlay::next_buy::{item_db_from_replies, CatalogStatus, NextBuyModel, View};
use companion_core::prefs::PrefStore;
use companion_overlay::catalog::{
    asset_versions_of, load_item_db, CatalogSync, Clock, Followed, ItemCatalog, LoadTicket,
    SystemClock,
};
use companion_overlay::writes::WriteHost;
use serde_json::{json, Value};
use tokio::sync::Notify;

fn preview_fixture() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/companion-core/tests/fixtures/items-preview-16.18.1.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("preview catalog exists"))
        .expect("preview catalog is JSON")
}

fn preview_items() -> Value {
    let fixture = preview_fixture();
    let db = ItemDb::from_data_dragon(
        &fixture["dataDragon"],
        Some(&fixture["evidence"]),
        "16.18.1",
        "en_US",
    )
    .expect("the preview catalog normalizes");
    serde_json::to_value(db.items()).expect("items serialize")
}

/// The table in German: one name differs, which is all the tests read.
fn german_items() -> Value {
    let mut items = preview_items();
    items["6653"]["name"] = json!("Liandrys Qual");
    items
}

fn champions() -> Value {
    json!({ "version": "16.18.1", "champions": { "103": { "slug": "Ahri" } }, "runes": {}, "spells": {} })
}

#[derive(Default)]
struct FakeHost {
    calls: Mutex<Vec<(String, Value)>>,
    /// `get_item_db` replies by requested locale ("" for none).
    items: Mutex<HashMap<String, Value>>,
    meta: Mutex<Option<Result<Value, String>>>,
    /// Locales whose item answer waits for the gate.
    gates: Mutex<HashMap<String, Arc<Notify>>>,
    /// Locales whose next item request fails.
    failing: Mutex<HashSet<String>>,
    /// The error text of a failing item request, when it is not the plain
    /// "host busy" of an older host.
    failure_text: Mutex<Option<String>>,
    /// `get_static_meta` answers served one per call before `meta`.
    meta_queue: Mutex<std::collections::VecDeque<Result<Value, String>>>,
    /// When set, the next `get_static_meta` answer waits for this gate.
    meta_gate: Mutex<Option<Arc<Notify>>>,
    /// The patch the manifest call names; unset, the first item or meta
    /// answer's manifest, else 16.18.1.
    manifest: Mutex<Option<Result<Value, String>>>,
    /// When set, the next manifest answer waits for this gate.
    manifest_gate: Mutex<Option<Arc<Notify>>>,
}

impl FakeHost {
    /// The answer of `get_data_dragon_version`.
    fn manifest_answer(&self) -> Result<Value, String> {
        if let Some(answer) = self.manifest.lock().expect("manifest").clone() {
            return answer;
        }
        let items = self.items.lock().expect("items");
        let named = items
            .values()
            .find_map(|reply| reply["manifestVersion"].as_str().map(str::to_owned))
            .or_else(|| {
                let text = self.failure_text.lock().expect("failure text").clone()?;
                let error = serde_json::from_str::<Value>(&text).ok()?;
                error["manifestVersion"].as_str().map(str::to_owned)
            })
            .or_else(|| {
                self.meta_queue
                    .lock()
                    .expect("meta queue")
                    .iter()
                    .chain(self.meta.lock().expect("meta").iter())
                    .find_map(|answer| match answer {
                        Ok(meta) => meta["manifestVersion"].as_str().map(str::to_owned),
                        Err(text) => serde_json::from_str::<Value>(text)
                            .ok()
                            .and_then(|error| error["manifestVersion"].as_str().map(str::to_owned)),
                    })
            })
            .unwrap_or_else(|| "16.18.1".to_owned());
        Ok(
            json!({ "manifestVersion": named, "manifestStale": false, "manifestRecheckAfterMs": 21_600_000 }),
        )
    }

    fn names_manifest(&self, version: &str) {
        self.names_manifest_for(version, 21_600_000);
    }

    /// The manifest call names `version` and asks again after `recheck_ms`.
    fn names_manifest_for(&self, version: &str, recheck_ms: u64) {
        *self.manifest.lock().expect("manifest") = Some(Ok(
            json!({ "manifestVersion": version, "manifestStale": false, "manifestRecheckAfterMs": recheck_ms }),
        ));
    }
}

/// A catalog that heard the manifest name `version` at `now`, so its requests
/// are decided at once.
fn knowing_at(version: &str, now: Duration) -> ItemCatalog {
    let catalog = ItemCatalog::new();
    catalog.manifest_told(
        ManifestNews {
            version: Some(version.to_owned()),
            stale: false,
            recheck_after_ms: Some(6 * 3600 * 1000),
            previous: None,
        },
        now,
    );
    catalog
}

/// [`knowing_at`] the time of the clock [`CatalogSync::new`] reads.
fn knowing(version: &str) -> ItemCatalog {
    knowing_at(version, SystemClock.now())
}

impl FakeHost {
    fn new() -> Arc<Self> {
        let host = Arc::new(Self::default());
        host.items
            .lock()
            .expect("items")
            .insert(String::new(), preview_items());
        *host.meta.lock().expect("meta") = Some(Ok(champions()));
        host
    }

    fn answers(&self, locale: &str, items: Value) {
        self.items
            .lock()
            .expect("items")
            .insert(locale.to_owned(), items);
    }

    fn holds_back(&self, locale: &str) -> Arc<Notify> {
        let gate = Arc::new(Notify::new());
        self.gates
            .lock()
            .expect("gates")
            .insert(locale.to_owned(), Arc::clone(&gate));
        gate
    }

    fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().expect("calls").clone()
    }

    async fn until_asked(&self, command: &str, locale: &str) {
        for _ in 0..400 {
            if self.calls().iter().any(|(name, args)| {
                name == command && args["locale"].as_str().unwrap_or("") == locale
            }) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the host was never asked for {command} {locale}");
    }
}

impl WriteHost for FakeHost {
    fn invoke(
        &self,
        command: &'static str,
        args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        self.calls
            .lock()
            .expect("calls")
            .push((command.to_owned(), args.clone()));
        let locale = args["locale"].as_str().unwrap_or("").to_owned();
        match command {
            "get_data_dragon_version" => {
                let gate = self.manifest_gate.lock().expect("manifest gate").take();
                let answer = self.manifest_answer();
                Box::pin(async move {
                    if let Some(gate) = gate {
                        gate.notified().await;
                    }
                    answer
                })
            }
            "get_item_db" => {
                let gate = self.gates.lock().expect("gates").get(&locale).cloned();
                let failing = self.failing.lock().expect("failing").remove(&locale);
                let failure = self
                    .failure_text
                    .lock()
                    .expect("failure text")
                    .clone()
                    .unwrap_or_else(|| "host busy".to_owned());
                let reply = self
                    .items
                    .lock()
                    .expect("items")
                    .get(&locale)
                    .cloned()
                    .ok_or_else(|| format!("no table for {locale:?}"));
                Box::pin(async move {
                    if let Some(gate) = gate {
                        gate.notified().await;
                    }
                    if failing {
                        return Err(failure);
                    }
                    reply
                })
            }
            "get_static_meta" => {
                let queued = self.meta_queue.lock().expect("meta queue").pop_front();
                let reply = queued.unwrap_or_else(|| {
                    self.meta
                        .lock()
                        .expect("meta")
                        .clone()
                        .unwrap_or_else(|| Err("no meta".to_owned()))
                });
                let gate = self.meta_gate.lock().expect("meta gate").take();
                Box::pin(async move {
                    if let Some(gate) = gate {
                        gate.notified().await;
                    }
                    reply
                })
            }
            other => {
                let other = other.to_owned();
                Box::pin(async move { Err(format!("unexpected command {other}")) })
            }
        }
    }
}

fn target_name(catalog: &ItemCatalog) -> String {
    let db = catalog.get().expect("a table is installed");
    db.item(6653).expect("Liandry's").name.clone()
}

#[tokio::test]
async fn the_loader_asks_for_the_items_and_the_champions_of_the_locale() {
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    load_item_db(&*host, Some("de_DE")).await.expect("loads");
    let mut calls = host.calls();
    calls.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        calls,
        vec![
            (
                "get_item_db".to_owned(),
                json!({ "locale": "de_DE", "withStatus": true })
            ),
            (
                "get_static_meta".to_owned(),
                json!({ "locale": "de_DE", "withStatus": true })
            ),
        ]
    );

    let host = FakeHost::new();
    load_item_db(&*host, None).await.expect("loads");
    assert!(
        host.calls()
            .iter()
            .all(|(_, args)| args == &json!({ "withStatus": true })),
        "without a locale the host picks its own"
    );
}

/// A prefs store whose default build is the single item 3089.
fn rabadon_build() -> PrefStore {
    PrefStore::with_snapshot(
        "overlay",
        [(
            "builds_v2",
            json!({
                "default": { "builds": [{ "name": "x", "items": [3089], "off": [] }], "active": 0 },
                "perChamp": {},
            })
            .to_string(),
        )],
    )
}

fn live_of(champion_id: i64, champion: &str) -> Value {
    json!({
        "inGame": true, "mode": "RIFT", "gameMode": "CLASSIC", "queueId": 420, "mapId": 11,
        "championId": champion_id, "champion": champion, "gold": 900, "items": [], "gameTime": 360,
    })
}

fn view_of(db: &ItemDb, live: &Value) -> View {
    NextBuyModel::build(Some(live), Some(db), &rabadon_build()).view
}

#[tokio::test]
async fn a_champion_bound_item_is_legal_for_its_champion_only() {
    // shared.js:706-708 — `requiredChampion` is compared with the slug of the
    // live champion in `LolData.champs`, which the overlay takes from
    // `get_static_meta`.
    let host = FakeHost::new();
    let mut items = preview_items();
    items["3089"]["requiredChampion"] = json!("Ahri");
    host.answers("", items);
    let loaded = load_item_db(&*host, None).await.expect("loads");
    assert_eq!(loaded.meta_error, None);

    match view_of(&loaded.db, &live_of(103, "Ahri")) {
        View::Rows { target, .. } => assert_eq!(target.name, "Rabadon's Deathcap"),
        other => panic!("Ahri may buy her item, got {other:?}"),
    }
    match view_of(&loaded.db, &live_of(222, "Jinx")) {
        View::Note(text) => assert!(
            text.ends_with("saved build: item data not verified"),
            "{text}"
        ),
        other => panic!("Jinx may not buy it, got {other:?}"),
    }
}

#[tokio::test]
async fn without_the_champion_table_bound_items_stay_illegal_and_the_loader_says_why() {
    let host = FakeHost::new();
    let mut items = preview_items();
    items["3089"]["requiredChampion"] = json!("Ahri");
    host.answers("", items);
    *host.meta.lock().expect("meta") = Some(Err("meta unavailable".to_owned()));
    let loaded = load_item_db(&*host, None)
        .await
        .expect("the items still load");
    assert_eq!(loaded.meta_error.as_deref(), Some("meta unavailable"));
    assert!(matches!(
        view_of(&loaded.db, &live_of(103, "Ahri")),
        View::Note(_)
    ));
    // Everything else is priced as usual.
    assert!(loaded.db.item(6653).is_some());
}

#[tokio::test]
async fn the_champion_patch_of_the_meta_reply_reaches_the_asset_versions() {
    // shared.js:645 — portraits are named after `metaVersion || version`; the
    // champion snapshot can be older than the item one.
    let host = FakeHost::new();
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": "16.17.9", "champions": { "103": { "slug": "Ahri" } }, "runes": {}, "spells": {}
    })));
    let loaded = load_item_db(&*host, None).await.expect("loads");
    assert_eq!(
        asset_versions_of(&loaded.db),
        AssetVersions {
            item_version: Some("16.18.1".to_owned()),
            version: Some("16.18.1".to_owned()),
            meta_version: Some("16.17.9".to_owned()),
        }
    );

    // No meta reply, no champion patch; the other two stay.
    *host.meta.lock().expect("meta") = Some(Err("meta unavailable".to_owned()));
    let loaded = load_item_db(&*host, None).await.expect("loads");
    let versions = asset_versions_of(&loaded.db);
    assert_eq!(versions.meta_version, None);
    assert_eq!(versions.version.as_deref(), Some("16.18.1"));

    // A reply without a usable version names no patch either.
    for version in [json!(""), json!(null), json!(16)] {
        *host.meta.lock().expect("meta") = Some(Ok(json!({ "version": version, "champions": {} })));
        let loaded = load_item_db(&*host, None).await.expect("loads");
        assert_eq!(asset_versions_of(&loaded.db).meta_version, None);
    }
}

fn patches(item: &str, latest: &str, meta: &str) -> AssetVersions {
    let some = |patch: &str| Some(patch.to_owned()).filter(|patch| !patch.is_empty());
    AssetVersions {
        item_version: some(item),
        version: some(latest),
        meta_version: some(meta),
    }
}

#[test]
fn a_catalog_nobody_told_knows_no_patch() {
    assert_eq!(
        ItemCatalog::new().asset_versions(),
        AssetVersions::default()
    );
}

#[tokio::test]
async fn an_installed_table_tells_the_catalog_its_patches() {
    let host = FakeHost::new();
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": "16.17.9", "champions": {}, "runes": {}, "spells": {}
    })));
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    sync.follow(None).await.expect("loads");
    assert_eq!(
        sync.catalog().asset_versions(),
        patches("16.18.1", "16.18.1", "16.17.9")
    );

    // A table set by hand is no different.
    let catalog = ItemCatalog::new();
    catalog.set(
        load_item_db(&*FakeHost::new(), None)
            .await
            .expect("loads")
            .db,
    );
    assert_eq!(
        catalog.asset_versions(),
        patches("16.18.1", "16.18.1", "16.18.1")
    );
}

#[tokio::test]
async fn a_failing_item_table_still_leaves_the_champion_patch_of_the_meta_reply() {
    // The host answered the champion table; the item table failed. The patch
    // of what did arrive is known, the table is not.
    let host = FakeHost::new();
    host.items.lock().expect("items").clear();
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": "16.17.9", "champions": { "103": { "slug": "Ahri" } }, "runes": {}, "spells": {}
    })));
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    assert!(sync.follow(None).await.is_err());
    assert!(sync.catalog().get().is_none(), "no table was installed");
    assert_eq!(
        sync.catalog().asset_versions(),
        patches("", "16.18.1", "16.17.9"),
        "the champion patch survives the failed item load, the manifest's is known"
    );
}

#[tokio::test]
async fn a_failed_reload_forgets_no_patch() {
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.answers("en_US", preview_items());
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": "16.17.9", "champions": {}, "runes": {}, "spells": {}
    })));
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    sync.follow(None).await.expect("loads");
    let before = sync.catalog().asset_versions();
    assert_eq!(before, patches("16.18.1", "16.18.1", "16.17.9"));

    // The next locale fails and its meta reply names no patch.
    host.failing
        .lock()
        .expect("failing")
        .insert("de_DE".to_owned());
    *host.meta.lock().expect("meta") = Some(Err("meta unavailable".to_owned()));
    assert!(sync.follow(Some("de_DE".to_owned())).await.is_err());
    assert_eq!(sync.catalog().asset_versions(), before);

    // A new answer replaces a patch it names.
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": "16.18.1", "champions": {}, "runes": {}, "spells": {}
    })));
    sync.follow(Some("en_US".to_owned())).await.expect("loads");
    assert_eq!(
        sync.catalog().asset_versions(),
        patches("16.18.1", "16.18.1", "16.18.1")
    );
}

#[tokio::test]
async fn an_outdated_failure_teaches_the_catalog_nothing() {
    let host = FakeHost::new();
    host.answers("en_US", preview_items());
    host.failing
        .lock()
        .expect("failing")
        .insert("de_DE".to_owned());
    host.answers("de_DE", german_items());
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": "16.17.9", "champions": {}, "runes": {}, "spells": {}
    })));
    let sync = CatalogSync::new(knowing("16.18.1"), host);
    let old = sync.request(Some("de_DE".to_owned())).expect("loads");
    let _newest = sync.request(Some("en_US".to_owned())).expect("loads");
    assert!(sync.load(&old).await.is_err());
    assert_eq!(
        sync.catalog().asset_versions(),
        patches("", "16.18.1", ""),
        "a load that a newer request replaced is not heard"
    );
}

#[tokio::test]
async fn an_answer_that_names_a_patch_but_holds_no_champions_still_tells_it() {
    // The patch is the answer's, the table is not: a reply without a champion
    // object fails the champion side, and the items still install.
    let host = FakeHost::new();
    *host.meta.lock().expect("meta") = Some(Ok(json!({ "version": "16.17.9" })));
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    assert_eq!(
        sync.follow(None).await,
        Ok(Followed::Installed {
            meta_error: Some("get_static_meta answered no champion table".to_owned())
        })
    );
    assert!(sync.catalog().champions().is_none());
    assert_eq!(
        sync.catalog().asset_versions(),
        patches("16.18.1", "16.18.1", "16.17.9")
    );
}

#[tokio::test]
async fn a_champion_answer_that_a_newer_request_replaced_tells_no_patch() {
    // The champion load of the first request is outdated by the second, which
    // asks for another language; the answer it still gets must not reach the
    // catalog, patch included.
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": "16.17.9", "champions": {}, "runes": {}, "spells": {}
    })));
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    let old = sync.request(Some("de_DE".to_owned())).expect("loads");
    let _newest = sync.request(Some("en_US".to_owned())).expect("loads");
    sync.load(&old).await.expect("the old load runs");
    assert_eq!(
        sync.catalog().asset_versions().meta_version,
        None,
        "the replaced champion answer told nothing"
    );
}

#[test]
fn a_patch_told_by_hand_is_kept_and_an_empty_one_tells_nothing() {
    let catalog = ItemCatalog::new();
    catalog.note_asset_versions(patches("", "16.18.1", ""));
    assert_eq!(catalog.asset_versions(), patches("", "16.18.1", ""));
    catalog.note_asset_versions(AssetVersions {
        item_version: Some(String::new()),
        version: Some(String::new()),
        meta_version: Some("16.17.9".to_owned()),
    });
    assert_eq!(
        catalog.asset_versions(),
        patches("", "16.18.1", "16.17.9"),
        "an empty patch does not wipe a known one"
    );
}

#[tokio::test]
async fn a_failing_item_table_is_an_error() {
    let host = FakeHost::new();
    host.items.lock().expect("items").clear();
    assert!(load_item_db(&*host, None).await.is_err());
    host.answers("", json!({}));
    assert!(
        load_item_db(&*host, None).await.is_err(),
        "an empty table is no catalog"
    );
}

#[tokio::test]
async fn a_new_locale_replaces_the_table() {
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());

    assert_eq!(
        sync.follow(None).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");

    assert_eq!(
        sync.follow(Some("de_DE".to_owned())).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(target_name(sync.catalog()), "Liandrys Qual");
    assert!(host.calls().contains(&(
        "get_item_db".to_owned(),
        json!({ "locale": "de_DE", "withStatus": true, "allowFallback": false, "version": "16.18.1" })
    )));
}

#[tokio::test]
async fn the_same_locale_loads_once() {
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    sync.follow(Some("de_DE".to_owned())).await.expect("loads");
    let asked = host.calls().len();
    assert_eq!(
        sync.follow(Some("de_DE".to_owned())).await,
        Ok(Followed::Unchanged)
    );
    assert_eq!(host.calls().len(), asked, "no second request");
}

#[tokio::test]
async fn a_slow_older_answer_never_overwrites_a_newer_one() {
    // de_DE is asked first and answers last. Its table must be dropped, or the
    // panel would show the old language until the next change.
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.answers("en_US", preview_items());
    let gate = host.holds_back("de_DE");
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());

    let slow = tokio::spawn({
        let sync = sync.clone();
        async move { sync.follow(Some("de_DE".to_owned())).await }
    });
    host.until_asked("get_item_db", "de_DE").await;

    assert_eq!(
        sync.follow(Some("en_US".to_owned())).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");

    gate.notify_one();
    assert_eq!(slow.await.expect("task"), Ok(Followed::Outdated));
    assert_eq!(
        target_name(sync.catalog()),
        "Liandry's Torment",
        "the stale German table was installed over the newer one"
    );
}

#[tokio::test]
async fn a_failed_load_is_tried_again_by_an_event_for_the_same_locale_after_the_backoff() {
    // `load` returns while `_itemFailedUntil` of the same key lasts, for an
    // event as for a tick (ui/shared.js:344-347).
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.failing
        .lock()
        .expect("failing")
        .insert("de_DE".to_owned());
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host, clock.clone());

    assert_eq!(
        sync.follow(Some("de_DE".to_owned())).await,
        Err("host busy".to_owned())
    );
    assert!(sync.catalog().get().is_none());
    clock.advance(BACKOFF - Duration::from_secs(1));
    assert_eq!(
        sync.follow(Some("de_DE".to_owned())).await,
        Ok(Followed::Unchanged),
        "inside the backoff the event asks nobody"
    );
    clock.advance(Duration::from_secs(1));
    assert_eq!(
        sync.follow(Some("de_DE".to_owned())).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(target_name(sync.catalog()), "Liandrys Qual");
}

#[tokio::test]
async fn a_table_set_by_hand_outdates_the_loads_in_flight() {
    let catalog = knowing("16.18.1");
    let ticket = catalog
        .request(None, Duration::ZERO)
        .expect("the first request loads");
    catalog.set(
        load_item_db(&*FakeHost::new(), None)
            .await
            .expect("loads")
            .db,
    );
    let late = load_item_db(&*FakeHost::new(), None)
        .await
        .expect("loads")
        .db;
    assert!(!catalog.finish_load(&ticket, late, Duration::ZERO));

    // The locale of a hand-set table is unknown, so the same request loads
    // again, and a load that is still the newest installs.
    let ticket = catalog
        .request(None, Duration::ZERO)
        .expect("a table set by hand forgets what was requested");
    let fresh = load_item_db(&*FakeHost::new(), None)
        .await
        .expect("loads")
        .db;
    assert!(catalog.finish_load(&ticket, fresh, Duration::ZERO));
}

#[tokio::test]
async fn the_order_of_the_events_decides_not_the_order_the_tasks_start() {
    // The client reports de_DE, then en_US. The tasks that fetch the tables may
    // start in either order on a multi-thread runtime; the request, which takes
    // the generation, is made at the event, without an await in between.
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.answers("en_US", preview_items());
    let sync = CatalogSync::new(ItemCatalog::new(), host);

    let first = sync
        .request(Some("de_DE".to_owned()))
        .expect("a new locale loads");
    let second = sync
        .request(Some("en_US".to_owned()))
        .expect("a new locale loads");

    // The tasks run swapped: the later event first, the earlier one after it.
    assert_eq!(
        sync.load(&second).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(sync.load(&first).await, Ok(Followed::Outdated));
    assert_eq!(
        target_name(sync.catalog()),
        "Liandry's Torment",
        "the older event won because its task started last"
    );

    // And the other way round: the older task runs first and is replaced.
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.answers("en_US", preview_items());
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    let first = sync.request(Some("de_DE".to_owned())).expect("loads");
    let second = sync.request(Some("en_US".to_owned())).expect("loads");
    assert_eq!(
        sync.load(&first).await,
        Ok(Followed::Outdated),
        "the older load is outdated the moment the newer request exists"
    );
    assert_eq!(
        sync.load(&second).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");
}

#[tokio::test]
async fn the_requests_that_wait_for_the_manifest_share_one_call_whichever_task_runs_first() {
    // `_versionLoading` is one promise for every `load()` that awaits it; the
    // first task to run makes the call, the other waits for its answer.
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.answers("en_US", preview_items());
    let gate = Arc::new(Notify::new());
    *host.manifest_gate.lock().expect("manifest gate") = Some(Arc::clone(&gate));
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    let first = sync.request(Some("de_DE".to_owned())).expect("loads");
    let second = sync.request(Some("en_US".to_owned())).expect("loads");
    assert!(first.waits_for_the_manifest() && second.waits_for_the_manifest());
    let later = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&second).await }
    });
    host.until_asked("get_data_dragon_version", "").await;
    let earlier = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&first).await }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    gate.notify_one();
    assert_eq!(
        later.await.expect("task"),
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(earlier.await.expect("task"), Ok(Followed::Outdated));
    let manifest_calls = host
        .calls()
        .iter()
        .filter(|(name, _)| name == "get_data_dragon_version")
        .count();
    assert_eq!(manifest_calls, 1);
    assert_eq!(
        item_calls(&host),
        1,
        "the overtaken German request fetched nothing"
    );
}

#[tokio::test]
async fn a_waiting_ticket_finds_its_decision_after_the_call_already_completed() {
    // The decisions are recorded when the manifest answers, and they stay
    // until the ticket reads them: a task that resumes only after the call
    // completed still finds the load it was given (ui/shared.js keeps the
    // task promise, so awaiting it after settlement still resolves).
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.answers("en_US", preview_items());
    let gate = Arc::new(Notify::new());
    *host.manifest_gate.lock().expect("manifest gate") = Some(Arc::clone(&gate));
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    let first = sync.request(Some("de_DE".to_owned())).expect("loads");
    let second = sync.request(Some("en_US".to_owned())).expect("loads");
    assert!(second.waits_for_the_manifest());
    let running = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&first).await }
    });
    host.until_asked("get_data_dragon_version", "").await;
    gate.notify_one();
    assert_eq!(
        running.await.expect("task"),
        Ok(Followed::Outdated),
        "the first language was overtaken once the manifest named the patch"
    );
    // The English decision was recorded with the answer. Only now does its
    // task look it up.
    assert_eq!(
        sync.load(&second).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");
    assert_eq!(
        item_calls(&host),
        1,
        "the overtaken language fetched nothing"
    );
}

#[tokio::test]
async fn the_manifest_patch_is_known_before_either_table_answers() {
    // `this.version` is set when `loadVersion()` resolves, before `load()`
    // and `loadMeta()` fetch (ui/shared.js:226): the panels name their
    // images after it while both tables are still on their way.
    let host = FakeHost::new();
    host.names_manifest(NEW);
    let items_gate = host.holds_back("");
    let meta_gate = Arc::new(Notify::new());
    *host.meta_gate.lock().expect("meta gate") = Some(Arc::clone(&meta_gate));
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    let ticket = sync.request(None).expect("loads");
    let load = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&ticket).await }
    });
    host.until_asked("get_item_db", "").await;
    host.until_asked("get_static_meta", "").await;
    assert_eq!(sync.catalog().asset_versions(), patches("", NEW, ""));
    items_gate.notify_one();
    meta_gate.notify_one();
    load.await.expect("the load ends").ok();
}

#[tokio::test]
async fn a_load_decides_after_the_manifest_whether_it_may_fall_back() {
    // `previous = !this.itemVersion && ...` and `!this.metaVersion && ...`
    // are read when the task starts, after `loadVersion()` (ui/shared.js:
    // 354-355, 500-501): the old load of the language that installs while
    // the manifest is asked makes the load of the new patch warm.
    let host = FakeHost::new();
    host.names_manifest_for(OLD, 1_000);
    host.answers("en_US", envelope(preview_items(), OLD, OLD, true));
    *host.meta.lock().expect("meta") = Some(Ok(meta_answer(OLD, OLD)));
    let english_gate = host.holds_back("en_US");
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    let first = sync.request(Some("en_US".to_owned())).expect("loads");
    let cold = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&first).await }
    });
    host.until_asked("get_item_db", "en_US").await;
    for _ in 0..400 {
        if sync.catalog().champions().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    // The window is over: the same language asks the manifest, which names
    // the new patch and is held back while the old table installs.
    clock.advance(Duration::from_secs(1));
    host.names_manifest(NEW);
    host.answers("en_US", envelope(newest_patch_items(), NEW, NEW, true));
    *host.meta.lock().expect("meta") = Some(Ok(meta_answer(NEW, NEW)));
    host.gates.lock().expect("gates").clear();
    let manifest_gate = Arc::new(Notify::new());
    *host.manifest_gate.lock().expect("manifest gate") = Some(Arc::clone(&manifest_gate));
    let again = sync
        .request(Some("en_US".to_owned()))
        .expect("asks the manifest");
    assert!(again.waits_for_the_manifest());
    let warm = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&again).await }
    });
    for _ in 0..400 {
        let asked = host
            .calls()
            .iter()
            .filter(|(name, _)| name == "get_data_dragon_version")
            .count();
        if asked == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    english_gate.notify_one();
    assert_eq!(
        cold.await.expect("task"),
        Ok(Followed::Installed { meta_error: None }),
        "the old load still counts: the new key is not decided yet"
    );
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");
    manifest_gate.notify_one();
    assert_eq!(
        warm.await.expect("task"),
        Ok(Followed::Installed { meta_error: None })
    );
    let calls = host.calls();
    let new_patch: Vec<&Value> = calls
        .iter()
        .filter(|(_, args)| args["version"] == NEW)
        .map(|(_, args)| args)
        .collect();
    assert_eq!(
        new_patch,
        [
            &json!({ "locale": "en_US", "withStatus": true, "allowFallback": false, "version": NEW }),
            &json!({ "locale": "en_US", "withStatus": true, "allowFallback": false, "version": NEW }),
        ]
    );
}

#[tokio::test]
async fn a_request_for_the_locale_already_asked_for_makes_no_ticket() {
    let catalog = knowing("16.18.1");
    assert!(catalog
        .request(Some("de_DE".to_owned()), Duration::ZERO)
        .is_some());
    assert!(
        catalog
            .request(Some("de_DE".to_owned()), Duration::ZERO)
            .is_none(),
        "the same locale is loaded once"
    );
    assert!(catalog
        .request(Some("en_US".to_owned()), Duration::ZERO)
        .is_some());
    assert!(
        catalog
            .request(Some("de_DE".to_owned()), Duration::ZERO)
            .is_some(),
        "going back to the first locale is a new request"
    );
}

#[tokio::test]
async fn an_outdated_failure_does_not_forget_the_newer_request() {
    let host = FakeHost::new();
    host.answers("en_US", preview_items());
    host.failing
        .lock()
        .expect("failing")
        .insert("de_DE".to_owned());
    host.answers("de_DE", german_items());
    let sync = CatalogSync::new(knowing("16.18.1"), host);

    let old = sync.request(Some("de_DE".to_owned())).expect("loads");
    let newest = sync.request(Some("en_US".to_owned())).expect("loads");
    assert_eq!(sync.load(&old).await, Err("host busy".to_owned()));
    assert!(
        sync.request(Some("en_US".to_owned())).is_none(),
        "the failed older load must not make the newest request look unasked"
    );
    assert_eq!(
        sync.load(&newest).await,
        Ok(Followed::Installed { meta_error: None })
    );
}

/// The clock the retry backoff reads, moved by the test.
struct TestClock(Mutex<Duration>);

impl TestClock {
    fn at(start: Duration) -> Arc<Self> {
        Arc::new(Self(Mutex::new(start)))
    }

    fn advance(&self, by: Duration) {
        *self.0.lock().expect("clock") += by;
    }
}

impl Clock for TestClock {
    fn now(&self) -> Duration {
        *self.0.lock().expect("clock")
    }
}

const BACKOFF: Duration = Duration::from_secs(60);

fn item_calls(host: &FakeHost) -> usize {
    host.calls()
        .iter()
        .filter(|(name, _)| name == "get_item_db")
        .count()
}

/// A sync whose first load for `locale` has failed, at the clock's time zero
/// plus an hour, so no start-up value of the clock hides a backoff.
async fn failed_once(
    locale: Option<&str>,
) -> (CatalogSync, Arc<FakeHost>, Arc<TestClock>, LoadTicket) {
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.failing
        .lock()
        .expect("failing")
        .insert(locale.unwrap_or("").to_owned());
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    let ticket = sync
        .request(locale.map(str::to_owned))
        .expect("the first request loads");
    assert_eq!(
        sync.load(&ticket).await,
        Err("host busy".to_owned()),
        "the first load fails"
    );
    (sync, host, clock, ticket)
}

#[tokio::test]
async fn a_live_tick_retries_a_failed_load_only_after_the_backoff() {
    // ui/overlay.js:753-761 with REVALIDATE_BACKOFF_MS = 60 s (ui/shared.js:160).
    let (sync, host, clock, _) = failed_once(None).await;
    assert_eq!(item_calls(&host), 1);

    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(
        sync.on_live(true).is_none(),
        "a tick inside the backoff asks nobody"
    );
    assert_eq!(item_calls(&host), 1);

    clock.advance(Duration::from_secs(1));
    let ticket = sync
        .on_live(true)
        .expect("the first tick after the backoff retries");
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(item_calls(&host), 2);
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");
}

#[tokio::test]
async fn a_success_ends_the_retries() {
    let (sync, host, clock, _) = failed_once(None).await;
    clock.advance(BACKOFF);
    let ticket = sync.on_live(true).expect("retries");
    sync.load(&ticket).await.expect("loads");

    for _ in 0..3 {
        clock.advance(Duration::from_secs(6 * 3600));
        assert!(sync.on_live(true).is_none(), "the table is current");
    }
    assert_eq!(item_calls(&host), 2, "no further request after the success");
}

#[tokio::test]
async fn a_tick_outside_a_game_never_retries() {
    let (sync, host, clock, _) = failed_once(None).await;
    clock.advance(BACKOFF * 10);
    assert!(sync.on_live(false).is_none());
    assert_eq!(item_calls(&host), 1);
    assert!(
        sync.on_live(true).is_some(),
        "the same tick in a game retries"
    );
}

#[tokio::test]
async fn a_tick_retries_for_the_locale_asked_for_last() {
    let (sync, _host, clock, _) = failed_once(Some("de_DE")).await;
    clock.advance(BACKOFF);
    let ticket = sync.on_live(true).expect("retries");
    assert_eq!(ticket.locale(), Some("de_DE"));
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(target_name(sync.catalog()), "Liandrys Qual");
}

#[tokio::test]
async fn a_tick_does_not_start_a_second_load_while_one_runs() {
    let host = FakeHost::new();
    let gate = host.holds_back("");
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    let ticket = sync.request(None).expect("loads");
    let running = tokio::spawn({
        let sync = sync.clone();
        let ticket = ticket.clone();
        async move { sync.load(&ticket).await }
    });
    host.until_asked("get_item_db", "").await;

    clock.advance(BACKOFF * 10);
    assert!(
        sync.on_live(true).is_none(),
        "the table is on its way, however long it takes"
    );
    gate.notify_one();
    assert_eq!(
        running.await.expect("task"),
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(item_calls(&host), 1);
}

#[tokio::test]
async fn a_table_that_could_not_follow_the_locale_is_retried() {
    // English is installed; the switch to German fails. The old table stays
    // on screen, and a later tick asks for German again (JS: the item status
    // is `stale`, the load is retried after the backoff).
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(None).await.expect("English loads");
    host.failing
        .lock()
        .expect("failing")
        .insert("de_DE".to_owned());
    assert!(sync.follow(Some("de_DE".to_owned())).await.is_err());
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");

    assert!(sync.on_live(true).is_none(), "not before the backoff");
    clock.advance(BACKOFF);
    let ticket = sync.on_live(true).expect("retries German");
    assert_eq!(ticket.locale(), Some("de_DE"));
    sync.load(&ticket).await.expect("loads");
    assert_eq!(target_name(sync.catalog()), "Liandrys Qual");
}

#[tokio::test]
async fn a_failed_retry_waits_for_a_whole_backoff_from_its_own_failure() {
    let (sync, host, clock, _) = failed_once(None).await;
    clock.advance(BACKOFF);
    let ticket = sync.on_live(true).expect("retries");
    // The second attempt takes 30 s and fails too.
    host.failing.lock().expect("failing").insert(String::new());
    clock.advance(Duration::from_secs(30));
    assert!(sync.load(&ticket).await.is_err());

    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(
        sync.on_live(true).is_none(),
        "the backoff runs from the failure, not from the attempt"
    );
    clock.advance(Duration::from_secs(1));
    assert!(sync.on_live(true).is_some());
}

#[tokio::test]
async fn a_table_set_by_hand_ends_the_retries_of_a_failed_load() {
    let (sync, host, clock, _) = failed_once(None).await;
    sync.catalog().set(table_of("Liandry's Torment"));
    clock.advance(BACKOFF * 10);
    assert!(sync.on_live(true).is_none(), "the table is there");
    assert_eq!(item_calls(&host), 1);
}

#[tokio::test]
async fn a_catalog_nobody_asked_for_is_asked_by_the_first_tick() {
    let host = FakeHost::new();
    let clock = TestClock::at(Duration::ZERO);
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock);
    let ticket = sync.on_live(true).expect("no table, no load, no failure");
    assert_eq!(ticket.locale(), None, "the host picks its own locale");
    assert!(sync.on_live(true).is_none(), "and the load is running now");
}

#[tokio::test]
async fn an_outdated_failure_leaves_no_backoff_for_the_newest_load() {
    let host = FakeHost::new();
    host.answers("de_DE", german_items());
    host.failing
        .lock()
        .expect("failing")
        .insert("de_DE".to_owned());
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(
        knowing_at("16.18.1", Duration::from_secs(3600)),
        host,
        clock.clone(),
    );
    let old = sync.request(Some("de_DE".to_owned())).expect("loads");
    let newest = sync.request(None).expect("loads");
    assert!(sync.load(&old).await.is_err());
    clock.advance(BACKOFF * 10);
    assert!(
        sync.on_live(true).is_none(),
        "the newest load is still running; the old failure is not its failure"
    );
    sync.load(&newest).await.expect("loads");
    assert!(sync.on_live(true).is_none());
}

/// The table the host serves when the optional evidence (CommunityDragon)
/// answered only in part: an empty slot is what the backend installs for a
/// 404.
fn items_with_evidence(plugin: bool, catalog: bool) -> Value {
    let fixture = preview_fixture();
    let mut evidence = fixture["evidence"].clone();
    if !plugin {
        evidence["plugin"] = json!([]);
    }
    if !catalog {
        evidence["catalog"] = json!({});
    }
    let db = ItemDb::from_data_dragon(&fixture["dataDragon"], Some(&evidence), "16.18.1", "en_US")
        .expect("the preview catalog normalizes");
    serde_json::to_value(db.items()).expect("items serialize")
}

fn mayhem_live() -> Value {
    json!({
        "inGame": true, "mode": "MAYHEM", "gameMode": "KIWI", "queueId": 2400, "mapId": 12,
        "championId": 103, "champion": "Ahri", "gold": 900, "items": [], "gameTime": 360,
    })
}

/// Whether the panel names a target in a Mayhem game: it does when the variant
/// is verified, and shows the note when the evidence is missing.
fn mayhem_shows_target(catalog: &ItemCatalog) -> bool {
    let db = catalog.get().expect("a table is installed");
    matches!(view_of(&db, &mayhem_live()), View::Rows { .. })
}

/// A sync that loaded the table the host serves for the default locale, an
/// hour into the test clock.
async fn loaded_with(items: Value) -> (CatalogSync, Arc<FakeHost>, Arc<TestClock>) {
    let host = FakeHost::new();
    host.answers("", items);
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(None).await.expect("the table loads");
    (sync, host, clock)
}

#[tokio::test]
async fn a_partial_catalog_is_retried_until_it_is_complete() {
    // The evidence feed answered 404 once: the table installs, but its Mayhem
    // and Arena targets stay locked. ui/overlay.js:753-761 asks again when the
    // item status is `partial`, a minute after the load (ui/shared.js:379-380).
    let (sync, host, clock) = loaded_with(items_with_evidence(true, false)).await;
    assert_eq!(sync.catalog().status(), CatalogStatus::Partial);
    assert!(
        !mayhem_shows_target(sync.catalog()),
        "without the catalog evidence the Mayhem build is unverified"
    );
    assert_eq!(item_calls(&host), 1);

    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(sync.on_live(true).is_none(), "a tick before the minute");
    assert_eq!(item_calls(&host), 1);

    // The feed is back when the first tick after the minute asks again. The
    // answer is held back: the partial table has to stay in use meanwhile.
    host.answers("", items_with_evidence(true, true));
    let gate = host.holds_back("");
    clock.advance(Duration::from_secs(1));
    let ticket = sync.on_live(true).expect("the first tick after the minute");
    let retry = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&ticket).await }
    });
    host.until_asked("get_item_db", "").await;
    assert_eq!(sync.catalog().status(), CatalogStatus::Partial);
    assert_eq!(
        target_name(sync.catalog()),
        "Liandry's Torment",
        "the table in use stays installed while the retry runs"
    );
    assert!(
        sync.on_live(true).is_none(),
        "no second request while one runs"
    );
    gate.notify_one();
    assert_eq!(
        retry.await.expect("task"),
        Ok(Followed::Installed { meta_error: None })
    );

    assert_eq!(sync.catalog().status(), CatalogStatus::Ready);
    assert!(
        mayhem_shows_target(sync.catalog()),
        "the complete evidence unlocks the Mayhem target"
    );
    for _ in 0..3 {
        clock.advance(Duration::from_secs(6 * 3600));
        assert!(
            sync.on_live(true).is_none(),
            "a complete catalog ends the retries"
        );
    }
    assert_eq!(item_calls(&host), 2);
}

#[tokio::test]
async fn a_catalog_that_stays_partial_waits_a_minute_from_each_load() {
    let (sync, host, clock) = loaded_with(items_with_evidence(false, true)).await;
    clock.advance(BACKOFF);
    let ticket = sync.on_live(true).expect("a minute after the load");
    // The second answer takes 30 s and is partial as well.
    clock.advance(Duration::from_secs(30));
    sync.load(&ticket).await.expect("loads");
    assert_eq!(sync.catalog().status(), CatalogStatus::Partial);

    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(
        sync.on_live(true).is_none(),
        "the minute runs from the load that finished, not from the tick that asked"
    );
    clock.advance(Duration::from_secs(1));
    assert!(sync.on_live(true).is_some());
    assert_eq!(item_calls(&host), 2);
}

#[tokio::test]
async fn a_failed_retry_keeps_the_partial_table_and_backs_off_from_the_failure() {
    let (sync, host, clock) = loaded_with(items_with_evidence(true, false)).await;
    clock.advance(BACKOFF);
    let ticket = sync.on_live(true).expect("retries");
    host.failing.lock().expect("failing").insert(String::new());
    clock.advance(Duration::from_secs(30));
    assert!(sync.load(&ticket).await.is_err());
    assert_eq!(sync.catalog().status(), CatalogStatus::Stale);
    assert_eq!(
        target_name(sync.catalog()),
        "Liandry's Torment",
        "the usable table stays"
    );

    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(sync.on_live(true).is_none());
    host.answers("", items_with_evidence(true, true));
    clock.advance(Duration::from_secs(1));
    let ticket = sync.on_live(true).expect("a minute after the failure");
    sync.load(&ticket).await.expect("loads");
    assert_eq!(sync.catalog().status(), CatalogStatus::Ready);
    assert!(sync.on_live(true).is_none());
}

#[tokio::test]
async fn a_partial_catalog_is_not_retried_outside_a_game() {
    let (sync, host, clock) = loaded_with(items_with_evidence(true, false)).await;
    clock.advance(BACKOFF * 10);
    assert!(sync.on_live(false).is_none());
    assert_eq!(item_calls(&host), 1);
    assert!(sync.on_live(true).is_some(), "the same tick in a game asks");
}

#[tokio::test]
async fn only_both_parts_of_the_evidence_make_the_catalog_ready() {
    // ui/shared.js:277: complete = plugin rows and a catalog with ItemData.
    for (plugin, catalog, status) in [
        (true, true, CatalogStatus::Ready),
        (true, false, CatalogStatus::Partial),
        (false, true, CatalogStatus::Partial),
        (false, false, CatalogStatus::Partial),
    ] {
        let (sync, _, _) = loaded_with(items_with_evidence(plugin, catalog)).await;
        assert_eq!(
            sync.catalog().status(),
            status,
            "plugin {plugin}, catalog {catalog}"
        );
    }
}

#[test]
fn a_catalog_without_a_table_is_unavailable() {
    assert_eq!(ItemCatalog::new().status(), CatalogStatus::Unavailable);
}

/// What a competing call of `ItemCatalog` does while another thread sits
/// between the generation check and the install.
fn blocked_until_the_claim_ends(compete: impl FnOnce(ItemCatalog) + Send + 'static) {
    let catalog = knowing("16.18.1");
    let old = catalog
        .request(Some("de_DE".to_owned()), Duration::ZERO)
        .expect("loads");
    let claim = catalog
        .claim(&old)
        .expect("the load is still the newest, so it may install");

    let (done, finished) = std::sync::mpsc::channel();
    let competitor = std::thread::spawn({
        let catalog = catalog.clone();
        move || {
            compete(catalog);
            done.send(()).expect("the test is waiting");
        }
    });
    assert!(
        finished.recv_timeout(Duration::from_millis(300)).is_err(),
        "a competing call got through between the check and the install"
    );

    claim.install(table_of("Liandrys Qual"), Duration::ZERO);
    finished
        .recv_timeout(Duration::from_secs(10))
        .expect("the competitor runs once the claim ends");
    competitor.join().expect("competitor");
    assert_eq!(
        target_name(&catalog),
        "Liandry's Torment",
        "the competitor came last, so its table is the one that stays"
    );
}

fn table_of(name: &str) -> ItemDb {
    let mut items = preview_items();
    items["6653"]["name"] = json!(name);
    item_db_from_replies(&items, Some(&champions())).expect("the table normalizes")
}

#[test]
fn between_the_check_and_the_install_no_newer_request_can_start() {
    // The old answer passes the generation check; a newer request that
    // started now would have outdated it, and the old table would then be
    // installed over the newer one. Holding the claim keeps the request out
    // until the install is done.
    blocked_until_the_claim_ends(|catalog| {
        let newer = catalog
            .request(Some("en_US".to_owned()), Duration::ZERO)
            .expect("a new locale");
        assert!(catalog.finish_load(&newer, table_of("Liandry's Torment"), Duration::ZERO));
    });
}

#[test]
fn between_the_check_and_the_install_no_table_can_be_set() {
    blocked_until_the_claim_ends(|catalog| catalog.set(table_of("Liandry's Torment")));
}

// The load status of the host (`withStatus`).

const NEW: &str = "16.19.1";
const OLD: &str = "16.18.1";

/// The `get_item_db` answer of a host asked `withStatus`: `items` of patch
/// `version`, the manifest naming `manifest`.
fn envelope(items: Value, version: &str, manifest: &str, complete: bool) -> Value {
    let mut envelope = json!({
        "items": items,
        "version": version,
        "manifestVersion": manifest,
        "manifestStale": false,
        "manifestRecheckAfterMs": 6 * 3600 * 1000,
        "evidenceComplete": complete,
    });
    if version != manifest {
        envelope["fallbackError"] = json!(format!("CDN HTTP 404: {manifest}/item.json"));
    }
    envelope
}

/// The preview table as the predecessor's: every item of patch `OLD`, and the
/// target renamed so the test sees which table is in use.
fn previous_patch_items() -> Value {
    let mut items = preview_items();
    items["6653"]["name"] = json!("Liandry's Torment (16.18)");
    items
}

/// The preview table of the newest patch.
fn newest_patch_items() -> Value {
    let mut items = preview_items();
    for item in items.as_object_mut().expect("a table").values_mut() {
        item["assetVersion"] = json!(NEW);
    }
    items
}

#[tokio::test]
async fn the_host_is_asked_for_the_load_status_of_both_tables() {
    let host = FakeHost::new();
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    sync.follow(Some("de_DE".to_owned())).await.ok();
    let calls = host.calls();
    assert_eq!(
        calls[0],
        ("get_data_dragon_version".to_owned(), json!({})),
        "the manifest first"
    );
    for (name, args) in &calls[1..] {
        assert_eq!(
            args,
            &json!({ "locale": "de_DE", "withStatus": true, "version": "16.18.1" }),
            "{name}"
        );
    }
    assert_eq!(calls.len(), 3);
}

#[tokio::test]
async fn a_table_of_the_previous_patch_reads_stale_and_a_tick_asks_again_after_the_backoff() {
    // ui/shared.js:378-382: a fallback is `stale`, its key is blocked for the
    // backoff, and the live tick asks again after it (ui/overlay.js:753-761).
    let host = FakeHost::new();
    host.answers("", envelope(previous_patch_items(), OLD, NEW, true));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    assert_eq!(
        sync.follow(None).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(sync.catalog().status(), CatalogStatus::Stale);
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment (16.18)");
    assert_eq!(
        sync.catalog().asset_versions(),
        patches(OLD, NEW, OLD),
        "the item icons fall back to the table's patch, the newest patch is known"
    );

    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(sync.on_live(true).is_none(), "not inside the backoff");
    assert_eq!(item_calls(&host), 1);
    clock.advance(Duration::from_secs(1));
    assert!(
        sync.on_live(true).is_some(),
        "the fallback is asked for again"
    );
}

#[tokio::test]
async fn after_the_recovery_the_newest_patch_is_in_use_without_a_restart() {
    let host = FakeHost::new();
    host.answers("", envelope(previous_patch_items(), OLD, NEW, true));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(None).await.expect("the predecessor loads");

    host.answers("", envelope(newest_patch_items(), NEW, NEW, true));
    clock.advance(BACKOFF);
    let ticket = sync.on_live(true).expect("the tick after the backoff");
    assert_eq!(
        sync.load(&ticket).await,
        Ok(Followed::Installed { meta_error: None })
    );
    assert_eq!(sync.catalog().status(), CatalogStatus::Ready);
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");
    let db = sync.catalog().get().expect("a table");
    assert_eq!(db.item_version(), Some(NEW));
    assert_eq!(db.version(), Some(NEW));
    for _ in 0..3 {
        clock.advance(Duration::from_secs(6 * 3600));
        assert!(
            sync.on_live(true).is_none(),
            "the newest table needs nothing"
        );
    }
}

#[tokio::test]
async fn a_failed_retry_of_a_fallback_keeps_the_table_stale_and_waits_another_backoff() {
    let host = FakeHost::new();
    host.answers("", envelope(previous_patch_items(), OLD, NEW, true));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(None).await.expect("the predecessor loads");
    clock.advance(BACKOFF);
    host.failing.lock().expect("failing").insert(String::new());
    *host.failure_text.lock().expect("failure text") = Some(
        json!({ "error": "CDN HTTP 503", "manifestVersion": NEW, "manifestStale": false, "manifestRecheckAfterMs": 21_000_000 })
            .to_string(),
    );
    let ticket = sync.on_live(true).expect("retries");
    assert_eq!(
        sync.load(&ticket).await,
        Err("CDN HTTP 503".to_owned()),
        "the error text of before"
    );
    assert_eq!(sync.catalog().status(), CatalogStatus::Stale);
    assert_eq!(
        target_name(sync.catalog()),
        "Liandry's Torment (16.18)",
        "the table stays"
    );
    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(sync.on_live(true).is_none());
    clock.advance(Duration::from_secs(1));
    assert!(sync.on_live(true).is_some());
}

#[tokio::test]
async fn a_failed_item_load_still_tells_the_newest_manifest_patch() {
    // ui/shared.js:222-226 sets `LolData.version` before the table is asked
    // for; the item icons need it when the table never arrives (shared.js:431).
    let host = FakeHost::new();
    host.failing.lock().expect("failing").insert(String::new());
    *host.failure_text.lock().expect("failure text") = Some(
        json!({ "error": "CDN HTTP 503", "manifestVersion": NEW, "manifestStale": false, "manifestRecheckAfterMs": 21_000_000 })
            .to_string(),
    );
    *host.meta.lock().expect("meta") = Some(Err("meta unavailable".to_owned()));
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    assert_eq!(sync.follow(None).await, Err("CDN HTTP 503".to_owned()));
    assert!(sync.catalog().get().is_none());
    assert_eq!(sync.catalog().status(), CatalogStatus::Unavailable);
    assert_eq!(
        sync.catalog().asset_versions(),
        patches("", NEW, ""),
        "the newest patch is known without any table"
    );
}

#[tokio::test]
async fn the_newest_patch_comes_from_the_manifest_not_from_the_champion_snapshot() {
    // The meta answer may be the predecessor's: its `version` is the champion
    // snapshot's patch (`metaVersion`), the manifest's patch is the newest one.
    let host = FakeHost::new();
    host.failing.lock().expect("failing").insert(String::new());
    *host.meta.lock().expect("meta") = Some(Ok(json!({
        "version": OLD, "champions": { "103": { "slug": "Ahri" } }, "runes": {}, "spells": {},
        "manifestVersion": NEW, "manifestStale": false, "manifestRecheckAfterMs": 21_000_000,
        "fallbackError": "championFull",
    })));
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    assert!(sync.follow(None).await.is_err(), "the items failed");
    assert_eq!(sync.catalog().asset_versions(), patches("", NEW, OLD));
}

#[tokio::test]
async fn a_table_of_an_older_host_without_status_still_loads_by_its_evidence() {
    let host = FakeHost::new();
    host.answers("", items_with_evidence(true, false));
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    sync.follow(None).await.expect("a bare table loads");
    assert_eq!(sync.catalog().status(), CatalogStatus::Partial);
    assert_eq!(sync.catalog().asset_versions(), patches(OLD, OLD, OLD));
}

#[tokio::test]
async fn a_manifest_that_names_a_newer_patch_makes_the_older_table_stale() {
    // ui/shared.js:231: a `loadVersion` that names a newer patch than the
    // table's turns the table `stale`, whatever becomes of the load that
    // asked; the next tick after the backoff asks for the newest table.
    let host = FakeHost::new();
    host.answers("", envelope(preview_items(), OLD, OLD, true));
    *host.meta.lock().expect("meta") = Some(Err("meta unavailable".to_owned()));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(None).await.expect("the items load");
    assert_eq!(sync.catalog().status(), CatalogStatus::Ready);

    // After the window the manifest names the newer patch; its table fails.
    host.names_manifest(NEW);
    host.failing.lock().expect("failing").insert(String::new());
    clock.advance(Duration::from_secs(6 * 3600));
    let gate = host.holds_back("");
    let ticket = sync
        .request(None)
        .expect("the window is over: the manifest is asked again");
    assert!(ticket.waits_for_the_manifest());
    let load = tokio::spawn({
        let sync = sync.clone();
        async move { sync.load(&ticket).await }
    });
    for _ in 0..400 {
        if item_calls(&host) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(item_calls(&host), 2);
    assert_eq!(
        sync.catalog().status(),
        CatalogStatus::Stale,
        "stale once the manifest named the newer patch, before its table answers"
    );
    gate.notify_one();
    assert_eq!(load.await.expect("task"), Err("host busy".to_owned()));
    assert_eq!(sync.catalog().status(), CatalogStatus::Stale);
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");
    assert_eq!(
        sync.catalog().asset_versions().version.as_deref(),
        Some(NEW)
    );
    assert!(sync.on_live(true).is_none(), "the newest key is blocked");
    clock.advance(BACKOFF);
    assert!(
        sync.on_live(true).is_some(),
        "the next tick asks for the newest table"
    );
}

#[tokio::test]
async fn a_table_that_names_an_older_patch_does_not_move_the_newest_one_back() {
    // `LolData.version` only moves with the manifest: a table of the
    // predecessor (here one set by hand, or a bare table of an older host)
    // names its own patch as the latest, and the newest patch heard stays.
    let host = FakeHost::new();
    host.failing.lock().expect("failing").insert(String::new());
    *host.failure_text.lock().expect("failure text") = Some(
        json!({ "error": "CDN HTTP 503", "manifestVersion": NEW, "manifestStale": false, "manifestRecheckAfterMs": 21_000_000 })
            .to_string(),
    );
    let sync = CatalogSync::new(ItemCatalog::new(), host);
    assert!(sync.follow(None).await.is_err());
    assert_eq!(
        sync.catalog().asset_versions().version.as_deref(),
        Some(NEW)
    );
    sync.catalog().set(table_of("Liandry's Torment"));
    assert_eq!(
        sync.catalog().asset_versions(),
        patches(OLD, NEW, OLD),
        "the table's own patch is known, the newest one stays"
    );
}

fn meta_calls(host: &FakeHost, locale: &str) -> usize {
    host.calls()
        .iter()
        .filter(|(name, args)| {
            name == "get_static_meta" && args["locale"].as_str().unwrap_or("") == locale
        })
        .count()
}

/// A `get_static_meta` answer of a host asked `withStatus`: the champions of
/// patch `version`, the manifest naming `manifest`.
fn meta_answer(version: &str, manifest: &str) -> Value {
    let mut meta = champions();
    meta["version"] = json!(version);
    meta["manifestVersion"] = json!(manifest);
    meta["manifestStale"] = json!(false);
    meta["manifestRecheckAfterMs"] = json!(6 * 3600 * 1000);
    if version != manifest {
        meta["fallbackError"] = json!("championFull: CDN HTTP 503");
    }
    meta
}

fn meta_failure(manifest: &str) -> String {
    json!({ "error": "CDN HTTP 503", "manifestVersion": manifest, "manifestStale": false, "manifestRecheckAfterMs": 6 * 3600 * 1000 })
        .to_string()
}

#[tokio::test]
async fn the_champion_lock_holds_for_its_patch_and_language_only() {
    // `_metaFailedKey` is `${version}:${loc}` (ui/shared.js:492-493): once the
    // manifest names a new patch, the language that failed on the old one is
    // asked again inside the minute.
    let host = FakeHost::new();
    host.answers("de_DE", envelope(preview_items(), OLD, OLD, true));
    // The manifest is checked again every second, so it can move inside the
    // minute of the lock.
    host.names_manifest_for(OLD, 1_000);
    host.meta_queue
        .lock()
        .expect("meta queue")
        .push_back(Err(meta_failure(OLD)));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(Some("de_DE".to_owned()))
        .await
        .expect("the items load");
    assert_eq!(meta_calls(&host, "de_DE"), 1);

    // Inside the minute the same key is refused.
    clock.advance(Duration::from_secs(1));
    assert_eq!(
        sync.follow(Some("de_DE".to_owned())).await,
        Ok(Followed::Unchanged)
    );
    assert_eq!(meta_calls(&host, "de_DE"), 1, "the same key stays locked");

    // The manifest names the new patch for an English load; its champions
    // are still on their way, so nothing clears the lock.
    host.names_manifest(NEW);
    clock.advance(Duration::from_secs(1));
    host.answers("en_US", envelope(newest_patch_items(), NEW, NEW, true));
    let gate = Arc::new(Notify::new());
    *host.meta_gate.lock().expect("meta gate") = Some(Arc::clone(&gate));
    host.meta_queue
        .lock()
        .expect("meta queue")
        .extend([Ok(meta_answer(NEW, NEW)), Ok(meta_answer(NEW, NEW))]);
    let english = sync
        .request(Some("en_US".to_owned()))
        .expect("English loads");
    let pending = {
        let sync = sync.clone();
        tokio::spawn(async move { sync.load(&english).await })
    };
    for _ in 0..400 {
        if sync.catalog().asset_versions().version.as_deref() == Some(NEW) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(
        sync.catalog().asset_versions().version.as_deref(),
        Some(NEW)
    );

    // Back to German inside the minute: the lock is of the old patch.
    clock.advance(Duration::from_secs(1));
    host.answers("de_DE", envelope(newest_patch_items(), NEW, NEW, true));
    sync.follow(Some("de_DE".to_owned()))
        .await
        .expect("German loads");
    assert_eq!(
        meta_calls(&host, "de_DE"),
        2,
        "the new patch of the language is not refused by the old patch's lock"
    );
    gate.notify_one();
    pending.await.expect("the English load ends").ok();
}

#[tokio::test]
async fn a_champion_answer_of_the_old_patch_after_the_new_one_is_known_installs_nothing() {
    // `if (... this.version !== version ...) return;` (ui/shared.js:587): a
    // load of the old patch that answers after a later load named the new
    // patch resolves without effect, and the next event asks again.
    let host = FakeHost::new();
    host.answers(
        "",
        envelope(items_with_evidence(true, false), OLD, OLD, false),
    );
    let gate = Arc::new(Notify::new());
    *host.meta_gate.lock().expect("meta gate") = Some(Arc::clone(&gate));
    host.meta_queue
        .lock()
        .expect("meta queue")
        .extend([Ok(meta_answer(OLD, OLD)), Ok(meta_answer(NEW, NEW))]);
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    let ticket = sync.request(None).expect("both parts load");
    let first = {
        let sync = sync.clone();
        tokio::spawn(async move { sync.load(&ticket).await })
    };
    host.until_asked("get_static_meta", "").await;
    for _ in 0..400 {
        if sync.catalog().get().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(sync.catalog().status(), CatalogStatus::Partial);

    // A tick after the manifest's window asks for the items alone; the
    // manifest names the new patch.
    host.answers("", envelope(newest_patch_items(), NEW, NEW, true));
    host.names_manifest(NEW);
    clock.advance(Duration::from_secs(6 * 3600));
    let retry = sync
        .on_live(true)
        .expect("the partial table is asked again");
    sync.load(&retry).await.expect("the newest table loads");
    assert_eq!(sync.catalog().status(), CatalogStatus::Ready);

    // The old patch's champion answer arrives now.
    gate.notify_one();
    first.await.expect("the first load ends").ok();
    assert!(
        sync.catalog().champions().is_none(),
        "the champions of the old patch are not installed"
    );
    let again = sync.request(None).expect("the champions are asked again");
    sync.load(&again).await.expect("the newest champions load");
    assert!(sync.catalog().champions().is_some());
    assert_eq!(meta_calls(&host, ""), 2);
}

#[tokio::test]
async fn a_fallback_champion_table_is_asked_again_after_its_lock_only() {
    // ui/shared.js:488-495, 599-605: the predecessor's champions stay in use,
    // the newest key is locked for the backoff, and the first event after it
    // asks again.
    let host = FakeHost::new();
    host.answers("", envelope(newest_patch_items(), NEW, NEW, true));
    host.meta_queue
        .lock()
        .expect("meta queue")
        .extend([Ok(meta_answer(OLD, NEW)), Ok(meta_answer(NEW, NEW))]);
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(None).await.expect("the fallback loads");
    assert!(sync.catalog().champions().is_some());

    clock.advance(BACKOFF - Duration::from_secs(1));
    assert_eq!(sync.follow(None).await, Ok(Followed::Unchanged));
    assert_eq!(meta_calls(&host, ""), 1, "the lock asks nobody");
    clock.advance(Duration::from_secs(1));
    sync.follow(None).await.expect("the newest champions load");
    assert_eq!(meta_calls(&host, ""), 2);
    assert_eq!(
        sync.catalog().asset_versions().meta_version.as_deref(),
        Some(NEW)
    );
}

#[tokio::test]
async fn a_language_switch_whose_newest_patch_fails_keeps_the_table_of_the_newest_patch() {
    // Only a cold start tries the predecessor (`!this.itemVersion`,
    // ui/shared.js:354-355): a later load whose newest patch failed keeps the
    // table in use, `stale`, and blocks that key for the backoff.
    let host = FakeHost::new();
    host.answers("en_US", envelope(newest_patch_items(), NEW, NEW, true));
    let mut german = previous_patch_items();
    german["6653"]["name"] = json!("Liandrys Qual (16.18)");
    host.answers("de_DE", envelope(german, OLD, NEW, true));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(Some("en_US".to_owned()))
        .await
        .expect("English loads");
    clock.advance(Duration::from_secs(1));
    let _ = sync.follow(Some("de_DE".to_owned())).await;
    assert_eq!(target_name(sync.catalog()), "Liandry's Torment");
    assert_eq!(sync.catalog().status(), CatalogStatus::Stale);
    let db = sync.catalog().get().expect("a table");
    assert_eq!(db.item_version(), Some(NEW));
    clock.advance(BACKOFF - Duration::from_secs(1));
    assert!(sync.on_live(true).is_none(), "the newest key is blocked");
    clock.advance(Duration::from_secs(1));
    assert!(sync.on_live(true).is_some());
}

#[tokio::test]
async fn a_new_patch_keeps_the_rows_it_removed_out_of_the_shop() {
    // `this.items = { ...(this.items || {}), ...next.items }`
    // (ui/shared.js:373-375): a historic id keeps its name and patch, and the
    // rules of the current table never sell it (ui/shared.js:700-701).
    let host = FakeHost::new();
    host.answers("", envelope(preview_items(), OLD, OLD, true));
    let clock = TestClock::at(Duration::from_secs(3600));
    let sync = CatalogSync::with_clock(ItemCatalog::new(), host.clone(), clock.clone());
    sync.follow(None).await.expect("the old patch loads");
    let mut newest = newest_patch_items();
    newest.as_object_mut().expect("a table").remove("6653");
    host.answers("", envelope(newest, NEW, NEW, true));
    clock.advance(Duration::from_secs(6 * 3600));
    sync.follow(None).await.expect("the new patch loads");
    let db = sync.catalog().get().expect("a table");
    assert_eq!(db.item_version(), Some(NEW));
    let historic = db.item(6653).expect("the removed id stays readable");
    assert_eq!(historic.name, "Liandry's Torment");
    assert_eq!(historic.asset_version, OLD);
    let context =
        companion_core::items::ItemContext::from_json(&json!({ "mode": "RIFT", "mapId": 11 }));
    assert_eq!(
        db.availability(6653, &context, companion_core::items::Purpose::Shop)
            .reason,
        companion_core::items::Reason::AssetVersionMismatch
    );
    let current = db
        .items()
        .iter()
        .find(|(id, item)| **id != 6653 && item.asset_version == NEW)
        .map(|(id, _)| *id)
        .expect("a current row");
    assert_eq!(
        db.item(current).map(|item| item.asset_version.as_str()),
        Some(NEW)
    );
}

#[tokio::test]
async fn a_warm_load_asks_the_host_not_to_fall_back() {
    // Only a cold start may take the predecessor (ui/shared.js:354-355,
    // 500-501): once both tables are in use, the next language is asked with
    // `allowFallback: false`.
    let host = FakeHost::new();
    host.answers("en_US", envelope(newest_patch_items(), NEW, NEW, true));
    host.answers("de_DE", envelope(newest_patch_items(), NEW, NEW, true));
    *host.meta.lock().expect("meta") = Some(Ok(meta_answer(NEW, NEW)));
    // The manifest names the predecessor a cold load may take.
    *host.manifest.lock().expect("manifest") = Some(Ok(json!({
        "manifestVersion": NEW, "manifestStale": false,
        "manifestRecheckAfterMs": 21_600_000, "manifestPrevious": OLD,
    })));
    let sync = CatalogSync::new(ItemCatalog::new(), host.clone());
    sync.follow(Some("en_US".to_owned()))
        .await
        .expect("English loads");
    sync.follow(Some("de_DE".to_owned()))
        .await
        .expect("German loads");
    let args: Vec<Value> = host.calls().into_iter().map(|(_, args)| args).collect();
    assert_eq!(
        args,
        [
            json!({}),
            json!({ "locale": "en_US", "withStatus": true, "version": NEW, "fallbackVersion": OLD }),
            json!({ "locale": "en_US", "withStatus": true, "version": NEW, "fallbackVersion": OLD }),
            json!({ "locale": "de_DE", "withStatus": true, "allowFallback": false, "version": NEW }),
            json!({ "locale": "de_DE", "withStatus": true, "allowFallback": false, "version": NEW }),
        ]
    );
}
