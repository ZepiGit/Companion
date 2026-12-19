use companion_core::live_board::mayhem::{OfferKey, OfferSlot, OfferState, OfferView};

fn offer_of(offer_id: &str, offer_revision: u64, id: Option<i64>, visible: bool) -> OfferView {
    let key = OfferKey {
        match_session: "m".into(),
        offer_id: offer_id.into(),
    };
    let slot = |slot: u8, id: Option<i64>| OfferSlot {
        slot,
        id,
        name: format!("a{slot}"),
        tier: Some("A"),
        mode_tier: None,
        scope: None,
        pick_rate: None,
        identity_confidence: Some(1.0),
        identified: true,
        details: Default::default(),
    };
    OfferView {
        key,
        offer_revision,
        visible,
        enhanced: false,
        slots: [slot(0, id), slot(1, Some(2)), slot(2, Some(3))],
    }
}

fn offer(offer_revision: u64, id: Option<i64>, visible: bool) -> OfferView {
    offer_of("o", offer_revision, id, visible)
}

#[test]
fn offer_state_marks_only_the_current_revision_and_replaces_one_pick() {
    let current = offer(1, Some(1), true);
    let mut state = OfferState::default();
    state.sync_offer(&current, 0.0);
    let mut marks = Vec::new();
    assert!(state.mark_pick(&current.view_copy(), &mut marks, 0, 1));
    assert!(!state.mark_pick(&current.view_copy(), &mut marks, 0, 0));
    assert_eq!(marks[0].id, 1);
    let rerolled = offer(2, Some(9), true);
    state.sync_offer(&rerolled, 1.0);
    assert!(!state.mark_pick(&rerolled.view_copy(), &mut marks, 0, 1));
    assert!(state.mark_pick(&rerolled.view_copy(), &mut marks, 0, 2));
    assert_eq!(marks[0].id, 9);
}

#[test]
fn a_mark_on_a_held_offer_succeeds_but_an_older_revision_is_rejected() {
    let visible = offer(1, Some(1), true);
    let hidden = offer(1, Some(1), false);
    let mut state = OfferState::default();
    state.sync_offer(&visible, 0.0);
    let mut marks = Vec::new();
    state.sync_offer(&hidden, 250.0);
    assert!(state.mark_pick(&hidden.view_copy(), &mut marks, 0, 1));
    assert!(!state.mark_pick(&hidden.view_copy(), &mut marks, 1, 0));
    state.sync_offer(&offer_of("another", 1, Some(1), true), 500.0);
    assert!(!state.mark_pick(&hidden.view_copy(), &mut marks, 1, 1));
    assert_eq!(marks[0].id, 1);
}

#[test]
fn spotlight_epoch_changes_once_for_an_offer_and_expires() {
    let mut state = OfferState::default();
    let visible = offer(1, Some(1), true);
    state.sync_offer(&visible, 0.0);
    assert_eq!(state.epoch(), 1);
    state.sync_offer(&visible, 1.0);
    assert_eq!(state.epoch(), 1);
    let hidden = offer(1, Some(1), false);
    state.sync_offer(&hidden, 2.0);
    assert!(state.release_at_ms.is_some());
    state.sync_offer(&hidden, 700.0);
    assert!(state.release_at_ms.is_none());
}

#[test]
fn a_different_offer_re_arms_the_spotlight_exactly_once() {
    let mut state = OfferState::default();
    state.sync_offer(&offer(1, Some(1), true), 0.0);
    assert_eq!(state.epoch(), 1);
    let reroll = offer(2, Some(9), true);
    state.sync_offer(&reroll, 250.0);
    state.sync_offer(&reroll, 500.0);
    assert_eq!(state.epoch(), 2, "a reroll re-arms once");
    let next = offer_of("o2", 1, Some(7), true);
    state.sync_offer(&next, 750.0);
    state.sync_offer(&next, 1000.0);
    assert_eq!(state.epoch(), 3, "a new offer id re-arms once");
}

trait OfferViewExt {
    fn view_copy(&self) -> companion_core::live_board::MayhemView;
}
impl OfferViewExt for OfferView {
    fn view_copy(&self) -> companion_core::live_board::MayhemView {
        companion_core::live_board::MayhemView {
            offer: Some(self.clone()),
            ..Default::default()
        }
    }
}

mod slot_advice {
    use std::collections::BTreeMap;

