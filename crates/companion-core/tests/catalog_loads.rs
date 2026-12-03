//! The manifest step that `load()` and `loadMeta()` share (`await
//! this.loadVersion()`, `_versionLoading`): one call for every request that
//! waits, the requests decided in the order they started when it answered,
//! and what a failed call does to each half.

use companion_core::catalog_loads::{CatalogLoads, ItemStep, ManifestFailure, MetaStep};
use companion_core::champs_model::MetaStart;
use companion_core::item_status::{
    CatalogStatus, Installed, ItemAsk, ItemReport, ManifestNews, VERSION_TTL_MS,
};

const V1: &str = "16.18.1";
const V2: &str = "16.19.1";
const EN: &str = "en_US";
const DE: &str = "de_DE";
const T0: u64 = 1_000_000;

fn news(version: &str) -> ManifestNews {
    ManifestNews {
        version: Some(version.to_owned()),
        stale: false,
        recheck_after_ms: Some(VERSION_TTL_MS),
        previous: None,
    }
}

fn down() -> ManifestFailure {
    ManifestFailure {
        error: "versions.json: CDN HTTP 503".to_owned(),
        retry_after_ms: None,
        recheck_after_ms: Some(60_000),
    }
}

#[test]
fn set_locale_asks_the_manifest_once_and_decides_both_halves_in_order() {
    // `setLocale` runs `load()` and `loadMeta()`; both await the same
    // `loadVersion()` (ui/shared.js:217, 253-256).
    let mut loads = CatalogLoads::<String>::default();
    let ItemStep::Waiting {
        number,
        call: Some(call),
    } = loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("the items ask the manifest");
    };
    let MetaStep::Waiting {
        attempt,
        call: None,
    } = loads.ask_meta(EN, T0)
    else {
        panic!("the meta waits for the same call");
    };
    assert_eq!(
        loads.ask_meta(EN, T0).start(),
        MetaStart::Chain(attempt + 1)
    );
    assert_eq!(loads.take_items(number), None, "nothing is decided yet");
    loads.manifest_answered(call, Ok(news(V1)), T0 + 1);
    assert_eq!(
        loads.take_items(number),
        Some(ItemStep::Ready(ItemAsk::Begin(1)))
    );
    assert_eq!(
        loads.take_meta(attempt),
        Some(Some(attempt)),
        "the first meta request loads"
    );
    assert_eq!(
        loads.take_meta(attempt + 1),
        Some(None),
        "the second joins it"
    );
    assert_eq!(loads.meta().load_of(attempt), Some((Some(V1), true)));
    assert_eq!(loads.items().load_of(1), Some((Some(V1), true)));
    // Inside the window nothing asks the manifest.
    assert_eq!(
        loads.ask_items(EN.to_owned(), T0 + 2),
        ItemStep::Ready(ItemAsk::Join(1))
    );
    assert!(!loads.manifest_pending());
}

#[test]
fn a_request_of_a_language_switched_away_while_the_manifest_was_asked_does_nothing() {
    // `if (locale !== this.requestedLocale()) return;` after the await.
    let mut loads = CatalogLoads::<String>::default();
    let ItemStep::Waiting {
        number: english,
        call: Some(call),
    } = loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("waits");
    };
    let ItemStep::Waiting {
        number: german,
        call: None,
    } = loads.ask_items(DE.to_owned(), T0)
    else {
        panic!("waits for the same call");
    };
    loads.manifest_answered(call, Ok(news(V1)), T0 + 1);
    assert_eq!(
        loads.take_items(english),
        Some(ItemStep::Ready(ItemAsk::Overtaken))
    );
    assert_eq!(
        loads.take_items(german),
        Some(ItemStep::Ready(ItemAsk::Begin(1)))
    );
}

#[test]
fn the_fallback_eligibility_is_decided_after_the_manifest() {
    // `previous = !this.metaVersion && ...` is read when the task starts,
    // after `loadVersion()` (ui/shared.js:484, 500-501): an old load that
    // installs while the manifest is asked makes the new load warm.
    let mut loads = CatalogLoads::<String>::default();
    let MetaStep::Waiting {
        attempt: first,
        call: Some(call),
    } = loads.ask_meta(DE, T0)
    else {
        panic!("the boot asks the manifest");
    };
    loads.manifest_answered(
        call,
        Ok(ManifestNews {
            recheck_after_ms: Some(1_000),
            ..news(V1)
        }),
        T0,
    );
    assert_eq!(loads.take_meta(first), Some(Some(first)));
    // The window is over: a new request of the language waits for the
    // manifest while the old load answers.
    let MetaStep::Waiting {
        attempt,
        call: Some(call),
    } = loads.ask_meta(DE, T0 + 1_000)
    else {
        panic!("asks again");
    };
    loads
        .meta_mut()
        .complete_result(first, Ok(()).into(), Some(V1), T0 + 1_001);
    assert_eq!(
        loads.meta().installed().map(|key| key.version.as_deref()),
        Some(Some(V1))
    );
    loads.manifest_answered(call, Ok(news(V2)), T0 + 1_002);
    let new = loads
        .take_meta(attempt)
        .flatten()
        .expect("the new patch loads");
    assert_eq!(
        loads.meta().load_of(new),
        Some((Some(V2), false)),
        "warm: no fallback"
    );
}

