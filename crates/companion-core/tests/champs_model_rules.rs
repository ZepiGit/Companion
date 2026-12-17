//! Unit tests for the rules of the Champs tab's left column beyond the
//! golden replays in `champs_model.rs`: locale ordering and rank tables,
//! the selection scope (queue, role, rank, region), the tier list window
//! and its load state machine (cached path, stale answers, failure lock),
//! the Mayhem hub and pool load, the deep dive, and the augment source
//! envelopes.

use std::cmp::Ordering;

use companion_core::champs_model::{
    augment_source, deep_dive_content, dive_toggle, filter_champs, locale_compare,
    pos_after_mode_change, quick_pick_all_ids, rank_option, rec_region, rec_tier, replace_tokens,
    tier_open_position, tier_role_disabled, tier_table, AugmentEntry, ChampLoad, ChampRef,
    ChampSel, DiveToggle, HubView, MayhemHub, MayhemPools, MetaStart, NameRanks, PoolLoad,
    ScopeNote, TierListState, TierQueue, TierRequest, TierRole, TierRow, TierSelection, TierShown,
    MAYHEM_VISIBLE_CARDS, POS_TABS, RANK_OPTIONS,
};
use companion_core::shell::Mode;
use serde_json::{json, Value};

#[test]
fn locale_compare_orders_by_base_letter_before_case_and_accent() {
    assert_eq!(
        locale_compare("a", "B"),
        Ordering::Less,
        "case is no primary difference"
    );
    assert_eq!(
        locale_compare("ahri", "Ahri"),
        Ordering::Less,
        "lowercase first on a tie"
    );
    assert_eq!(
        locale_compare("Zoe", "Zoë"),
        Ordering::Less,
        "the plain letter before the accent"
    );
    assert_eq!(
        locale_compare("Zoë", "Zof"),
        Ordering::Less,
        "the base letter beats the accent"
    );
    assert_eq!(locale_compare("Ahri", "Ahri"), Ordering::Equal);
}

#[test]
fn locale_compare_puts_space_and_punctuation_before_digits_before_letters() {
    assert_eq!(
        locale_compare("Nunu", "Nunu & Willump"),
        Ordering::Less,
        "a prefix sorts first"
    );
    assert_eq!(locale_compare("Kha'Zix", "KhaZix"), Ordering::Less);
    assert_eq!(locale_compare("Dr. Mundo", "Draven"), Ordering::Less);
    assert_eq!(locale_compare("1", "a"), Ordering::Less);
    assert_eq!(
        locale_compare("a b", "ab"),
        Ordering::Less,
        "a space sorts before a letter"
    );
}

#[test]
fn autocomplete_cuts_at_the_limit_after_ordering() {
    let champs: Vec<ChampRef> = ["Zed", "Zeri", "Zac", "Azir"]
        .iter()
        .enumerate()
        .map(|(index, name)| ChampRef {
            id: index as i64 + 1,
            name: (*name).to_owned(),
        })
        .collect();
    let names: Vec<_> = filter_champs(&champs, "z", 2, None)
        .into_iter()
        .map(|champ| champ.name)
        .collect();
    assert_eq!(
        names,
        ["Zac", "Zed"],
        "prefix hits first, sorted, then the cut"
    );
    assert!(filter_champs(&champs, "z", 0, None).is_empty());
}

fn roster_of(names: &[&str]) -> Vec<ChampRef> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| ChampRef {
            id: index as i64 + 1,
            name: (*name).to_owned(),
        })
        .collect()
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// A table the way the app gets it: ask for the names, apply the answer.
fn ranks_for(roster: &[ChampRef], order: &[&str]) -> NameRanks {
    let names: Vec<String> = roster.iter().map(|champ| champ.name.clone()).collect();
    let mut ranks = NameRanks::default();
    let seq = ranks.request(&names);
    assert!(ranks.apply(seq, strings(order)), "the answer is accepted");
    ranks
}

fn names_of(champs: Vec<ChampRef>) -> Vec<String> {
    champs.into_iter().map(|champ| champ.name).collect()
}

/// The order of `da-DK`: "Aa" sorts like "Å", behind "Z".
const DANISH: [&str; 4] = ["Ahri", "Zyra", "Zaahen", "Aatrox"];

#[test]
fn a_rank_table_decides_both_sorts_instead_of_the_root_order() {
    let roster = roster_of(&["Aatrox", "Zaahen", "Ahri", "Zyra"]);
    let ranks = ranks_for(&roster, &DANISH);

    // Root order: Aatrox, Ahri. The WebView's order puts Aatrox last.
    assert_eq!(
        names_of(filter_champs(&roster, "a", 8, None)),
        ["Aatrox", "Ahri", "Zaahen", "Zyra"],
        "the root order is the fallback"
    );
    assert_eq!(
        names_of(filter_champs(&roster, "a", 8, Some(&ranks))),
        ["Ahri", "Aatrox", "Zyra", "Zaahen"],
        "the starts-with group and the contains group both follow the table"
    );

    // Favorites first, each group in the WebView's order.
    let all = quick_pick_all_ids(&roster, &[1, 2], Some(&ranks));
    assert_eq!(all, [2, 1, 3, 4], "Zaahen, Aatrox; then Ahri, Zyra");
    assert_eq!(quick_pick_all_ids(&roster, &[1, 2], None), [1, 2, 3, 4]);
}

#[test]
fn a_name_the_table_lacks_leaves_the_whole_sort_on_the_root_order() {
    // The table was built for another catalog: mixing its ranks with the root
    // order would compare things that were never sorted together.
    let roster = roster_of(&["Aatrox", "Ahri", "Zyra"]);
    let other = roster_of(&["Ahri", "Aatrox"]);
    let ranks = ranks_for(&other, &["Ahri", "Aatrox"]);
    assert_eq!(
        quick_pick_all_ids(&roster, &[], Some(&ranks)),
        [1, 2, 3],
        "Zyra is not in the table: the whole list is sorted on the root order"
    );
    // A group the table does hold in full follows it, whatever else the
    // roster has: the starts-with group is Ahri and Aatrox, Zyra only contains.
    assert_eq!(
        names_of(filter_champs(&roster, "a", 8, Some(&ranks))),
        ["Ahri", "Aatrox", "Zyra"]
    );
}