    use companion_core::draft_board::{BannerEnv, DraftSession, Env as DraftEnv};
    use companion_core::i18n::{self, Lang};
    use companion_core::items::{Item, ItemDb};
    use companion_core::live_board::{live_event, AdviceLine, Env, LiveBoard};
    use companion_core::prefs::{keys, PrefStore};
    use companion_core::shell::Mode;
    use serde_json::{json, Value};

    fn db() -> ItemDb {
        let rows: BTreeMap<i64, Item> =
            serde_json::from_str(include_str!("fixtures/item-db-preview-16.18.1.json")).unwrap();
        ItemDb::from_parts(rows, BTreeMap::new())
            .with_versions(Some("16.18.1".to_owned()), Some("16.18.1".to_owned()))
    }

    fn scenario(event: &str) -> Value {
        let all: Value =
            serde_json::from_str(include_str!("fixtures/scenarios/ingame-aram-mayhem.json"))
                .unwrap();
        all.as_array()
            .unwrap()
            .iter()
            .find(|row| row[0] == event)
            .unwrap()[1]
            .clone()
    }

    /// The Mayhem lines of slot 0 after the live tick and the snapshot whose
    /// first card carries `effect` under the catalog id `key`.
    fn lines(key: &str, effect: Value, items: &[i64]) -> Vec<AdviceLine> {
        let assets = companion_core::draft_board::script::oracle_assets();
        let draft = DraftEnv {
            assets: &assets,
            lang: Lang::En,
            region: "GLOBAL",
            tier: "emerald",
            now_ms: 1_700_000_000_000.0,
            live_tab_visible: true,
            banner: BannerEnv::default(),
        };
        let db = db();
        let env = Env {
            assets: &assets,
            db: Some(&db),
            lang: Lang::En,
            mode: Mode::Mayhem,
            rec_pos: "AUTO",
            region: "GLOBAL",
            tier: "emerald",
            live_tab_visible: true,
            live_tab_active: true,
            browse_rec: None,
            browse_champion: None,
            browse_syn: None,
            builds_champion: None,
            perf_ms: 0.0,
            wall_s: 1_700_000_000.0,
        };
        let mut session = DraftSession::new();
        let mut board = LiveBoard::new();
        let mut store = PrefStore::with_snapshot("main", [(keys::MAYHEM_TIER_V1, "1")]);
        let mut live = scenario("live");
        live["items"] = json!(items);
        for player in live["players"].as_array_mut().unwrap() {
            if player["isMe"] == true {
                player["items"] = json!(items
                    .iter()
                    .enumerate()
                    .map(|(slot, id)| json!({"id": id, "count": 1, "slot": slot}))
                    .collect::<Vec<_>>());
            }
        }
        live_event(&mut session, &mut board, &mut store, &live, &draft, &env);
        let mut snapshot = scenario("augment-selection");
        snapshot["choices"][0]["key"] = json!(key);
        snapshot["choices"][0]["effect"] = effect;
        board.selection_snapshot(&mut store, &session, &env, &snapshot, 0.0);
        board.mayhem.offer.expect("the offer renders").slots[0]
            .details
            .lines
            .clone()
    }

    fn effect(stats: &[&str], ability_refs: &[&str]) -> Value {
        json!({"text": "Checked effect text.", "stats": stats, "abilityRefs": ability_refs, "danger": []})
    }

    #[test]
    fn a_stat_is_a_synergy_only_with_an_owned_item_that_carries_it() {
        let with_item = lines("1999", effect(&["SpellDamage"], &[]), &[1026]);
        assert_eq!(
            with_item,
            [AdviceLine::Relation(
                i18n::t("live.augments.statOwned", Lang::En).replace(
                    "{stat}",
                    &i18n::t("live.augments.stat.SpellDamage", Lang::En)
                )
            )]
        );
        let without = lines("1999", effect(&["SpellDamage"], &[]), &[]);
        assert!(
            without.is_empty(),
            "no owned item, no synergy line: {without:?}"
        );
        let rendered = format!("{with_item:?}");
        assert!(
            !rendered.contains("SpellDamage"),
            "no raw tag reaches the view"
        );
    }

    #[test]
    fn an_ability_reference_on_a_penalty_is_neutral_never_a_reason() {
        // 1004 Back To Basics: "cannot use your Ultimate". The catalog marks R.
        let lines = lines("1004", effect(&[], &["R"]), &[]);
        assert!(
            lines.iter().all(|line| !matches!(line, AdviceLine::Why(_))),
            "an ability reference is no reason to pick: {lines:?}"
        );
        assert!(lines.contains(&AdviceLine::Ability(
            i18n::t("live.augments.affects", Lang::En).replace("{k}", "R")
        )));
    }
}
