//! Rules of the meta load chain (`LolData.loadMeta` of ui/shared.js): what a
//! request for a language does, which loads count when they complete, and how
//! the failure lock follows the language. Every order of completions is
//! walked, the golden file (`champs_model`) pins the same machine against the
//! running JS.

use companion_core::champs_model::MetaStart;
use companion_core::meta_chain::{
    Applied, MetaAsk, MetaChain, MetaKey, MetaResult, FAILURE_LOCK_MS,
};

const T0: u64 = 1_000_000;
const A: &str = "de_DE";
const B: &str = "es_ES";

fn down() -> Result<(), String> {
    Err("CDN down".to_owned())
}

fn refused() -> MetaAsk {
    MetaAsk::Refused("CDN down".to_owned())
}

/// Requests `key` and returns the number of the load it began.
fn begin(chain: &mut MetaChain, key: impl Into<MetaKey>, now: u64) -> u64 {
    chain
        .request(key, now)
        .began
        .expect("the request began a load")
}

#[test]
fn the_lock_is_the_revalidate_backoff_of_the_old_data_layer() {
    // REVALIDATE_BACKOFF_MS of ui/shared.js.
    assert_eq!(FAILURE_LOCK_MS, 60_000);
}

#[test]
fn loads_are_numbered_from_one_and_a_request_nothing_serves_begins_one() {
    let mut chain = MetaChain::default();
    assert!(chain.is_pristine());
    assert_eq!(chain.ask(A, T0), MetaAsk::Begin);
    let open = chain.request(A, T0);
    assert_eq!(open.began, Some(1));
    assert_eq!(open.start, MetaStart::Chain(1));
    assert!(!chain.is_pristine());
    assert_eq!(begin(&mut chain, B, T0), 2);
}

#[test]
fn a_running_load_of_the_same_language_is_joined_never_started_twice() {
    let mut chain = MetaChain::default();
    let running = begin(&mut chain, A, T0);
    assert_eq!(chain.ask(A, T0), MetaAsk::Join(running));
    let again = chain.request(A, T0);
    assert_eq!(again.start, MetaStart::Chain(running));
    assert_eq!(again.began, None, "joining starts nothing");
    assert_eq!(begin(&mut chain, B, T0), running + 1, "no number was spent");
}

#[test]
fn a_loaded_catalog_meets_the_request_for_its_language_only() {
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, A, T0);
    assert_eq!(chain.complete(load, Ok(()), T0), Applied::Install);
    assert_eq!(chain.ask(A, T0 + 10 * FAILURE_LOCK_MS), MetaAsk::Loaded);
    let open = chain.request(A, T0 + 10 * FAILURE_LOCK_MS);
    assert_eq!(open.start, MetaStart::Loaded);
    assert_eq!(open.began, None);
    assert_eq!(chain.ask(B, T0), MetaAsk::Begin, "another language loads");
}

#[test]
fn a_new_load_keeps_the_held_catalog_until_another_installs() {
    // `LolData.champs` stays while a later load runs and after it failed; the
    // request of its language is met by it (ui/shared.js:488).
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, A, T0);
    chain.complete(load, Ok(()), T0);
    let b = begin(&mut chain, B, T0);
    assert_eq!(chain.installed(), Some(&MetaKey::from(A)));
    assert_eq!(
        chain.ask(A, T0),
        MetaAsk::Loaded,
        "the catalog of A is still the one held while B loads"
    );
    assert_eq!(chain.complete(b, down(), T0 + 1), Applied::Fail);
    assert_eq!(
        chain.installed(),
        Some(&MetaKey::from(A)),
        "a failure installs nothing and takes nothing away"
    );
    let b = begin(&mut chain, B, T0 + FAILURE_LOCK_MS + 1);
    assert_eq!(
        chain.complete(b, Ok(()), T0 + FAILURE_LOCK_MS + 2),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&MetaKey::from(B)));
    assert_eq!(chain.ask(A, T0 + FAILURE_LOCK_MS + 3), MetaAsk::Begin);
}

#[test]
fn a_failure_blocks_its_language_for_sixty_seconds_from_the_moment_it_happened() {
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, A, T0);
    // The load ran for half a minute: the lock counts from the failure.
    let failed_at = T0 + 30_000;
    assert_eq!(chain.complete(load, down(), failed_at), Applied::Fail);

    for now in [
        failed_at,
        failed_at + 1,
        failed_at + FAILURE_LOCK_MS - 1,
        // The clock jumped back: still inside the lock.
        T0,
    ] {
        assert_eq!(chain.ask(A, now), refused(), "{now}");
        let open = chain.request(A, now);
        assert_eq!(
            open.start,
            MetaStart::Failed("CDN down".to_owned()),
            "{now}"
        );
        assert_eq!(open.began, None, "{now}: a blocked request starts nothing");
    }
    assert_eq!(chain.ask(A, failed_at + FAILURE_LOCK_MS), MetaAsk::Begin);
}