#[test]
fn a_failed_manifest_fails_the_waiting_requests_of_both_halves() {
    let mut loads = CatalogLoads::<String>::default();
    let ItemStep::Waiting {
        number,
        call: Some(call),
    } = loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("waits");
    };
    let MetaStep::Waiting { attempt, .. } = loads.ask_meta(EN, T0) else {
        panic!("waits");
    };
    loads.manifest_answered(call, Err(down()), T0 + 1);
    assert_eq!(
        loads.take_items(number),
        Some(ItemStep::Failed("versions.json: CDN HTTP 503".to_owned()))
    );
    assert_eq!(loads.items().status(), CatalogStatus::Unavailable);
    assert_eq!(loads.take_meta(attempt), Some(None));
    assert_eq!(
        loads.meta().outcome(attempt),
        Some(Err("versions.json: CDN HTTP 503".to_owned()))
    );
    // Inside the window the next request fails at once, after it the
    // manifest is asked again.
    assert_eq!(
        loads.ask_meta(EN, T0 + 59_999),
        MetaStep::Ready(companion_core::meta_chain::MetaOpen {
            start: MetaStart::Failed("versions.json: CDN HTTP 503".to_owned()),
            began: None,
        })
    );
    assert!(matches!(
        loads.ask_items(EN.to_owned(), T0 + 60_001),
        ItemStep::Waiting { call: Some(_), .. }
    ));
}

#[test]
fn meta_requests_refused_while_the_manifest_is_down_leave_nothing_behind() {
    // Offline, every `loadMeta()` inside the window rejects at once; the
    // surface gets the error directly, so a long session must not pile up a
    // record per request.
    let mut loads = CatalogLoads::<String>::default();
    let MetaStep::Waiting {
        call: Some(call), ..
    } = loads.ask_meta(EN, T0)
    else {
        panic!("the boot asks the manifest");
    };
    loads.manifest_answered(call, Err(down()), T0 + 1);
    let refused = MetaStart::Failed("versions.json: CDN HTTP 503".to_owned());
    assert_eq!(loads.ask_meta(DE, T0 + 2).start(), refused);
    let after_one = loads.meta().clone();
    for at in 3..500 {
        assert_eq!(loads.ask_meta(DE, T0 + at).start(), refused);
    }
    assert_eq!(loads.meta(), &after_one, "a refusal keeps no record");
}

#[test]
fn a_first_meta_request_refused_settles_the_number_early_surfaces_wait_on() {
    // Surfaces that ask before any meta request bind to the number the first
    // request takes; when that one is refused at once, they hear the error.
    let mut loads = CatalogLoads::<String>::default();
    let ItemStep::Waiting {
        call: Some(call), ..
    } = loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("the items ask the manifest");
    };
    loads.manifest_answered(call, Err(down()), T0 + 1);
    assert!(loads.meta().is_pristine());
    let error = "versions.json: CDN HTTP 503".to_owned();
    assert_eq!(
        loads.ask_meta(EN, T0 + 2).start(),
        MetaStart::Failed(error.clone())
    );
    assert_eq!(loads.meta().outcome(1), Some(Err(error)));
}

#[test]
fn a_failed_recheck_with_a_manifest_known_serves_it_stale() {
    // `loadVersion` catch: `if (this.version) return this.version;`.
    let mut loads = CatalogLoads::<String>::default();
    let ItemStep::Waiting {
        call: Some(call), ..
    } = loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("waits");
    };
    loads.manifest_answered(call, Ok(news(V1)), T0);
    let at = T0 + VERSION_TTL_MS;
    let ItemStep::Waiting {
        number,
        call: Some(call),
    } = loads.ask_items(EN.to_owned(), at)
    else {
        panic!("the window is over");
    };
    loads.manifest_answered(call, Err(down()), at + 1);
    assert_eq!(loads.manifest().version(), Some(V1));
    assert!(loads.manifest().is_stale());
    assert_eq!(
        loads.take_items(number),
        Some(ItemStep::Ready(ItemAsk::Join(1)))
    );
}

#[test]
fn a_tick_while_an_item_request_waits_for_the_manifest_asks_nothing() {
    // The tick's own throttle (`nextItemCheck`, ui/overlay.js:759) keeps a
    // second `load()` out while the first one awaits `loadVersion()`.
    let mut loads = CatalogLoads::<String>::default();
    let Some(ItemStep::Waiting {
        call: Some(call), ..
    }) = loads.tick(T0)
    else {
        panic!("the first tick asks the manifest");
    };
    assert_eq!(loads.tick(T0 + 120_000), None, "the request is on its way");
    loads.manifest_answered(call, Ok(news(V1)), T0 + 120_001);
    assert_eq!(loads.tick(T0 + 120_002), None, "the load runs now");
}

