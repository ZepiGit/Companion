//! Unit test for the sequence counter of async chains: only the newest
//! response renders. The pattern is the JS convention (ui/main.js `recSeq`,
//! `historySeq`, `profileRenderSeq`; ui/shared.js `_metaDesiredKey` guards),
//! ported as a pure view model for the Dioxus data layer.

use companion_core::sequence::LoadSequence;

#[test]
fn the_newest_started_chain_is_current() {
    let mut seq = LoadSequence::default();
    let first = seq.begin();
    assert!(seq.is_current(first), "the only started chain is current");
    let second = seq.begin();
    assert!(seq.is_current(second), "the newest chain is current");
    assert!(
        !seq.is_current(first),
        "an older chain is stale once a newer one started"
    );
}

#[test]
fn never_started_and_future_numbers_are_not_current() {
    let mut seq = LoadSequence::default();
    let current = seq.begin();
    assert!(!seq.is_current(0), "no chain ran before the first begin()");
    assert!(
        !seq.is_current(current + 1),
        "a number the counter never issued must not pass"
    );
}

#[test]
fn the_current_number_is_the_one_a_response_must_carry() {
    let mut seq = LoadSequence::default();
    assert_eq!(seq.current(), 0, "nothing started yet");
    let first = seq.begin();
    assert_eq!(seq.current(), first);
    assert!(seq.is_current(seq.current()));
    seq.begin();
    assert!(
        !seq.is_current(first),
        "the number read before the next begin() is stale"
    );
}

#[test]
fn sequences_are_issued_in_order() {
    let mut seq = LoadSequence::default();
    let a = seq.begin();
    let b = seq.begin();
    let c = seq.begin();
    assert!(
        a < b && b < c,
        "numbers increase, so staleness is comparable"
    );
}