#[test]
fn after_the_lock_the_request_starts_a_new_load_on_the_spot_and_binds_to_it() {
    let mut chain = MetaChain::default();
    let failed = begin(&mut chain, A, T0);
    chain.complete(failed, down(), T0);
    let expiry = T0 + FAILURE_LOCK_MS;

    let open = chain.request(A, expiry);
    assert_eq!(open.began, Some(failed + 1));
    assert_eq!(open.start, MetaStart::Chain(failed + 1));
    // The next surface joins the load that runs now.
    assert_eq!(chain.ask(A, expiry), MetaAsk::Join(failed + 1));
    assert_eq!(chain.request(A, expiry).began, None);
}

#[test]
fn the_failure_of_the_restarted_load_starts_a_lock_of_its_own_and_its_success_ends_it() {
    let mut chain = MetaChain::default();
    let first = begin(&mut chain, A, T0);
    chain.complete(first, down(), T0);
    let restarted = begin(&mut chain, A, T0 + FAILURE_LOCK_MS);
    let failed_again = T0 + FAILURE_LOCK_MS + 5_000;
    chain.complete(restarted, Err("still down".to_owned()), failed_again);
    assert_eq!(
        chain.ask(A, T0 + 2 * FAILURE_LOCK_MS),
        MetaAsk::Refused("still down".to_owned()),
        "the first lock is over, the second is not"
    );
    let third = begin(&mut chain, A, failed_again + FAILURE_LOCK_MS);
    let done = failed_again + FAILURE_LOCK_MS + 1;
    assert_eq!(chain.complete(third, Ok(()), done), Applied::Install);
    assert_eq!(chain.ask(A, done + 1), MetaAsk::Loaded);
}

// ---- A, B and back to A ----------------------------------------------------

#[test]
fn back_to_a_locked_language_is_refused_while_the_other_one_loads() {
    let mut chain = MetaChain::default();
    let a = begin(&mut chain, A, T0);
    chain.complete(a, down(), T0);
    let b = begin(&mut chain, B, T0 + 1);

    // B is held; going back to A inside the lock fails at once, no third load.
    let open = chain.request(A, T0 + 2);
    assert_eq!(open.start, MetaStart::Failed("CDN down".to_owned()));
    assert_eq!(open.began, None);
    assert_eq!(chain.ask(A, T0 + FAILURE_LOCK_MS - 1), refused());
    // No number was spent: the next load is the one after B.
    assert_eq!(begin(&mut chain, "fr_FR", T0 + 3), b + 1);
}

#[test]
fn back_to_a_locked_language_starts_again_once_the_lock_is_over() {
    let mut chain = MetaChain::default();
    let a = begin(&mut chain, A, T0);
    chain.complete(a, down(), T0);
    let b = begin(&mut chain, B, T0 + 1);
    assert_eq!(chain.request(A, T0 + FAILURE_LOCK_MS - 1).began, None);
    let third = chain.request(A, T0 + FAILURE_LOCK_MS);
    assert_eq!(third.began, Some(b + 1));
}

#[test]
fn another_language_may_load_inside_the_lock_and_starting_it_keeps_the_lock() {
    let mut chain = MetaChain::default();
    let a = begin(&mut chain, A, T0);
    chain.complete(a, down(), T0);
    assert_eq!(chain.ask(B, T0 + 1), MetaAsk::Begin, "B is not locked");
    begin(&mut chain, B, T0 + 1);
    assert_eq!(
        chain.ask(A, T0 + 2),
        refused(),
        "starting B did not erase the lock of A"
    );
}

#[test]
fn a_refused_request_still_makes_its_language_the_desired_one() {
    let mut chain = MetaChain::default();
    let a = begin(&mut chain, A, T0);
    chain.complete(a, down(), T0);
    let b = begin(&mut chain, B, T0 + 1);
    chain.request(A, T0 + 2);
    assert!(chain.is_desired(A));
    // B was held and fails now: it is not the desired language any more, so it
    // neither locks B nor takes the lock of A.
    assert_eq!(chain.complete(b, down(), T0 + 3), Applied::Keep);
    assert_eq!(chain.outcome(b), Some(Ok(())));
    assert_eq!(chain.ask(B, T0 + 4), MetaAsk::Begin);
    assert_eq!(chain.ask(A, T0 + 4), refused());
}