#[test]
fn equal_ranks_keep_the_roster_order_like_a_stable_sort() {
    let roster = roster_of(&["Kai", "Kai", "Ahri"]);
    let ranks = ranks_for(&roster, &["Ahri", "Kai", "Kai"]);
    assert_eq!(quick_pick_all_ids(&roster, &[], Some(&ranks)), [3, 1, 2]);
}

#[test]
fn an_answer_for_an_older_catalog_is_dropped() {
    let english = roster_of(&["Aatrox", "Ahri"]);
    let german = roster_of(&["Ahri", "Zoë"]);
    let mut ranks = NameRanks::default();
    let old = ranks.request(&strings(&["Aatrox", "Ahri"]));
    let new = ranks.request(&strings(&["Ahri", "Zoë"]));

    // The newer catalog's answer arrives first, the older one afterwards.
    assert!(ranks.apply(new, strings(&["Zoë", "Ahri"])));
    assert!(
        !ranks.apply(old, strings(&["Ahri", "Aatrox"])),
        "the answer of the older request must not replace the table"
    );
    assert_eq!(quick_pick_all_ids(&german, &[], Some(&ranks)), [2, 1]);
    assert_eq!(
        quick_pick_all_ids(&english, &[], Some(&ranks)),
        [1, 2],
        "the older roster is not covered: root order"
    );
}

#[test]
fn a_late_answer_for_the_same_names_cannot_replace_the_newer_one() {
    // The names alone cannot tell the answers apart; only the number can.
    let names = strings(&["Aatrox", "Ahri"]);
    let mut ranks = NameRanks::default();
    let old = ranks.request(&names);
    let new = ranks.request(&names);
    assert!(ranks.apply(new, strings(&["Ahri", "Aatrox"])));
    assert!(!ranks.apply(old, strings(&["Aatrox", "Ahri"])));
    assert_eq!(ranks.rank("Ahri"), Some(0), "the newer answer stands");
    assert_eq!(ranks.rank("Aatrox"), Some(1));
}

#[test]
fn an_answer_that_is_not_the_asked_names_is_dropped() {
    let mut ranks = NameRanks::default();
    let seq = ranks.request(&strings(&["Ahri", "Zyra"]));
    for bad in [
        strings(&["Ahri"]),
        strings(&["Ahri", "Zyra", "Zed"]),
        strings(&["Ahri", "Ahri"]),
        strings(&["Ahri", "Zed"]),
    ] {
        assert!(!ranks.apply(seq, bad.clone()), "{bad:?}");
        assert_eq!(ranks.rank("Ahri"), None, "no table from a wrong answer");
    }
    assert!(ranks.apply(seq, strings(&["Zyra", "Ahri"])));
    assert_eq!(ranks.rank("Zyra"), Some(0));
    assert_eq!(ranks.rank("Ahri"), Some(1));
}

#[test]
fn a_request_keeps_the_table_it_replaces_until_the_answer_is_in() {
    let roster = roster_of(&["Ahri", "Zaahen", "Aatrox"]);
    let mut ranks = ranks_for(&roster, &["Ahri", "Zaahen", "Aatrox"]);
    let seq = ranks.request(&strings(&["Ahri", "Aatrox", "Zyra"]));
    assert_eq!(
        quick_pick_all_ids(&roster, &[], Some(&ranks)),
        [1, 2, 3],
        "a name that both catalogs have keeps its place meanwhile"
    );
    assert!(ranks.apply(seq, strings(&["Ahri", "Zyra", "Aatrox"])));
    assert_eq!(ranks.rank("Zyra"), Some(1));
    assert_eq!(
        ranks.rank("Zaahen"),
        None,
        "the new answer replaces the table"
    );
}

#[test]
fn the_role_is_sent_only_for_summoners_rift() {
    for role in TierRole::ALL {
        let sr = TierSelection::new(TierQueue::Sr, role, None, None);
        assert_eq!(
            sr.role,
            role.as_str(),
            "Summoner's Rift keeps the chosen role"
        );
        for queue in [TierQueue::Aram, TierQueue::Arena] {
            let other = TierSelection::new(queue, role, None, None);
            assert_eq!(
                other.role, "ALL",
                "{queue:?} has no roles, whatever the row holds"
            );
        }
    }
}

#[test]
fn the_role_row_is_live_only_for_summoners_rift() {
    assert!(!tier_role_disabled(TierQueue::Sr));
    assert!(tier_role_disabled(TierQueue::Aram));
    assert!(tier_role_disabled(TierQueue::Arena));
}

#[test]
fn the_selection_identity_carries_queue_role_rank_and_region() {
    let selection = TierSelection::new(TierQueue::Sr, TierRole::Top, Some("diamond"), Some("EUW"));
    assert_eq!(selection.cache_key(), "SR:TOP:diamond:EUW");
    let default = TierSelection::new(TierQueue::Aram, TierRole::Mid, None, Some(""));
    assert_eq!(default.cache_key(), "ARAM:ALL:all:GLOBAL");
    assert_eq!(
        rec_tier(Some("")),
        "emerald",
        "an empty stored value is the default"
    );
    assert_eq!(rec_region(Some("KR")), "KR");
}

#[test]
fn the_queue_follows_the_mode_including_mayhem() {
    assert_eq!(TierQueue::for_mode(Mode::Rift), Some(TierQueue::Sr));
    assert_eq!(TierQueue::for_mode(Mode::Aram), Some(TierQueue::Aram));
    assert_eq!(TierQueue::for_mode(Mode::Mayhem), Some(TierQueue::Mayhem));
    assert_eq!(TierQueue::for_mode(Mode::Arena), Some(TierQueue::Arena));
    for queue in TierQueue::ALL {
        assert_eq!(TierQueue::from_wire(queue.as_str()), Some(queue));
    }
}

#[test]
fn an_unknown_rank_shows_the_first_option() {
    assert_eq!(rank_option("emerald").value, "emerald");
    assert_eq!(rank_option("bogus").value, RANK_OPTIONS[0].value);
    assert_eq!(
        rank_option("all").label,
        None,
        "the all-ranks label is an i18n key"
    );
}

