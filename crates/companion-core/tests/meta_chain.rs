//! Rules of the meta load chain (`LolData.loadMeta` of ui/shared.js): when a
//! load starts, when a surface joins it, when an overtaken load counts as done
//! and for how long a failure blocks the next attempt. Every order of
//! completions is walked, the golden file (`champs_model`) pins the same
//! machine against the running JS.

use companion_core::champs_model::MetaStart;
use companion_core::meta_chain::{MetaAsk, MetaChain, FAILURE_LOCK_MS};

const T0: u64 = 1_000_000;

fn down() -> Result<(), String> {
    Err("CDN down".to_owned())
}

#[test]
fn the_lock_is_the_revalidate_backoff_of_the_old_data_layer() {
    // REVALIDATE_BACKOFF_MS of ui/shared.js.
    assert_eq!(FAILURE_LOCK_MS, 60_000);
}

#[test]
fn chains_are_numbered_from_one_and_only_the_newest_is_current() {
    let mut chain = MetaChain::default();
    assert!(!chain.is_current(0), "no number was issued yet");
    let first = chain.begin();
    assert_eq!(first, 1);
    assert!(chain.is_current(first));
    let second = chain.begin();
    assert_eq!(second, 2);
    assert!(!chain.is_current(first), "a newer load overtook the first");
    assert!(chain.is_current(second));
    assert!(!chain.is_current(0));
}

#[test]
fn a_surface_asking_before_the_first_load_joins_the_first_load() {
    let chain = MetaChain::default();
    assert_eq!(chain.ask(T0), MetaAsk::Join(1));
}

#[test]
fn a_running_load_is_joined_and_never_started_twice() {
    let mut chain = MetaChain::default();
    let running = chain.begin();
    assert_eq!(chain.ask(T0), MetaAsk::Join(running));
    let open = chain.open(T0);
    assert_eq!(open.start, MetaStart::Chain(running));
    assert_eq!(open.began, None, "joining starts nothing");
    assert!(chain.is_current(running), "no number was issued");
}

#[test]
fn a_loaded_catalog_meets_the_ask_at_once() {
    let mut chain = MetaChain::default();
    let load = chain.begin();
    assert!(chain.complete(load, Ok(()), T0));
    assert_eq!(chain.ask(T0), MetaAsk::Loaded);
    let open = chain.open(T0 + 10 * FAILURE_LOCK_MS);
    assert_eq!(open.start, MetaStart::Loaded);
    assert_eq!(open.began, None, "a loaded catalog never reloads by asking");
}

#[test]
fn a_failure_blocks_the_ask_for_sixty_seconds_from_the_moment_it_happened() {
    let mut chain = MetaChain::default();
    let load = chain.begin();
    // The load ran for half a minute: the lock counts from the failure.
    let failed_at = T0 + 30_000;
    assert!(chain.complete(load, down(), failed_at));

    for now in [
        failed_at,
        failed_at + 1,
        failed_at + FAILURE_LOCK_MS - 1,
        // The clock jumped back: still inside the lock.
        T0,
    ] {
        assert_eq!(
            chain.ask(now),
            MetaAsk::Refused("CDN down".to_owned()),
            "{now}"
        );
        let open = chain.open(now);
        assert_eq!(
            open.start,
            MetaStart::Failed("CDN down".to_owned()),
            "{now}"
        );
        assert_eq!(open.began, None, "{now}: a blocked ask starts nothing");
        assert!(chain.is_current(load), "{now}: no number was issued");
    }
}

#[test]
fn after_the_lock_the_ask_starts_a_new_load_on_the_spot_and_binds_to_it() {
    let mut chain = MetaChain::default();
    let failed = chain.begin();
    chain.complete(failed, down(), T0);
    let expiry = T0 + FAILURE_LOCK_MS;

    assert_eq!(chain.ask(expiry), MetaAsk::Restart);
    let open = chain.open(expiry);
    assert_eq!(open.began, Some(failed + 1));
    assert_eq!(open.start, MetaStart::Chain(failed + 1));
    assert!(chain.is_current(failed + 1));
    assert!(!chain.is_current(failed), "the failed load is overtaken");

    // The next surface joins the load that runs now.
    assert_eq!(chain.ask(expiry), MetaAsk::Join(failed + 1));
    let again = chain.open(expiry);
    assert_eq!(again.start, MetaStart::Chain(failed + 1));
    assert_eq!(again.began, None);
}

#[test]
fn the_failure_of_the_restarted_load_starts_a_lock_of_its_own() {
    let mut chain = MetaChain::default();
    let first = chain.begin();
    chain.complete(first, down(), T0);
    let restarted = chain.open(T0 + FAILURE_LOCK_MS).start;
    let MetaStart::Chain(restarted) = restarted else {
        panic!("the ask restarted the load");
    };
    let failed_again = T0 + FAILURE_LOCK_MS + 5_000;
    chain.complete(restarted, Err("still down".to_owned()), failed_again);
    assert_eq!(
        chain.ask(T0 + 2 * FAILURE_LOCK_MS),
        MetaAsk::Refused("still down".to_owned()),
        "the first lock is over, the second is not"
    );
    assert_eq!(chain.ask(failed_again + FAILURE_LOCK_MS), MetaAsk::Restart);
}