#[test]
fn asking_changes_nothing_requesting_sets_the_desired_language() {
    let mut chain = MetaChain::default();
    chain.ask(A, T0);
    assert!(!chain.is_desired(A));
    chain.request(A, T0);
    assert!(chain.is_desired(A));
    chain.request(B, T0);
    assert!(chain.is_desired(B));
    assert!(!chain.is_desired(A));
}

#[test]
fn the_lock_is_one_slot_a_failure_of_another_language_replaces_it() {
    let mut chain = MetaChain::default();
    let a = begin(&mut chain, A, T0);
    chain.complete(a, down(), T0);
    let b = begin(&mut chain, B, T0 + 1);
    chain.complete(b, Err("b down".to_owned()), T0 + 2);
    assert_eq!(
        chain.ask(A, T0 + 3),
        MetaAsk::Begin,
        "the lock of A is gone"
    );
    assert_eq!(chain.ask(B, T0 + 3), MetaAsk::Refused("b down".to_owned()));
}

#[test]
fn a_success_of_another_language_clears_the_lock() {
    let mut chain = MetaChain::default();
    let a = begin(&mut chain, A, T0);
    chain.complete(a, down(), T0);
    let b = begin(&mut chain, B, T0 + 1);
    assert_eq!(chain.complete(b, Ok(()), T0 + 2), Applied::Install);
    assert_eq!(chain.ask(A, T0 + 3), MetaAsk::Begin);
}

#[test]
fn the_original_load_of_a_repeated_language_delivers_its_own_failure() {
    // A, a surface joins it, B, and back to A while both still run.
    let mut chain = MetaChain::default();
    let first = begin(&mut chain, A, T0);
    let joined = chain.request(A, T0).start;
    assert_eq!(joined, MetaStart::Chain(first));
    let second = begin(&mut chain, B, T0);
    let third = begin(&mut chain, A, T0);
    assert_eq!((first, second, third), (1, 2, 3));

    // The first A load fails: the key guard passes, so the surface hears it.
    assert_eq!(
        chain.complete(first, down(), T0 + 5),
        Applied::Keep,
        "the newer A load still runs, the catalog state stays with it"
    );
    assert_eq!(chain.outcome(first), Some(down()));
    // The lock is on, yet a request joins the running third load first.
    assert_eq!(chain.ask(A, T0 + 6), MetaAsk::Join(third));
    assert_eq!(chain.outcome(second), None, "B has not completed");
    assert_eq!(chain.complete(second, down(), T0 + 7), Applied::Keep);
    assert_eq!(chain.outcome(second), Some(Ok(())), "B was overtaken");
    // The third load completes: success ends the lock and installs.
    assert_eq!(chain.complete(third, Ok(()), T0 + 8), Applied::Install);
    assert_eq!(chain.ask(A, T0 + 9), MetaAsk::Loaded);
}

#[test]
fn the_original_load_of_a_repeated_language_installs_and_meets_its_surface_on_success() {
    let mut chain = MetaChain::default();
    let first = begin(&mut chain, A, T0);
    begin(&mut chain, B, T0);
    let third = begin(&mut chain, A, T0);
    assert_eq!(chain.complete(first, Ok(()), T0 + 1), Applied::Install);
    assert_eq!(chain.outcome(first), Some(Ok(())));
    assert_eq!(chain.ask(A, T0 + 2), MetaAsk::Loaded);
    // The newest A load fails while the first one's catalog is held: the lock
    // starts, the catalog stays, the request is still met.
    assert_eq!(chain.complete(third, down(), T0 + 3), Applied::Keep);
    assert_eq!(chain.ask(A, T0 + 4), MetaAsk::Loaded);
}

#[test]
fn the_newest_load_failing_first_locks_until_the_original_one_succeeds() {
    let mut chain = MetaChain::default();
    let first = begin(&mut chain, A, T0);
    begin(&mut chain, B, T0);
    let third = begin(&mut chain, A, T0);
    assert_eq!(chain.complete(third, down(), T0 + 1), Applied::Fail);
    assert_eq!(chain.ask(A, T0 + 2), refused());
    assert_eq!(chain.complete(first, Ok(()), T0 + 3), Applied::Install);
    assert_eq!(chain.ask(A, T0 + 4), MetaAsk::Loaded);
}