#[test]
fn the_mode_chip_drives_the_position_scope() {
    assert_eq!(pos_after_mode_change(Mode::Arena, "AUTO"), Some("ARENA"));
    assert_eq!(pos_after_mode_change(Mode::Arena, "ARENA"), None);
    assert_eq!(pos_after_mode_change(Mode::Aram, "TOP"), Some("ARAM"));
    assert_eq!(pos_after_mode_change(Mode::Mayhem, "ARAM"), Some("MAYHEM"));
    assert_eq!(pos_after_mode_change(Mode::Rift, "ARAM"), Some("AUTO"));
    assert_eq!(pos_after_mode_change(Mode::Rift, "ARENA"), Some("AUTO"));
    assert_eq!(pos_after_mode_change(Mode::Rift, "MAYHEM"), Some("AUTO"));
    assert_eq!(
        pos_after_mode_change(Mode::Rift, "TOP"),
        None,
        "a lane stays a lane"
    );
    assert_eq!(POS_TABS.iter().filter(|tab| tab.mode_tab).count(), 2);
}

#[test]
fn opening_a_tier_row_selects_its_role_or_the_queue() {
    assert_eq!(tier_open_position(Some("SR"), Some("MID")), "MID");
    assert_eq!(tier_open_position(Some("SR"), Some("ALL")), "AUTO");
    assert_eq!(tier_open_position(Some("SR"), None), "AUTO");
    assert_eq!(tier_open_position(Some("SR"), Some("")), "AUTO");
    assert_eq!(tier_open_position(Some("ARAM"), Some("MID")), "ARAM");
    assert_eq!(tier_open_position(Some("ARENA"), None), "ARENA");
    assert_eq!(tier_open_position(Some("MAYHEM"), Some("MID")), "MAYHEM");
}

fn rows(count: usize) -> Vec<TierRow> {
    (0..count)
        .map(|index| TierRow {
            champion_id: index as i64 + 1,
            tier: Some("S".to_owned()),
            rank: Some(index as i64 + 1),
            win_rate: Some(0.5),
            pick_rate: Some(0.1),
            ..TierRow::default()
        })
        .collect()
}

#[test]
fn tier_sort_keeps_missing_last_and_ties_stable() {
    use companion_core::champs_model::{sort_tier_rows, TierSort};
    let mut rows = vec![
        TierRow {
            champion_id: 1,
            win_rate: Some(0.5),
            ..TierRow::default()
        },
        TierRow {
            champion_id: 2,
            win_rate: None,
            ..TierRow::default()
        },
        TierRow {
            champion_id: 3,
            win_rate: Some(0.5),
            ..TierRow::default()
        },
    ];
    sort_tier_rows(&mut rows, TierSort::WinRate, true);
    assert_eq!(
        rows.iter().map(|row| row.champion_id).collect::<Vec<_>>(),
        vec![1, 3, 2]
    );
    sort_tier_rows(&mut rows, TierSort::WinRate, false);
    assert_eq!(
        rows.iter().map(|row| row.champion_id).collect::<Vec<_>>(),
        vec![1, 3, 2]
    );
}

#[test]
fn ranking_excludes_small_samples_before_search_and_sorts_the_full_list() {
    use companion_core::champs_model::{qualify_tier_rows, tier_table_sorted, TierSort};
    use companion_core::i18n::Lang;
    let mut roster = rows(25);
    for row in &mut roster {
        row.games = Some(100);
    }
    roster[0].games = Some(99);
    roster[0].appearances = Some(120);
    roster[1].games = Some(3);
    roster[24].games = Some(5093);
    qualify_tier_rows(&mut roster);
    let name = |id| Some(format!("C{id}"));
    let sorted = |query, best| {
        tier_table_sorted(
            &roster,
            query,
            &name,
            false,
            TierSort::Games,
            best,
            Lang::En,
        )
    };
    let best = sorted("", true);
    assert_eq!(best.rows.len(), 23);
    assert_eq!(best.rows[0].champion_id, 25);
    assert_eq!(best.rows[0].rank, "23");
    assert_eq!(best.rows[0].games, "5,093");
    let worst = sorted("", false);
    assert_eq!(worst.rows[0].champion_id, 3);
    assert_eq!(worst.rows[0].rank, "1");
    assert_eq!(worst.rows[0].games, "100");
    assert_eq!(sorted("C25", true).rows[0].rank, "23");
    assert_eq!(sorted("C1", true).total, 10);
}

#[test]
fn the_window_is_twenty_rows_and_the_toggle_starts_above_it() {
    let name_of = |id: i64| Some(format!("Champ {id}"));
    let at_twenty = tier_table(&rows(20), "", &name_of, false);
    assert_eq!((at_twenty.rows.len(), at_twenty.collapsible()), (20, false));
    let at_twenty_one = tier_table(&rows(21), "", &name_of, false);
    assert_eq!(
        (at_twenty_one.rows.len(), at_twenty_one.collapsible()),
        (20, true)
    );
    let expanded = tier_table(&rows(21), "", &name_of, true);
    assert_eq!(expanded.rows.len(), 21);
}

#[test]
fn a_row_without_a_name_uses_up_a_window_slot() {
    // Ids 1 and 2 are unknown: the window cuts at 20 entries first, then the
    // unknown ones drop out, so only 18 rows remain.
    let name_of = |id: i64| (id > 2).then(|| format!("Champ {id}"));
    let table = tier_table(&rows(25), "", &name_of, false);
    assert_eq!(table.rows.len(), 18);
    assert_eq!(table.total, 25);
}

#[test]
fn the_search_filters_before_the_window() {
    let name_of = |id: i64| Some(format!("Champ {id}"));
    let table = tier_table(&rows(30), "champ 2", &name_of, false);
    // Ids 2 and 20..=29 contain "champ2".
    assert_eq!(table.total, 11);
    assert_eq!(table.rows.len(), 11);
    assert!(table.rows.iter().all(|row| row.name.starts_with("Champ 2")));
}

#[test]
fn the_tier_list_loads_cached_forces_and_ignores_stale_answers() {
    let mut state: TierListState<&str> = TierListState::new();
    assert_eq!(state.shown(), TierShown::Idle);
    let TierRequest::Fetch { seq: first } = state.request("a", false, MetaStart::Loaded) else {
        panic!("a new key fetches");
    };
    assert_eq!(state.shown(), TierShown::Loading);
    assert!(state.apply(first, Ok("list a")));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    assert_eq!(
        state.request("a", false, MetaStart::Loaded),
        TierRequest::Cached
    );
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    assert!(matches!(
        state.request("a", true, MetaStart::Loaded),
        TierRequest::Fetch { .. }
    ));
}