#[test]
fn an_item_load_decides_after_the_manifest_whether_it_may_fall_back() {
    // `previous = !this.itemVersion && ...` is read when the task starts,
    // after `loadVersion()` (ui/shared.js:335, 354): the old load of the
    // language that installs while the manifest is asked makes the load of
    // the new patch warm.
    let mut loads = CatalogLoads::<String>::default();
    let ItemStep::Waiting {
        number,
        call: Some(call),
    } = loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("the boot asks the manifest");
    };
    loads.manifest_answered(
        call,
        Ok(ManifestNews {
            recheck_after_ms: Some(1_000),
            ..news(V1)
        }),
        T0,
    );
    let Some(ItemStep::Ready(ItemAsk::Begin(first))) = loads.take_items(number) else {
        panic!("the first load begins");
    };
    assert_eq!(loads.items().load_of(first), Some((Some(V1), true)), "cold");
    let ItemStep::Waiting {
        number,
        call: Some(call),
    } = loads.ask_items(EN.to_owned(), T0 + 1_000)
    else {
        panic!("the window is over");
    };
    let manifest = loads.manifest().clone();
    let report = ItemReport {
        version: Some(V1.to_owned()),
        manifest: Some(news(V1)),
        evidence_complete: true,
        retry_after_ms: None,
        evidence_recheck_after_ms: None,
    };
    assert_eq!(
        loads
            .items_mut()
            .installed(first, &report, &manifest, T0 + 1_001),
        Installed::Table,
        "the old key is still the desired one"
    );
    loads.manifest_answered(call, Ok(news(V2)), T0 + 1_002);
    let Some(ItemStep::Ready(ItemAsk::Begin(second))) = loads.take_items(number) else {
        panic!("the new patch loads");
    };
    assert_eq!(
        loads.items().load_of(second),
        Some((Some(V2), false)),
        "warm: no fallback"
    );
}

fn news_with_previous(version: &str, previous: &str) -> ManifestNews {
    ManifestNews {
        previous: Some(previous.to_owned()),
        ..news(version)
    }
}

#[test]
fn a_cold_load_keeps_the_predecessor_its_manifest_call_named() {
    // `previous = !this.itemVersion && this.versions?.find(...)` is read
    // when the task begins (ui/shared.js:354-355, 500-501): a later manifest
    // call that names another list does not change the load's candidates.
    const V0: &str = "16.17.1";
    let mut loads = CatalogLoads::<String>::default();
    let ItemStep::Waiting {
        number,
        call: Some(call),
    } = loads.ask_items(EN.to_owned(), T0)
    else {
        panic!("waits");
    };
    let MetaStep::Waiting { attempt, .. } = loads.ask_meta(EN, T0) else {
        panic!("waits");
    };
    loads.manifest_answered(call, Ok(news_with_previous(V1, V0)), T0 + 1);
    let Some(ItemStep::Ready(ItemAsk::Begin(items))) = loads.take_items(number) else {
        panic!("the items load");
    };
    let meta = loads.take_meta(attempt).flatten().expect("the meta loads");
    assert_eq!(loads.items().fallback_of(items), Some(V0));
    assert_eq!(loads.meta().fallback_of(meta), Some(V0));
    // The manifest moves on while both loads run.
    let later = loads.call_manifest();
    loads.manifest_answered(later, Ok(news_with_previous(V2, V1)), T0 + 2);
    assert_eq!(loads.items().fallback_of(items), Some(V0));
    assert_eq!(loads.meta().fallback_of(meta), Some(V0));
}

#[test]
fn a_warm_load_takes_no_predecessor() {
    let mut loads = CatalogLoads::<String>::default();
    let call = loads.call_manifest();
    loads.manifest_answered(call, Ok(news_with_previous(V1, "16.17.1")), T0);
    let ItemStep::Ready(ItemAsk::Begin(first)) = loads.ask_items(EN.to_owned(), T0) else {
        panic!("loads");
    };
    let manifest = loads.manifest().clone();
    let report = companion_core::item_status::ItemReport {
        version: Some(V1.to_owned()),
        manifest: Some(news(V1)),
        evidence_complete: true,
        retry_after_ms: None,
        evidence_recheck_after_ms: None,
    };
    assert!(loads
        .items_mut()
        .installed(first, &report, &manifest, T0 + 1)
        .is_table());
    let ItemStep::Ready(ItemAsk::Begin(second)) = loads.ask_items(DE.to_owned(), T0 + 2) else {
        panic!("loads");
    };
    assert_eq!(loads.items().load_of(second), Some((Some(V1), false)));
    assert_eq!(loads.items().fallback_of(second), None);
}