#[test]
fn an_older_load_never_replaces_what_a_newer_one_installed() {
    let mut chain = MetaChain::default();
    let first = begin(&mut chain, A, T0);
    begin(&mut chain, B, T0);
    let third = begin(&mut chain, A, T0);
    assert_eq!(chain.complete(third, Ok(()), T0 + 1), Applied::Install);
    assert_eq!(chain.complete(first, Ok(()), T0 + 2), Applied::Keep);
    assert_eq!(chain.outcome(first), Some(Ok(())));
}

#[test]
fn the_other_language_is_overtaken_whatever_it_got_and_only_its_own_completion_resolves_it() {
    for answer in [Ok(()), down()] {
        let mut chain = MetaChain::default();
        begin(&mut chain, A, T0);
        let b = begin(&mut chain, B, T0);
        begin(&mut chain, A, T0);
        assert_eq!(chain.outcome(b), None, "B still runs");
        assert_eq!(chain.complete(b, answer.clone(), T0 + 1), Applied::Keep);
        assert_eq!(chain.outcome(b), Some(Ok(())), "{answer:?}");
        assert_eq!(
            chain.ask(B, T0 + 2),
            MetaAsk::Begin,
            "{answer:?}: no lock for B"
        );
    }
}

#[test]
fn a_load_of_the_desired_language_that_is_not_the_newest_does_not_fail_the_catalog_state() {
    let mut chain = MetaChain::default();
    let first = begin(&mut chain, A, T0);
    begin(&mut chain, B, T0);
    let third = begin(&mut chain, A, T0);
    // The first load failing is a failure of the desired language (the surface
    // that joined it hears it) but not of the newest load.
    assert_eq!(chain.complete(first, down(), T0 + 1), Applied::Keep);
    assert_eq!(chain.outcome(first), Some(down()));
    assert_eq!(chain.complete(third, down(), T0 + 2), Applied::Fail);
}

#[test]
fn every_order_and_result_of_three_completions_in_a_b_a() {
    let orders: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        for mask in 0..8u8 {
            let ok = |index: usize| mask & (1 << index) != 0;
            let result = |index: usize| if ok(index) { Ok(()) } else { down() };
            let case = format!("order={order:?} ok-mask={mask:03b}");
            let mut chain = MetaChain::default();
            let numbers = [
                begin(&mut chain, A, T0),
                begin(&mut chain, B, T0),
                begin(&mut chain, A, T0),
            ];
            let mut at = T0;
            for index in order {
                at += 1;
                chain.complete(numbers[index], result(index), at);
            }
            // The B load is overtaken whatever it got; both A loads deliver
            // their own result.
            assert_eq!(chain.outcome(numbers[1]), Some(Ok(())), "{case}");
            assert_eq!(chain.outcome(numbers[0]), Some(result(0)), "{case}");
            assert_eq!(chain.outcome(numbers[2]), Some(result(2)), "{case}");
            // The catalog is held if any A load succeeded. Without a success
            // the failure of A locks it: B never takes the lock.
            let want = if ok(0) || ok(2) {
                MetaAsk::Loaded
            } else {
                refused()
            };
            assert_eq!(chain.ask(A, at + 1), want, "{case}");
        }
    }
}

#[test]
fn numbers_that_were_never_issued_or_that_completed_already_change_nothing() {
    let mut chain = MetaChain::default();
    assert_eq!(
        chain.complete(1, Ok(()), T0),
        Applied::Keep,
        "no load began"
    );
    assert_eq!(chain.outcome(1), None);
    let load = begin(&mut chain, A, T0);
    assert_eq!(chain.complete(0, Ok(()), T0), Applied::Keep);
    assert_eq!(chain.complete(load + 5, Ok(()), T0), Applied::Keep);
    assert_eq!(chain.ask(A, T0), MetaAsk::Join(load));

    assert_eq!(chain.complete(load, down(), T0), Applied::Fail);
    assert_eq!(
        chain.complete(load, Ok(()), T0 + 1),
        Applied::Keep,
        "a second answer of a completed load is dropped"
    );
    assert_eq!(chain.outcome(load), Some(down()));
    assert_eq!(chain.ask(A, T0 + 1), refused());
}

#[test]
fn a_failure_stays_the_outcome_of_its_load_after_other_loads_came_and_went() {
    let mut chain = MetaChain::default();
    let failed = begin(&mut chain, A, T0);
    chain.complete(failed, down(), T0);
    let recovery = begin(&mut chain, B, T0 + 1);
    chain.complete(recovery, Ok(()), T0 + 2);
    assert_eq!(chain.outcome(failed), Some(down()));
    assert_eq!(chain.outcome(recovery), Some(Ok(())));
}

#[test]
fn the_lock_end_does_not_overflow() {
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, A, T0);
    chain.complete(load, down(), u64::MAX - 5);
    assert_eq!(chain.ask(A, u64::MAX - 1), refused());
}