#[test]
fn a_key_counts_as_cached_only_after_both_halves_met_and_without_force() {
    let mut state: TierListState<&str> = TierListState::new();
    assert!(!state.is_cached("a", false), "nothing was loaded");
    let seq = fetch_on_chain(&mut state, "a", 1);
    assert!(
        !state.is_cached("a", false),
        "an attempt in flight is no cache"
    );
    state.apply(seq, Ok("list a"));
    assert!(!state.is_cached("a", false), "the meta half is still out");
    state.meta_settled(1, Ok(()));
    assert!(state.is_cached("a", false));
    assert!(!state.is_cached("a", true), "force asks for a refetch");
    assert!(!state.is_cached("b", false));
    // Looking does not start an attempt: the list stays what it was.
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
}

#[test]
fn the_cached_path_also_retires_the_fetch_still_on_its_way() {
    let mut state: TierListState<&str> = TierListState::new();
    let TierRequest::Fetch { seq } = state.request("a", false, MetaStart::Loaded) else {
        panic!("fetch");
    };
    state.apply(seq, Ok("list a"));
    // The user moves on to "b" (fetch in flight) and back to the cached "a".
    let TierRequest::Fetch { seq: late } = state.request("b", false, MetaStart::Loaded) else {
        panic!("fetch");
    };
    assert_eq!(
        state.request("a", false, MetaStart::Loaded),
        TierRequest::Cached
    );
    assert!(
        !state.apply(late, Ok("list b")),
        "the answer for b is stale now"
    );
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    assert!(
        !state.apply(late, Err("late failure".to_owned())),
        "a stale failure is dropped as well"
    );
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    // The dropped answer was not cached either: "b" fetches again.
    assert!(matches!(
        state.request("b", false, MetaStart::Loaded),
        TierRequest::Fetch { .. }
    ));
}

/// A fetch whose attempt waits for the meta load `chain`.
fn fetch_on_chain(state: &mut TierListState<&'static str>, key: &str, chain: u64) -> u64 {
    let TierRequest::Fetch { seq } = state.request(key, false, MetaStart::Chain(chain)) else {
        panic!("fetch");
    };
    seq
}

/// A fetch whose attempt finds the catalog loaded.
fn fetch_on_loaded(state: &mut TierListState<&'static str>, key: &str) -> u64 {
    let TierRequest::Fetch { seq } = state.request(key, false, MetaStart::Loaded) else {
        panic!("fetch");
    };
    seq
}

fn is_cached(state: &mut TierListState<&'static str>, key: &str) -> bool {
    state.request(key, false, MetaStart::Loaded) == TierRequest::Cached
}

#[test]
fn a_loaded_catalog_meets_the_meta_half_at_the_start() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_loaded(&mut state, "a");
    assert_eq!(state.waiting_on_meta(), None);
    assert!(state.apply(seq, Ok("list a")));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    assert!(is_cached(&mut state, "a"));
}

#[test]
fn the_meta_first_leaves_the_loading_card_until_the_answer_is_in() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_chain(&mut state, "a", 1);
    assert_eq!(state.waiting_on_meta(), Some(1));
    assert!(state.meta_settled(1, Ok(())));
    assert_eq!(state.waiting_on_meta(), None, "the half is met");
    assert_eq!(state.shown(), TierShown::Loading);
    assert!(state.apply(seq, Ok("list a")));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    assert!(is_cached(&mut state, "a"));
}

#[test]
fn the_answer_first_is_provisional_until_the_meta_half_is_met() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_loaded(&mut state, "a");
    state.apply(seq, Ok("list a"));

    let seq = fetch_on_chain(&mut state, "b", 3);
    assert!(state.apply(seq, Ok("list b")), "the answer is accepted");
    assert_eq!(state.shown(), TierShown::Loading, "but not shown yet");
    state.search_edited();
    assert_eq!(
        state.shown(),
        TierShown::Ready(&"list a"),
        "a redraw still draws the data the container holds"
    );
    assert_eq!(state.waiting_on_meta(), Some(3));

    assert!(state.meta_settled(3, Ok(())));
    assert_eq!(state.shown(), TierShown::Ready(&"list b"));
    assert!(is_cached(&mut state, "b"));
}

#[test]
fn the_answer_first_then_a_meta_failure_leaves_neither_list_nor_cache() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_loaded(&mut state, "a");
    state.apply(seq, Ok("list a"));

    let seq = fetch_on_chain(&mut state, "b", 3);
    assert!(state.apply(seq, Ok("list b")));
    assert!(state.meta_settled(3, Err("CDN down".to_owned())));
    assert_eq!(state.shown(), TierShown::Failed("CDN down"));
    state.search_edited();
    assert_eq!(
        state.shown(),
        TierShown::Failed("CDN down"),
        "neither the held list nor the previous one is drawn again"
    );
    assert!(
        !is_cached(&mut state, "b"),
        "the held list never reached the cache"
    );
}

#[test]
fn the_meta_failing_first_ends_the_attempt_whatever_the_answer_does() {
    for late in [Ok("list a"), Err("late failure".to_owned())] {
        let mut state: TierListState<&str> = TierListState::new();
        let seq = fetch_on_chain(&mut state, "a", 1);
        assert!(state.meta_settled(1, Err("CDN down".to_owned())));
        assert_eq!(state.shown(), TierShown::Failed("CDN down"));
        assert!(
            !state.apply(seq, late.clone()),
            "the answer of a failed attempt is dropped ({late:?})"
        );
        assert_eq!(state.shown(), TierShown::Failed("CDN down"));
        assert!(!is_cached(&mut state, "a"), "{late:?} was not cached");
    }
}

#[test]
fn the_meta_first_then_a_failed_fetch_fails_the_attempt() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_chain(&mut state, "a", 1);
    assert!(state.meta_settled(1, Ok(())));
    assert!(state.apply(seq, Err("offline".to_owned())));
    assert_eq!(state.shown(), TierShown::Failed("offline"));
    assert!(!is_cached(&mut state, "a"));
}