#[test]
fn the_restarted_load_that_succeeds_ends_the_lock_for_good() {
    let mut chain = MetaChain::default();
    let first = chain.begin();
    chain.complete(first, down(), T0);
    chain.open(T0 + FAILURE_LOCK_MS);
    assert!(chain.complete(2, Ok(()), T0 + FAILURE_LOCK_MS + 1));
    assert_eq!(chain.ask(T0 + FAILURE_LOCK_MS + 2), MetaAsk::Loaded);
}

#[test]
fn a_full_reload_ends_the_lock_of_the_load_before_it() {
    let mut chain = MetaChain::default();
    let failed = chain.begin();
    chain.complete(failed, down(), T0);
    let reload = chain.begin();
    assert_eq!(chain.ask(T0 + 1), MetaAsk::Join(reload));
}

#[test]
fn an_overtaken_load_is_not_done_before_it_really_completes() {
    let mut chain = MetaChain::default();
    let old = chain.begin();
    let new = chain.begin();
    assert_eq!(chain.outcome(old), None, "the old load still runs");
    assert_eq!(chain.outcome(new), None);

    // The newer load completes first: the old one still has no outcome.
    assert!(chain.complete(new, Ok(()), T0));
    assert_eq!(
        chain.outcome(old),
        None,
        "a newer load finishing does not finish the older one"
    );
    assert_eq!(chain.outcome(new), Some(Ok(())));
}

#[test]
fn an_overtaken_load_resolves_ok_at_its_own_completion_whatever_it_got() {
    for answer in [Ok(()), down()] {
        let mut chain = MetaChain::default();
        let old = chain.begin();
        chain.begin();
        assert!(
            !chain.complete(old, answer.clone(), T0),
            "its content is dropped"
        );
        assert_eq!(
            chain.outcome(old),
            Some(Ok(())),
            "{answer:?}: the old loadMeta resolves, it does not reject"
        );
    }
}

#[test]
fn every_order_of_two_completions_ends_on_the_newer_loads_result_alone() {
    for old_first in [true, false] {
        for old_ok in [true, false] {
            for new_ok in [true, false] {
                let case = format!("old_first={old_first} old_ok={old_ok} new_ok={new_ok}");
                let result = |ok: bool| if ok { Ok(()) } else { down() };
                let mut chain = MetaChain::default();
                let old = chain.begin();
                let new = chain.begin();
                let at = T0;
                if old_first {
                    assert!(!chain.complete(old, result(old_ok), at), "{case}");
                    assert_eq!(chain.outcome(new), None, "{case}");
                    assert_eq!(chain.ask(at), MetaAsk::Join(new), "{case}");
                    assert!(chain.complete(new, result(new_ok), at), "{case}");
                } else {
                    assert!(chain.complete(new, result(new_ok), at), "{case}");
                    assert_eq!(chain.outcome(old), None, "{case}");
                    assert!(!chain.complete(old, result(old_ok), at), "{case}");
                }
                assert_eq!(chain.outcome(old), Some(Ok(())), "{case}");
                assert_eq!(chain.outcome(new), Some(result(new_ok)), "{case}");
                let want = if new_ok {
                    MetaAsk::Loaded
                } else {
                    MetaAsk::Refused("CDN down".to_owned())
                };
                assert_eq!(chain.ask(at), want, "{case}: the older load never decides");
            }
        }
    }
}

#[test]
fn a_failure_of_an_overtaken_load_starts_no_lock() {
    let mut chain = MetaChain::default();
    let old = chain.begin();
    let new = chain.begin();
    chain.complete(new, Ok(()), T0);
    chain.complete(old, down(), T0 + 1);
    assert_eq!(chain.ask(T0 + 2), MetaAsk::Loaded);

    // Same while the newer load still runs.
    let mut chain = MetaChain::default();
    let old = chain.begin();
    let new = chain.begin();
    chain.complete(old, down(), T0);
    assert_eq!(chain.ask(T0 + 1), MetaAsk::Join(new));
}

#[test]
fn a_failure_stays_the_outcome_of_its_load_after_newer_loads_came_and_went() {
    let mut chain = MetaChain::default();
    let failed = chain.begin();
    chain.complete(failed, down(), T0);
    let recovery = chain.begin();
    chain.complete(recovery, Ok(()), T0 + 1);
    assert_eq!(
        chain.outcome(failed),
        Some(down()),
        "a surface that joined the failed load still hears its failure"
    );
    assert_eq!(chain.outcome(recovery), Some(Ok(())));
}

#[test]
fn numbers_that_were_never_issued_or_that_completed_already_change_nothing() {
    let mut chain = MetaChain::default();
    assert!(!chain.complete(1, Ok(()), T0), "no load started yet");
    assert_eq!(chain.ask(T0), MetaAsk::Join(1));

    let load = chain.begin();
    assert!(!chain.complete(0, Ok(()), T0));
    assert!(!chain.complete(load + 5, Ok(()), T0));
    assert_eq!(chain.ask(T0), MetaAsk::Join(load));

    assert!(chain.complete(load, down(), T0));
    assert!(
        !chain.complete(load, Ok(()), T0 + 1),
        "a second answer of a completed load is dropped"
    );
    assert_eq!(chain.outcome(load), Some(down()));
    assert_eq!(chain.ask(T0 + 1), MetaAsk::Refused("CDN down".to_owned()));
}

#[test]
fn the_lock_end_does_not_overflow() {
    let mut chain = MetaChain::default();
    let load = chain.begin();
    chain.complete(load, down(), u64::MAX - 5);
    assert_eq!(
        chain.ask(u64::MAX - 1),
        MetaAsk::Refused("CDN down".to_owned())
    );
}