// The patch in the key (`${version}:${loc}`).

const V1: &str = "16.18.1";
const V2: &str = "16.19.1";

fn key(version: &str, locale: &str) -> MetaKey {
    MetaKey::new(Some(version), locale)
}

/// Completes `chain`, whose answer named `heard`, with the manifest at
/// `version_now` once that answer was heard.
fn answer(
    chain: &mut MetaChain,
    load: u64,
    result: Result<(), String>,
    heard: &str,
    version_now: &str,
    now: u64,
) -> Applied {
    chain.complete_heard(load, result, Some(heard), Some(version_now), now)
}

#[test]
fn a_catalog_meets_the_request_of_its_patch_and_language_only() {
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, key(V1, A), T0);
    assert_eq!(
        answer(&mut chain, load, Ok(()), V1, V1, T0),
        Applied::Install
    );
    assert_eq!(chain.ask(key(V1, A), T0), MetaAsk::Loaded);
    assert_eq!(
        chain.ask(key(V2, A), T0),
        MetaAsk::Begin,
        "a new patch of the same language loads"
    );
}

#[test]
fn the_answer_names_the_patch_of_its_load_and_of_the_desired_key() {
    // The request is keyed with the patch the caller knew; the host had moved
    // on, and the answer says so.
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, key(V1, A), T0);
    assert_eq!(
        answer(&mut chain, load, Ok(()), V2, V2, T0),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&key(V2, A)));
    assert!(chain.is_desired(key(V2, A)));
    assert_eq!(chain.ask(key(V2, A), T0), MetaAsk::Loaded);
    assert_eq!(chain.ask(key(V1, A), T0), MetaAsk::Begin);
}

#[test]
fn a_joined_load_corrects_the_desired_key_of_the_request_that_joined_it() {
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, key(V1, A), T0);
    assert_eq!(chain.request(key(V1, A), T0).start, MetaStart::Chain(load));
    answer(&mut chain, load, Ok(()), V2, V2, T0);
    assert!(chain.is_desired(key(V2, A)));
}

#[test]
fn a_load_of_the_old_patch_failing_after_the_new_patch_was_heard_is_overtaken() {
    // The counterexample of the review: A on V1 with a surface joined, B after
    // the manifest moved, back to A, whose V2 load succeeds; then the old A/V1
    // load fails. `loadMeta` resolves it (`this.version === version` fails).
    let mut chain = MetaChain::default();
    let old = begin(&mut chain, key(V1, A), T0);
    let joined = chain.request(key(V1, A), T0).start;
    assert_eq!(joined, MetaStart::Chain(old));
    let b = begin(&mut chain, key(V1, B), T0 + 1);
    let new = begin(&mut chain, key(V1, A), T0 + 2);
    assert_eq!(
        answer(&mut chain, new, Ok(()), V2, V2, T0 + 3),
        Applied::Install
    );
    assert_eq!(
        answer(&mut chain, old, down(), V1, V2, T0 + 4),
        Applied::Keep,
        "the old patch's failure changes nothing"
    );
    assert_eq!(chain.outcome(old), Some(Ok(())), "its surface is met");
    assert_eq!(chain.ask(key(V2, A), T0 + 5), MetaAsk::Loaded, "no lock");
    assert_eq!(answer(&mut chain, b, Ok(()), V2, V2, T0 + 6), Applied::Keep);
    assert_eq!(chain.outcome(b), Some(Ok(())));
}

#[test]
fn a_load_of_the_desired_language_counts_only_while_its_patch_is_the_newest() {
    for result in [Ok(()), down()] {
        let mut chain = MetaChain::default();
        let load = begin(&mut chain, key(V1, A), T0);
        // An item answer told the newer patch meanwhile.
        assert_eq!(
            answer(&mut chain, load, result.clone(), V1, V2, T0 + 1),
            Applied::Keep,
            "{result:?}"
        );
        assert_eq!(chain.outcome(load), Some(Ok(())), "{result:?}");
        assert_eq!(chain.installed(), None, "{result:?}");
        assert_eq!(chain.ask(key(V1, A), T0 + 2), MetaAsk::Begin, "{result:?}");
    }
}

#[test]
fn a_late_success_of_the_old_patch_installs_nothing() {
    let mut chain = MetaChain::default();
    let old = begin(&mut chain, key(V1, A), T0);
    begin(&mut chain, key(V1, B), T0);
    let new = begin(&mut chain, key(V1, A), T0);
    answer(&mut chain, new, Ok(()), V2, V2, T0 + 1);
    assert_eq!(
        answer(&mut chain, old, Ok(()), V1, V2, T0 + 2),
        Applied::Keep
    );
    assert_eq!(chain.installed(), Some(&key(V2, A)));
}