#[test]
fn the_fetch_failing_first_ends_the_attempt_and_the_meta_changes_nothing() {
    for meta in [Ok(()), Err("CDN down".to_owned())] {
        let mut state: TierListState<&str> = TierListState::new();
        let seq = fetch_on_chain(&mut state, "a", 1);
        assert!(state.apply(seq, Err("offline".to_owned())));
        assert!(
            !state.meta_settled(1, meta.clone()),
            "nothing waits for the meta any more ({meta:?})"
        );
        assert_eq!(
            state.shown(),
            TierShown::Failed("offline"),
            "the first failure stays"
        );
        assert!(!is_cached(&mut state, "a"));
    }
}

#[test]
fn a_meta_result_of_another_chain_is_not_this_attempts() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_chain(&mut state, "a", 1);
    assert!(!state.meta_settled(2, Err("later chain".to_owned())));
    assert_eq!(
        state.shown(),
        TierShown::Loading,
        "a later failure is not ours"
    );
    assert!(!state.meta_settled(2, Ok(())));
    assert_eq!(state.waiting_on_meta(), Some(1));
    assert!(state.apply(seq, Ok("list a")));
    assert_eq!(
        state.shown(),
        TierShown::Loading,
        "a later success does not meet our half"
    );
    assert!(state.meta_settled(1, Ok(())));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
}

#[test]
fn a_meta_failure_after_the_half_was_met_does_not_touch_the_attempt() {
    // The catalog is loaded, the fetch is out, then a locale reload fails.
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_loaded(&mut state, "a");
    assert!(!state.meta_settled(5, Err("reload failed".to_owned())));
    assert_eq!(state.shown(), TierShown::Loading);
    assert!(state.apply(seq, Ok("list a")));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    assert!(is_cached(&mut state, "a"), "the list reached the cache");

    // Same for an attempt that met its half on the chain itself.
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_chain(&mut state, "a", 1);
    assert!(state.meta_settled(1, Ok(())));
    assert!(!state.meta_settled(1, Err("repeated".to_owned())));
    assert!(state.apply(seq, Ok("list a")));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
}

#[test]
fn a_later_meta_recovery_does_not_revive_a_failed_attempt() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_chain(&mut state, "a", 1);
    assert!(state.meta_settled(1, Err("CDN down".to_owned())));
    assert!(
        !state.meta_settled(2, Ok(())),
        "the recovery is another chain"
    );
    assert!(!state.apply(seq, Ok("list a")));
    assert_eq!(
        state.shown(),
        TierShown::Failed("CDN down"),
        "the error card stays until a retry"
    );

    // The retry is a new attempt and loads normally.
    let TierRequest::Fetch { seq } = state.request("a", true, MetaStart::Chain(3)) else {
        panic!("the retry fetches");
    };
    assert_eq!(state.shown(), TierShown::Loading);
    assert!(state.meta_settled(3, Ok(())));
    assert!(state.apply(seq, Ok("list a")));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
}

#[test]
fn a_start_on_a_failed_meta_fails_at_once_with_the_fetch_still_out() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_loaded(&mut state, "a");
    state.apply(seq, Ok("list a"));

    let TierRequest::Fetch { seq } =
        state.request("b", false, MetaStart::Failed("CDN down".to_owned()))
    else {
        panic!("the fetch starts all the same");
    };
    assert_eq!(state.shown(), TierShown::Failed("CDN down"));
    state.search_edited();
    assert_eq!(
        state.shown(),
        TierShown::Failed("CDN down"),
        "the previous list is gone"
    );
    assert_eq!(state.waiting_on_meta(), None);
    assert!(!state.apply(seq, Ok("list b")), "the answer is dropped");
    assert_eq!(state.shown(), TierShown::Failed("CDN down"));
    assert!(!is_cached(&mut state, "b"));
}

#[test]
fn the_newest_attempt_owns_the_meta_half() {
    // Two attempts wait for the same chain: only the newer one is decided by it.
    let mut state: TierListState<&str> = TierListState::new();
    let old = fetch_on_chain(&mut state, "a", 1);
    let new = fetch_on_chain(&mut state, "b", 1);
    assert!(state.meta_settled(1, Err("CDN down".to_owned())));
    assert!(!state.apply(old, Ok("list a")));
    assert!(!state.apply(new, Ok("list b")));
    assert_eq!(state.shown(), TierShown::Failed("CDN down"));

    // A newer attempt whose half is already met is not failed by the chain
    // the older one waited for.
    let mut state: TierListState<&str> = TierListState::new();
    let old = fetch_on_chain(&mut state, "a", 1);
    let new = fetch_on_loaded(&mut state, "b");
    assert!(!state.meta_settled(1, Err("CDN down".to_owned())));
    assert!(!state.apply(old, Ok("list a")), "the older answer is stale");
    assert!(state.apply(new, Ok("list b")));
    assert_eq!(state.shown(), TierShown::Ready(&"list b"));
}

#[test]
fn a_settled_list_and_the_cached_path_have_no_meta_half() {
    let mut state: TierListState<&str> = TierListState::new();
    assert!(
        !state.meta_settled(1, Err("early".to_owned())),
        "nothing was requested"
    );
    let seq = fetch_on_loaded(&mut state, "a");
    state.apply(seq, Ok("list a"));
    assert!(!state.meta_settled(1, Err("late".to_owned())));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));

    // A cached request retires the attempt that waits for the meta.
    fetch_on_chain(&mut state, "b", 2);
    assert!(is_cached(&mut state, "a"));
    assert_eq!(state.waiting_on_meta(), None);
    assert!(!state.meta_settled(2, Err("cached".to_owned())));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
}

#[test]
fn a_meta_failure_replaces_the_list_a_refetch_still_shows() {
    let mut state: TierListState<&str> = TierListState::new();
    let seq = fetch_on_loaded(&mut state, "a");
    state.apply(seq, Ok("list a"));
    fetch_on_chain(&mut state, "b", 1);
    // A search edit would still draw "list a" now; the failure ends that.
    state.redraw();
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    assert!(state.meta_settled(1, Err("CDN down".to_owned())));
    assert_eq!(state.shown(), TierShown::Failed("CDN down"));
    state.redraw();
    assert_eq!(
        state.shown(),
        TierShown::Failed("CDN down"),
        "the error card is what every later paint draws"
    );
}