#[test]
fn the_lock_of_the_old_patch_does_not_refuse_the_new_one() {
    let mut chain = MetaChain::default();
    let failed = begin(&mut chain, key(V1, A), T0);
    assert_eq!(
        answer(&mut chain, failed, down(), V1, V1, T0),
        Applied::Fail
    );
    assert_eq!(chain.ask(key(V1, A), T0 + 1), refused());
    assert_eq!(chain.ask(key(V2, A), T0 + 1), MetaAsk::Begin);
}

#[test]
fn a_locked_key_is_met_by_a_catalog_of_its_language_of_another_patch() {
    // ui/shared.js:493-495: `if (this.metaVersion && this.metaLocaleFile ===
    // loc) return;` inside the lock.
    let mut chain = MetaChain::default();
    let held = begin(&mut chain, key(V1, A), T0);
    answer(&mut chain, held, Ok(()), V1, V1, T0);
    let new = begin(&mut chain, key(V2, A), T0 + 1);
    assert_eq!(
        answer(&mut chain, new, down(), V2, V2, T0 + 2),
        Applied::Fail,
        "the newest load failed, the held catalog is of another key"
    );
    assert_eq!(chain.installed(), Some(&key(V1, A)), "it stays");
    assert_eq!(chain.ask(key(V2, A), T0 + 3), MetaAsk::Loaded);
    let open = chain.request(key(V2, A), T0 + 3);
    assert_eq!(open.start, MetaStart::Loaded);
    assert_eq!(open.began, None, "the lock still starts nothing");
    // A catalog of another language does not meet it.
    let mut chain = MetaChain::default();
    let other = begin(&mut chain, key(V1, B), T0);
    answer(&mut chain, other, Ok(()), V1, V1, T0);
    let failed = begin(&mut chain, key(V2, A), T0 + 1);
    answer(&mut chain, failed, down(), V2, V2, T0 + 2);
    assert_eq!(chain.ask(key(V2, A), T0 + 3), refused());
}

#[test]
fn while_the_manifest_is_due_only_a_running_load_answers_without_the_host() {
    let mut chain = MetaChain::default();
    let held = begin(&mut chain, key(V1, A), T0);
    answer(&mut chain, held, Ok(()), V1, V1, T0);
    let failed = begin(&mut chain, key(V1, B), T0 + 1);
    answer(&mut chain, failed, down(), V1, V1, T0 + 1);
    // Due: the patch may have moved, so neither the catalog nor the lock
    // answers in place of the host.
    assert_eq!(chain.ask_due(key(V1, A), true, T0 + 2), MetaAsk::Begin);
    assert_eq!(chain.ask_due(key(V1, B), true, T0 + 2), MetaAsk::Begin);
    let open = chain.request_due(key(V1, A), true, T0 + 2);
    let running = open.began.expect("the host is asked");
    assert_eq!(
        chain.ask_due(key(V1, A), true, T0 + 3),
        MetaAsk::Join(running),
        "a load on its way is joined"
    );
    // Not due: the books answer as before.
    assert_eq!(chain.ask(key(V1, B), T0 + 3), refused());
}

#[test]
fn an_answer_that_names_no_patch_keeps_the_key_of_the_request() {
    // An older host: the key guard alone, as before the patches.
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, key(V1, A), T0);
    assert_eq!(
        chain.complete_heard(load, Ok(()), None, Some(V1), T0),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&key(V1, A)));
    let load = begin(&mut chain, A, T0);
    assert_eq!(
        chain.complete_heard(load, Ok(()), None, None, T0),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&MetaKey::from(A)));
}

#[test]
fn a_failure_that_names_no_patch_is_of_the_patch_asked_for_or_the_one_learned_meanwhile() {
    // The boot: the meta load starts before any patch is known, the item
    // answer names V1 meanwhile, and the meta load fails with a text that
    // names no patch (a transport error). Its failure counts and locks V1.
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, A, T0);
    assert_eq!(
        chain.complete_heard(load, down(), None, Some(V1), T0),
        Applied::Fail
    );
    assert_eq!(chain.outcome(load), Some(down()));
    assert_eq!(chain.ask(key(V1, A), T0 + 1), refused());

    // A load asked for V1 that fails that way after V2 was heard stays a V1
    // load: overtaken, no lock.
    let mut chain = MetaChain::default();
    let old = begin(&mut chain, key(V1, A), T0);
    begin(&mut chain, key(V2, A), T0 + 1);
    assert_eq!(
        chain.complete_heard(old, down(), None, Some(V2), T0 + 2),
        Applied::Keep
    );
    assert_eq!(chain.outcome(old), Some(Ok(())));
    assert_eq!(chain.ask(key(V1, A), T0 + 3), MetaAsk::Begin);
}

#[test]
fn a_request_after_the_manifest_window_begins_its_own_load() {
    // `loadMeta` resolves `loadVersion()` before it builds the key
    // (ui/shared.js:484-486, 492): the request after the window does not join
    // the load asked before it.
    let mut chain = MetaChain::default();
    let old = begin(&mut chain, key(V1, A), T0);
    let open = chain.request_due(key(V1, A), true, T0 + 1);
    let new = open.began.expect("the request asks the host itself");
    assert_ne!(new, old);
    assert_eq!(open.start, MetaStart::Chain(new));
}

#[test]
fn until_the_manifest_is_resolved_the_old_load_keeps_its_own_outcome() {
    // `_metaDesiredKey` changes only once `loadVersion()` resolved
    // (ui/shared.js:484-487): an old load that answers before the due
    // request's answer named the patch counts as before. A success installs,
    // a failure fails the attempt that joined it and locks its key
    // (ui/shared.js:608, 614), and the new patch installs after.
    let mut chain = MetaChain::default();
    let old = begin(&mut chain, key(V1, A), T0);
    let new = chain
        .request_due(key(V1, A), true, T0 + 1)
        .began
        .expect("a load of its own");
    assert!(
        !chain.is_desired(key(V2, A)),
        "the patch is not resolved yet"
    );
    assert_eq!(
        answer(&mut chain, old, Ok(()), V1, V1, T0 + 2),
        Applied::Install
    );
    assert!(chain.counted(old));
    assert_eq!(chain.installed(), Some(&key(V1, A)));
    assert_eq!(
        answer(&mut chain, new, Ok(()), V2, V2, T0 + 3),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&key(V2, A)));
    assert!(chain.is_desired(key(V2, A)));

    let mut chain = MetaChain::default();
    let old = begin(&mut chain, key(V1, A), T0);
    let new = chain
        .request_due(key(V1, A), true, T0 + 1)
        .began
        .expect("a load of its own");
    assert_eq!(
        answer(&mut chain, old, down(), V1, V1, T0 + 2),
        Applied::Keep
    );
    assert_eq!(chain.outcome(old), Some(down()), "its attempt fails");
    assert!(chain.counted(old), "its failure counts");
    assert_eq!(
        answer(&mut chain, new, Ok(()), V2, V2, T0 + 3),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&key(V2, A)));
    assert_eq!(chain.ask(key(V2, A), T0 + 4), MetaAsk::Loaded);
}

#[test]
fn once_the_manifest_is_resolved_the_old_load_counts_no_more() {
    // After the due request's answer named V2, the old V1 load answers: its
    // key is no longer the desired one (ui/shared.js:587, 608, 614).
    for result in [Ok(()), down()] {
        let mut chain = MetaChain::default();
        let old = begin(&mut chain, key(V1, A), T0);
        let new = chain
            .request_due(key(V1, A), true, T0 + 1)
            .began
            .expect("a load of its own");
        assert_eq!(
            answer(&mut chain, new, Ok(()), V2, V2, T0 + 2),
            Applied::Install
        );
        assert_eq!(
            answer(&mut chain, old, result.clone(), V1, V2, T0 + 3),
            Applied::Keep,
            "{result:?}"
        );
        assert_eq!(chain.outcome(old), Some(Ok(())), "{result:?}");
        assert!(!chain.counted(old));
        assert_eq!(chain.installed(), Some(&key(V2, A)));
        assert_eq!(chain.ask(key(V2, A), T0 + 4), MetaAsk::Loaded);
    }
}

#[test]
fn a_language_switch_while_the_manifest_is_due_drops_the_old_language_at_once() {
    // `this.requestedLocale() !== loc` (ui/shared.js:587): the language of
    // the newest request counts at once, only its patch waits for the answer.
    let mut chain = MetaChain::default();
    let old = begin(&mut chain, key(V1, A), T0);
    let other = chain
        .request_due(key(V1, B), true, T0 + 1)
        .began
        .expect("a load of the other language");
    assert_eq!(
        answer(&mut chain, old, Ok(()), V1, V1, T0 + 2),
        Applied::Keep
    );
    assert_eq!(chain.outcome(old), Some(Ok(())));
    assert_eq!(chain.installed(), None);
    assert_eq!(
        answer(&mut chain, other, Ok(()), V2, V2, T0 + 3),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&key(V2, B)));
}