#[test]
fn a_failure_shows_the_failed_state_and_is_not_cached() {
    let mut state: TierListState<&str> = TierListState::new();
    let TierRequest::Fetch { seq } = state.request("a", false, MetaStart::Loaded) else {
        panic!("fetch");
    };
    assert!(state.apply(seq, Err("offline".to_owned())));
    assert_eq!(state.shown(), TierShown::Failed("offline"));
    let TierRequest::Fetch { seq } = state.request("a", false, MetaStart::Loaded) else {
        panic!("a failed key is not cached, the retry fetches");
    };
    assert_eq!(state.shown(), TierShown::Loading);
    assert!(state.apply(seq, Ok("list a")));
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
}

#[test]
fn a_fetch_start_paints_the_loading_card_once_and_a_redraw_shows_the_held_data() {
    let mut state: TierListState<&str> = TierListState::new();
    let TierRequest::Fetch { seq } = state.request("a", false, MetaStart::Loaded) else {
        panic!("fetch");
    };
    assert_eq!(state.shown(), TierShown::Loading);
    // First load: a search edit or a language switch finds no data yet.
    state.search_edited();
    assert_eq!(state.shown(), TierShown::Loading);
    state.redraw_after_language_switch();
    assert_eq!(state.shown(), TierShown::Loading);
    state.apply(seq, Ok("list a"));

    // Refetch of another selection: the card shows until the next redraw,
    // which draws the list of the previous selection.
    assert!(matches!(
        state.request("b", false, MetaStart::Loaded),
        TierRequest::Fetch { .. }
    ));
    assert_eq!(state.shown(), TierShown::Loading);
    state.search_edited();
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    let TierRequest::Fetch { seq } = state.request("b", true, MetaStart::Loaded) else {
        panic!("fetch");
    };
    assert_eq!(
        state.shown(),
        TierShown::Loading,
        "a new fetch paints the card again"
    );
    state.redraw_after_language_switch();
    assert_eq!(state.shown(), TierShown::Ready(&"list a"));
    state.apply(seq, Ok("list b"));
    assert_eq!(state.shown(), TierShown::Ready(&"list b"));
}

#[test]
fn a_retry_after_a_failure_has_no_data_to_redraw() {
    let mut state: TierListState<&str> = TierListState::new();
    let TierRequest::Fetch { seq } = state.request("a", false, MetaStart::Loaded) else {
        panic!("fetch");
    };
    state.apply(seq, Err("offline".to_owned()));
    state.redraw_after_language_switch();
    assert_eq!(state.shown(), TierShown::Failed("offline"));
    state.request("a", true, MetaStart::Loaded);
    state.search_edited();
    assert_eq!(
        state.shown(),
        TierShown::Loading,
        "the failure cleared the data, the retry only has the card"
    );
}

#[test]
fn a_search_edit_before_any_request_draws_the_loading_card_but_a_language_switch_nothing() {
    let mut state: TierListState<&str> = TierListState::new();
    state.redraw_after_language_switch();
    assert_eq!(state.shown(), TierShown::Idle);
    state.search_edited();
    assert_eq!(state.shown(), TierShown::Loading);
}

#[test]
fn a_new_key_collapses_the_list_and_a_search_edit_too() {
    let mut state: TierListState<&str> = TierListState::new();
    state.request("a", false, MetaStart::Loaded);
    state.toggle_expanded();
    assert!(state.expanded());
    state.request("a", false, MetaStart::Loaded);
    assert!(state.expanded(), "the same key keeps the expansion");
    state.collapse();
    assert!(!state.expanded());
    state.toggle_expanded();
    state.request("b", false, MetaStart::Loaded);
    assert!(!state.expanded(), "a new key resets it");
}

fn augment(id: i64, name: &str, tier: Option<&str>) -> AugmentEntry {
    AugmentEntry {
        id: Some(id),
        name: Some(name.to_owned()),
        tier: tier.map(str::to_owned),
        ..AugmentEntry::default()
    }
}

fn ahri() -> ChampSel {
    ChampSel {
        id: 103,
        name: "Ahri".to_owned(),
        slug: "Ahri".to_owned(),
    }
}

#[test]
fn the_pool_load_state_follows_the_answer() {
    let mut hub = MayhemHub::new();
    assert_eq!(hub.pool_load(), PoolLoad::Idle);
    let seq = hub.begin_pool();
    assert_eq!(hub.pool_load(), PoolLoad::Loading);
    let pools = |pool_error| MayhemPools {
        aram: vec![augment(1, "A", Some("S"))],
        arena: Vec::new(),
        pool_error,
    };
    assert!(hub.apply_pool(seq, Ok(pools(true))));
    assert_eq!(hub.pool_load(), PoolLoad::Partial);
    let seq = hub.begin_pool();
    hub.apply_pool(seq, Ok(pools(false)));
    assert_eq!(hub.pool_load(), PoolLoad::Ready);
    let seq = hub.begin_pool();
    hub.apply_pool(seq, Ok(MayhemPools::default()));
    assert_eq!(hub.pool_load(), PoolLoad::Empty);
    let seq = hub.begin_pool();
    hub.apply_pool(seq, Err("no pools".to_owned()));
    assert_eq!(hub.pool_load(), PoolLoad::Error);
}

#[test]
fn a_stale_pool_answer_is_dropped_whether_it_succeeds_or_fails() {
    let mut hub = MayhemHub::new();
    let old = hub.begin_pool();
    let new = hub.begin_pool();
    assert!(hub.apply_pool(
        new,
        Ok(MayhemPools {
            aram: vec![augment(2, "New", Some("S"))],
            ..MayhemPools::default()
        })
    ));
    assert!(!hub.apply_pool(old, Err("late".to_owned())));
    assert!(!hub.apply_pool(
        old,
        Ok(MayhemPools {
            aram: vec![augment(1, "Old", Some("A"))],
            ..MayhemPools::default()
        })
    ));
    let HubView::Cards { cards, .. } = hub.view("", "Augment") else {
        panic!("the newest answer stays on screen");
    };
    assert_eq!(cards[0].name, "New");
}

#[test]
fn clearing_the_champion_retires_the_answer_on_its_way() {
    let mut hub = MayhemHub::new();
    let seq = hub.select_champion(ahri());
    assert_eq!(hub.champ_load(), ChampLoad::Loading);
    hub.clear_champion();
    assert_eq!(hub.champ_load(), ChampLoad::Idle);
    assert!(hub.champion().is_none());
    assert!(!hub.apply_champion(seq, Ok(vec![augment(5, "Ghost", Some("S"))])));
    assert!(!hub.apply_champion(seq, Err("late".to_owned())));
    assert_eq!(
        hub.champ_load(),
        ChampLoad::Idle,
        "the cleared scope stays cleared"
    );
}

#[test]
fn a_champion_without_data_reads_as_unavailable() {
    let mut hub = MayhemHub::new();
    for error in [
        "blitz.gg: keine Mayhem-Daten für ahri (404)",
        "blitz.gg: keine Augment-Karten für ahri gefunden",
        "HTTP 404",
    ] {
        let seq = hub.select_champion(ahri());
        hub.apply_champion(seq, Err(error.to_owned()));
        assert_eq!(hub.champ_load(), ChampLoad::Unavailable, "{error}");
        assert_eq!(hub.view("", "Augment"), HubView::Unavailable);
    }
    let seq = hub.select_champion(ahri());
    hub.apply_champion(seq, Err("blitz.gg Mayhem: HTTP 500".to_owned()));
    assert_eq!(hub.champ_load(), ChampLoad::Error);
    assert_eq!(hub.view("", "Augment"), HubView::Error { champion: true });
}

#[test]
fn the_champion_scope_lists_its_own_augments_and_keeps_the_pool() {
    let mut hub = MayhemHub::new();
    let pool = hub.begin_pool();
    hub.apply_pool(
        pool,
        Ok(MayhemPools {
            aram: vec![augment(1, "Pool", Some("A"))],
            ..MayhemPools::default()
        }),
    );
    let seq = hub.select_champion(ahri());
    hub.apply_champion(seq, Ok(vec![augment(5, "Champ", Some("S"))]));
    let HubView::Cards { note, cards } = hub.view("", "Augment") else {
        panic!("cards");
    };
    assert_eq!(note, ScopeNote::Champion("Ahri".to_owned()));
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].key, "champ:5:S");
    hub.clear_champion();
    let HubView::Cards { note, cards } = hub.view("", "Augment") else {
        panic!("cards");
    };
    assert_eq!(note, ScopeNote::Mode);
    assert_eq!(
        cards[0].key, "mode:1:A",
        "the pool survived the champion scope"
    );
}

#[test]
fn the_hub_shows_ten_cards_before_it_scrolls() {
    assert_eq!(MAYHEM_VISIBLE_CARDS, 10);
    // The model and the stylesheet carry the same cap.
    let css = include_str!("../../../crates/companion-app/assets/style.css");
    assert!(
        css.contains("--aug-visible: 10;"),
        "the hub list cap in style.css is {MAYHEM_VISIBLE_CARDS} cards"
    );
}

#[test]
fn the_deep_dive_toggles_on_the_same_card_only() {
    assert_eq!(dive_toggle(false, None, "mode:1:S"), DiveToggle::Open);
    assert_eq!(
        dive_toggle(true, Some("mode:1:S"), "mode:1:S"),
        DiveToggle::Close
    );
    assert_eq!(
        dive_toggle(true, Some("mode:1:S"), "mode:2:A"),
        DiveToggle::Open
    );
    assert_eq!(
        dive_toggle(false, Some("mode:1:S"), "mode:1:S"),
        DiveToggle::Open,
        "a closed drawer opens whatever key it remembers"
    );
}

#[test]
fn the_deep_dive_never_invents_a_statistic() {
    let content = deep_dive_content(&augment(1, "", None), "Augment");
    assert_eq!(content.name, "Augment");
    assert_eq!(content.tier, "–");
    assert!(
        content.pick_rate.is_none(),
        "no pick rate means the no-statistics note"
    );
    let rated = AugmentEntry {
        pick_rate: Some(0.25),
        ..augment(2, "Rated", Some("B"))
    };
    assert_eq!(
        deep_dive_content(&rated, "Augment").pick_rate.as_deref(),
        Some("25.0%")
    );
}

#[test]
fn replace_tokens_fills_every_occurrence() {
    assert_eq!(
        replace_tokens("{a} and {a} with {b}", &[("a", "x"), ("b", "y")]),
        "x and x with y"
    );
    assert_eq!(replace_tokens("no tokens", &[("a", "x")]), "no tokens");
}

fn envelope(extra: Value) -> Value {
    let mut base = json!({
        "metadataSchema": 3, "source": "blitz.gg", "sourcePopulation": "champion-mode", "mode": "mayhem",
        "modeVariant": null, "sourceVariant": null, "championId": 103, "scope": "champion-base-only",
        "applicability": "base-only", "sourcePatch": "16.20", "sourceGeneratedAtUnixSeconds": 900,
        "retrievedAtUnixSeconds": 1000, "evaluatedAtUnixSeconds": 1000, "ttlSeconds": 3600,
        "sourceMaxAgeSeconds": 172800, "dataVersion": "api-fixture-16.20",
        "sourceUrl": "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=103",
        "status": "available", "scale": ["S", "A", "B", "C", "D"],
        "augments": [{ "id": 1038, "name": "From Beginning To End", "tier": "S" }],
    });
    for (key, value) in extra.as_object().into_iter().flatten() {
        base[key] = value.clone();
    }
    base
}

fn first_augment() -> Value {
    envelope(json!({}))["augments"][0].clone()
}

const BASE_URL: &str = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/";

/// Node case 1: champion-mode basis tiers bind unknown and named live
/// variants without inventing a source variant.
#[test]
fn champion_mode_basis_tiers_bind_unknown_and_named_live_variants() {
    for variant in [Value::Null, json!("bravery"), json!("custom")] {
        let context = json!({ "championId": 103, "mode": "MAYHEM", "modeVariant": variant, "queueId": 3270, "gamePatch": "16.20.1" });
        assert!(augment_source::source_matches(
            &envelope(json!({})),
            &context,
            1000.0
        ));
        assert_eq!(
            augment_source::tier_label(&first_augment(), &envelope(json!({})), &context, 1000.0),
            "S"
        );
    }
}