#[test]
fn requests_while_the_manifest_is_due_share_their_load_and_a_later_known_one_joins_it() {
    let mut chain = MetaChain::default();
    let due = chain
        .request_due(key(V1, A), true, T0)
        .began
        .expect("a load");
    assert_eq!(chain.ask_due(key(V1, A), true, T0 + 1), MetaAsk::Join(due));
    assert_eq!(chain.ask(key(V1, A), T0 + 1), MetaAsk::Join(due));
    // When the window answers with the same patch, the load counts.
    assert_eq!(
        answer(&mut chain, due, Ok(()), V1, V1, T0 + 2),
        Applied::Install
    );
}

#[test]
fn a_cold_fallback_is_held_under_its_own_patch_and_locks_the_newest_key() {
    // ui/shared.js:488-495, 599-605.
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, key(V2, A), T0);
    assert_eq!(
        chain.complete_result(
            load,
            MetaResult::Fallback {
                version: V1.to_owned(),
                error: "CDN down".to_owned(),
                retry_after_ms: None,
            },
            Some(V2),
            Some(V2),
            T0,
        ),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&key(V1, A)));
    assert_eq!(chain.outcome(load), Some(Ok(())));
    assert_eq!(
        chain.ask(key(V2, A), T0 + FAILURE_LOCK_MS - 1),
        MetaAsk::Loaded
    );
    assert_eq!(chain.ask(key(V2, B), T0 + 1), MetaAsk::Begin);
    assert_eq!(chain.ask(key(V2, A), T0 + FAILURE_LOCK_MS), MetaAsk::Begin);
    let retry = begin(&mut chain, key(V2, A), T0 + FAILURE_LOCK_MS);
    assert_eq!(
        answer(&mut chain, retry, Ok(()), V2, V2, T0 + FAILURE_LOCK_MS),
        Applied::Install
    );
    assert_eq!(chain.installed(), Some(&key(V2, A)));
}

#[test]
fn a_fallback_while_a_catalog_is_held_is_a_failure_of_the_newest_patch() {
    // Only a cold start tries the predecessor (`!this.metaVersion`,
    // ui/shared.js:500-501).
    let mut chain = MetaChain::default();
    let held = begin(&mut chain, key(V2, B), T0);
    answer(&mut chain, held, Ok(()), V2, V2, T0);
    let load = begin(&mut chain, key(V2, A), T0 + 1);
    assert_eq!(
        chain.complete_result(
            load,
            MetaResult::Fallback {
                version: V1.to_owned(),
                error: "CDN down".to_owned(),
                retry_after_ms: None,
            },
            Some(V2),
            Some(V2),
            T0 + 2,
        ),
        Applied::Fail
    );
    assert_eq!(
        chain.installed(),
        Some(&key(V2, B)),
        "the catalog held stays"
    );
    assert_eq!(chain.outcome(load), Some(down()));
    assert_eq!(chain.ask(key(V2, A), T0 + 3), refused());
    assert_eq!(
        chain.ask(key(V2, A), T0 + 2 + FAILURE_LOCK_MS),
        MetaAsk::Begin
    );
}

#[test]
fn a_retry_after_longer_than_the_backoff_holds_the_lock() {
    // `Math.max(Date.now() + REVALIDATE_BACKOFF_MS, error.retryAt || 0)`.
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, key(V1, A), T0);
    chain.complete_result(
        load,
        MetaResult::Failed {
            error: "CDN down".to_owned(),
            retry_after_ms: Some(300_000),
        },
        Some(V1),
        Some(V1),
        T0,
    );
    assert_eq!(chain.ask(key(V1, A), T0 + FAILURE_LOCK_MS), refused());
    assert_eq!(chain.ask(key(V1, A), T0 + 299_999), refused());
    assert_eq!(chain.ask(key(V1, A), T0 + 300_000), MetaAsk::Begin);
    // A shorter wait leaves the backoff.
    let mut chain = MetaChain::default();
    let load = begin(&mut chain, key(V1, A), T0);
    chain.complete_result(
        load,
        MetaResult::Failed {
            error: "CDN down".to_owned(),
            retry_after_ms: Some(5_000),
        },
        Some(V1),
        Some(V1),
        T0,
    );
    assert_eq!(chain.ask(key(V1, A), T0 + FAILURE_LOCK_MS - 1), refused());
    assert_eq!(chain.ask(key(V1, A), T0 + FAILURE_LOCK_MS), MetaAsk::Begin);
}