/// Node case 2: wrong champion, missing population, patch mismatch and
/// fabricated source variants are rejected.
#[test]
fn source_binding_rejects_wrong_champion_population_patch_and_fabricated_variants() {
    let context = json!({ "championId": 103, "mode": "mayhem", "gamePatch": "16.20.1" });
    for override_ in [
        json!({ "championId": 222 }),
        json!({ "sourcePopulation": null }),
        json!({ "sourcePatch": "16.19" }),
        json!({ "sourcePatch": null }),
        json!({ "sourceVariant": "standard" }),
        json!({ "modeVariant": "standard" }),
        json!({ "metadataSchema": 2 }),
        json!({ "source": "op.gg" }),
        json!({ "mode": "arena" }),
    ] {
        assert!(
            !augment_source::source_matches(&envelope(override_.clone()), &context, 1000.0),
            "{override_}"
        );
    }
}

/// Node case 3: the source URL binds the exact mode, population and query.
#[test]
fn source_urls_bind_the_exact_mode_population_and_champion_query() {
    let context = json!({ "championId": 103, "mode": "mayhem", "gamePatch": "16.20.1" });
    for suffix in [
        "arena_champion?champion_id=103",
        "aram_mayhem_augments",
        "aram_mayhem_champion?champion_id=222",
        "aram_mayhem_champion?champion_id=103&extra=1",
    ] {
        let source_url = format!("{BASE_URL}{suffix}");
        assert!(
            !augment_source::source_matches(
                &envelope(json!({ "sourceUrl": source_url })),
                &context,
                1000.0
            ),
            "{suffix}"
        );
    }
}

/// Node case 4: freshness uses provider generation and retrieval rather than
/// a renewed evaluation clock.
#[test]
fn source_freshness_uses_generation_and_retrieval_not_a_renewed_evaluation() {
    let context = json!({ "championId": 103, "mode": "mayhem" });
    for (override_, now) in [
        (json!({ "sourceGeneratedAtUnixSeconds": 1001 }), 1000.0),
        (json!({ "retrievedAtUnixSeconds": 1001 }), 1000.0),
        (
            json!({ "sourceGeneratedAtUnixSeconds": 0, "sourceMaxAgeSeconds": 100 }),
            1000.0,
        ),
        (json!({ "evaluatedAtUnixSeconds": 4700 }), 4700.0),
        (json!({ "ttlSeconds": 3601 }), 1000.0),
        (json!({ "sourceMaxAgeSeconds": 172801 }), 1000.0),
    ] {
        assert!(
            !augment_source::source_matches(&envelope(override_.clone()), &context, now),
            "{override_}"
        );
    }
}

/// Node case 5: a pick rate and a numeric tier id never replace missing
/// provenance, freshness, population or patch.
#[test]
fn pick_rate_and_tier_id_never_replace_missing_provenance() {
    let context = json!({ "championId": 103, "mode": "mayhem", "gamePatch": "16.20.1" });
    let extras = json!({ "tierId": 1, "pickRate": 0.09594457988939763 });
    assert!(augment_source::source_matches(
        &envelope(extras.clone()),
        &context,
        1000.0
    ));
    for override_ in [
        json!({ "sourcePopulation": null }),
        json!({ "sourcePatch": "16.19" }),
        json!({ "sourcePatch": null }),
        json!({ "championId": 222 }),
        json!({ "metadataSchema": 2 }),
        json!({ "source": "op.gg" }),
        json!({ "status": "stale" }),
        json!({ "ttlSeconds": 0 }),
        json!({ "sourceGeneratedAtUnixSeconds": 1001 }),
        json!({ "dataVersion": "" }),
        json!({ "sourceUrl": null }),
    ] {
        let mut merged = extras.clone();
        for (key, value) in override_.as_object().unwrap() {
            merged[key] = value.clone();
        }
        assert!(
            !augment_source::source_matches(&envelope(merged), &context, 1000.0),
            "{override_}"
        );
    }
    assert!(!augment_source::source_matches(
        &envelope(extras.clone()),
        &context,
        1000.0 + 3601.0
    ));
    // A tier id is never derived from the tier letter and never replaces a
    // missing label.
    let entry = first_augment();
    assert_eq!(
        augment_source::tier_label(&entry, &envelope(extras.clone()), &context, 1000.0),
        "S"
    );
    assert!(entry.get("tierId").is_none());
    for bad in [
        json!({ "id": 1038, "tier": null, "tierId": 1 }),
        json!({ "id": 1038, "tierId": 2, "pickRate": 0.5 }),
        json!({ "id": 1038, "tier": "S+", "tierId": 1 }),
    ] {
        assert_eq!(
            augment_source::tier_label(&bad, &envelope(extras.clone()), &context, 1000.0),
            "–",
            "{bad}"
        );
    }
    let without_population =
        envelope(json!({ "tierId": 1, "pickRate": 0.1, "sourcePopulation": null }));
    assert_eq!(
        augment_source::tier_label(&entry, &without_population, &context, 1000.0),
        "–"
    );
}

/// Node case 6: the mode fallback is explicitly mode scope and unknown or
/// missing tiers stay unrated.
#[test]
fn the_mode_fallback_is_mode_scope_and_unknown_tiers_stay_unrated() {
    let context =
        json!({ "championId": 103, "mode": "arena", "queueId": 1740, "modeVariant": null });
    let data = envelope(json!({
        "mode": "arena", "sourcePopulation": "mode", "scope": "mode", "championId": null,
        "sourceUrl": format!("{BASE_URL}arena_augments"),
    }));
    assert!(augment_source::source_matches(&data, &context, 1000.0));
    let mut champion_url = data.clone();
    champion_url["sourceUrl"] = envelope(json!({}))["sourceUrl"].clone();
    assert!(!augment_source::source_matches(
        &champion_url,
        &context,
        1000.0
    ));
    assert_eq!(
        augment_source::tier_label(&json!({ "id": 48, "tier": "A" }), &data, &context, 1000.0),
        "A"
    );
    for tier in [
        Value::Null,
        json!(6),
        json!("none"),
        json!("E"),
        json!("S+"),
    ] {
        assert_eq!(
            augment_source::tier_label(&json!({ "id": 48, "tier": tier }), &data, &context, 1000.0),
            "–"
        );
    }
    assert_eq!(
        augment_source::tier_label(
            &json!({ "tier": "S", "name": "Unjoined" }),
            &data,
            &context,
            1000.0
        ),
        "–"
    );
}
