//! The current champion selection and its persisted forms: `currentChamp`
//! (the pick the overlays and the banner read), `lastChamp_v1` (the restore
//! on start) and `favChamps_v1` (the quick-pick stars). The selection rules
//! port `selectChampion` and the `getLastChamp`/`getFavChamps` helpers of
//! ui/main.js; the persisted JSON stays byte-equal to what the old UI writes
//! (`JSON.stringify({ id, name })`, a plain number array).

use companion_core::prefs::keys as PrefKeys;
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::data::{JsonRead, Peek, StoreAccess};
use crate::state::AppState;

/// The champion the user picked: the `{ id, name }` pair both stored keys
/// carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChampionPick {
    pub id: i64,
    pub name: String,
}

impl ChampionPick {
    /// The stored form: id first, then name, like the JS object literal.
    fn to_json(&self) -> Value {
        json!({ "id": self.id, "name": self.name })
    }
}

/// The two switches of `selectChampion(id, name, { persist })` that touch the
/// storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectOptions {
    /// `persist = false` is the start restore (`lastChamp_v1` is already set).
    pub persist: bool,
    /// An active match context owns `currentChamp` (`if (!activeMatchContext)`),
    /// so a selection made meanwhile must not overwrite it.
    pub match_active: bool,
}

impl Default for SelectOptions {
    fn default() -> Self {
        Self {
            persist: true,
            match_active: false,
        }
    }
}

/// JS `Number(value)` for the id-like values the stored keys carry, kept to
/// what an id can be: a finite, integral, nonzero number. Everything the JS
/// code filters as falsy (`0`, `""`, `NaN`, `null`) and everything that is no
/// id at all reads as `None`.
fn id_of(value: &Value) -> Option<i64> {
    let number = match value {
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => text.trim().parse::<f64>().ok()?,
        Value::Bool(true) => 1.0,
        _ => return None,
    };
    (number.is_finite() && number.fract() == 0.0 && number != 0.0).then_some(number as i64)
}

/// `selectChampion`'s storage side: `currentChamp` unless a match is active,
/// then `lastChamp_v1` when `persist` is set — in this order. Returns the new
/// selection for the reactive state.
pub fn select_champion(
    store: &mut StoreAccess<'_>,
    id: i64,
    name: &str,
    options: SelectOptions,
) -> ChampionPick {
    let pick = ChampionPick {
        id,
        name: name.to_owned(),
    };
    if !options.match_active {
        store.write_json(PrefKeys::CURRENT_CHAMP, &pick.to_json());
    }
    if options.persist {
        store.write_json(PrefKeys::LAST_CHAMP_V1, &pick.to_json());
    }
    pick
}

fn pick_of(value: &Value) -> Option<ChampionPick> {
    let object = value.as_object()?;
    Some(ChampionPick {
        id: id_of(object.get("id")?)?,
        name: object
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    })
}

/// `getLastChamp`.
pub fn last_champ(store: &mut impl JsonRead) -> Option<ChampionPick> {
    pick_of(&store.read_json(PrefKeys::LAST_CHAMP_V1)?)
}

/// `LolData.getCurrentChamp`.
pub fn current_champ(store: &mut impl JsonRead) -> Option<ChampionPick> {
    pick_of(&store.read_json(PrefKeys::CURRENT_CHAMP)?)
}

/// The champion the start restores: `getLastChamp() || getCurrentChamp()`
/// (the latter covers users with only a champ-select pick so far).
pub fn restore_pick(store: &mut impl JsonRead) -> Option<ChampionPick> {
    last_champ(store).or_else(|| current_champ(store))
}

/// `getFavChamps`: `a.map(Number).filter(Boolean)` over a stored array, the
/// empty list for anything else.
pub fn fav_champs(store: &mut impl JsonRead) -> Vec<i64> {
    match store.read_json(PrefKeys::FAV_CHAMPS_V1) {
        Some(Value::Array(entries)) => entries.iter().filter_map(id_of).collect(),
        _ => Vec::new(),
    }
}

/// `toggleFavChamp`: removes the first occurrence or appends.
pub fn toggle_fav_champ(store: &mut StoreAccess<'_>, id: i64) {
    let mut favs = fav_champs(store);
    match favs.iter().position(|fav| *fav == id) {
        Some(index) => {
            favs.remove(index);
        }
        None => favs.push(id),
    }
    store.write_json(PrefKeys::FAV_CHAMPS_V1, &json!(favs));
}

/// The reactive selection: one signal the tab surfaces read, driven through
/// the app state's storage.
#[derive(Clone, Copy)]
pub struct ChampionSelection {
    pub current: Signal<Option<ChampionPick>>,
    /// Counts the selections, and whether the last one was a pick (which
    /// shows the build view) rather than the start restore. Every selection
    /// loads the champion page, also one of the champion already shown.
    pub picks: Signal<(u64, bool)>,
    /// A champion another tab hands to the builds tab (`uiScope`), like the
    /// champion page's "Save as build" does.
    pub scope_request: Signal<Option<ChampionPick>>,
    /// The pick the topbar names (`bannerChamp`): the last selection or
    /// champ select pick.
    pub banner: Signal<Option<ChampionPick>>,
    /// The running champ select (`activeMatchContext` of a draft): `None`
    /// without one, `Some(None)` before the own pick.
    pub match_context: Signal<Option<Option<i64>>>,
    /// The champion name of the last draft snapshot with a team list.
    pub draft_name: Signal<Option<String>>,
    /// The newest `champ-select` sequence number seen (`draftSeq`) and the
    /// inputs of the last handled pick (`draftAnalysisKey`).
    draft: Signal<(Option<f64>, Option<String>)>,
}

impl ChampionSelection {
    pub fn new() -> Self {
        Self {
            current: Signal::new(None),
            picks: Signal::new((0, false)),
            scope_request: Signal::new(None),
            banner: Signal::new(None),
            match_context: Signal::new(None),
            draft_name: Signal::new(None),
            draft: Signal::new((None, None)),
        }
    }

    fn count_pick(&self, show_build: bool) {
        let mut picks = self.picks;
        let next = picks.peek().0 + 1;
        picks.set((next, show_build));
    }

    /// `selectChampion`: persists through the store and publishes the pick.
    /// The topbar names it (`updateBanner`); a running champ select keeps
    /// `currentChamp`.
    pub fn select(&self, state: &AppState, id: i64, name: &str, options: SelectOptions) {
        self.pick(state, id, name, options, true);
    }

    /// `selectChampion` for a caller that sets the view itself (a deep link
    /// opens the trends view): the page keeps the view it has.
    pub fn select_keeping_view(&self, state: &AppState, id: i64, name: &str) {
        self.pick(state, id, name, SelectOptions::default(), false);
    }

    fn pick(
        &self,
        state: &AppState,
        id: i64,
        name: &str,
        options: SelectOptions,
        show_build: bool,
    ) {
        let options = SelectOptions {
            match_active: options.match_active || self.match_context.peek().is_some(),
            ..options
        };
        let pick = state.with_store(|store| select_champion(store, id, name, options));
        let mut banner = self.banner;
        banner.set(Some(pick.clone()));
        let mut current = self.current;
        current.set(Some(pick));
        self.count_pick(show_build);
    }

    /// The part of the `champ-select` listener the topbar and the champion
    /// page read: the sequence guard, the end of a champ select, the match
    /// context and, on a new own pick, the banner pick, `currentChamp` and the
    /// switch to the live tab. The board itself is the live tab's.
    pub fn champ_select(&self, state: &AppState, payload: &Value) {
        let mut draft = self.draft;
        if let Some(seq) = payload
            .get("seq")
            .and_then(Value::as_f64)
            .filter(|seq| seq.is_finite())
        {
            if draft.peek().0.is_some_and(|last| seq <= last) {
                return;
            }
            draft.write().0 = Some(seq);
        }
        let ended = payload.get("active") == Some(&Value::Bool(false));
        let champion = payload
            .get("championId")
            .and_then(Value::as_f64)
            .filter(|id| *id != 0.0 && id.fract() == 0.0)
            .map(|id| id as i64);
        let mut context = self.match_context;
        context.set(if ended { None } else { Some(champion) });
        let has_team = payload.get("myTeam").is_some_and(Value::is_array);
        let mut draft_name = self.draft_name;
        draft_name.set(
            (!ended && has_team)
                .then(|| {
                    payload
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .flatten(),
        );
        let ids = |key: &str| -> String {
            payload
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|entry| {
                    entry
                        .get("championId")
                        .map(Value::to_string)
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let key = if ended {
            "ended".to_owned()
        } else {
            let text = |key: &str| {
                payload
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            let positions = payload
                .get("enemyPositions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|entry| {
                    format!(
                        "{}:{}",
                        entry
                            .get("championId")
                            .map(Value::to_string)
                            .unwrap_or_default(),
                        entry
                            .get("position")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            [
                champion.unwrap_or(0).to_string(),
                text("position"),
                text("mode"),
                ids("allies"),
                ids("enemies"),
                positions,
            ]
            .join("|")
        };
        if draft.peek().1.as_deref() == Some(key.as_str()) {
            return;
        }
        draft.write().1 = Some(key);
        let Some(id) = champion else {
            return;
        };
        let name = payload
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let pick = ChampionPick { id, name };
        state.with_store(|store| store.write_json(PrefKeys::CURRENT_CHAMP, &pick.to_json()));
        let mut banner = self.banner;
        banner.set(Some(pick));
        state.switch_tab(companion_core::shell::TabId::Live);
    }

    /// A gameflow phase outside the champ select and the game ends the match
    /// context.
    pub fn gameflow(&self, phase: &str) {
        if !matches!(
            phase,
            "ChampSelect" | "GameStart" | "InProgress" | "Reconnect"
        ) {
            let mut context = self.match_context;
            if context.peek().is_some() {
                context.set(None);
            }
        }
    }

    /// The start restore: reads `lastChamp_v1`/`currentChamp` from the
    /// freshly loaded snapshot and selects without persisting `lastChamp_v1`.
    pub fn restore(&self, state: &AppState) {
        let options = SelectOptions {
            persist: false,
            ..SelectOptions::default()
        };
        let pick = state.with_store(|store| {
            restore_pick(store).map(|pick| select_champion(store, pick.id, &pick.name, options))
        });
        if let Some(pick) = pick {
            let mut banner = self.banner;
            banner.set(Some(pick.clone()));
            let mut current = self.current;
            current.set(Some(pick));
            self.count_pick(false);
        }
    }
}

/// The quick-pick favorites as reactive state: reads the store signal, so a
/// toggle or a foreign `favChamps_v1` change re-renders every reader.
pub fn favorites(state: &AppState) -> Vec<i64> {
    let prefs = state.prefs();
    let prefs = prefs.read();
    fav_champs(&mut Peek(&prefs))
}

/// `toggleFavChamp` through the app state's storage.
pub fn toggle_favorite(state: &AppState, id: i64) {
    state.with_store(|store| toggle_fav_champ(store, id));
}

impl Default for ChampionSelection {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::prefs::{PrefStore, WriteCommand};

    fn store_with(entries: &[(&str, &str)]) -> PrefStore {
        PrefStore::with_snapshot("main", entries.iter().map(|(key, value)| (*key, *value)))
    }

    fn sets(access: StoreAccess<'_>) -> Vec<(String, String)> {
        access
            .into_mutations()
            .into_iter()
            .map(|mutation| match mutation.write {
                WriteCommand::Set { key, value } => (key, value),
                WriteCommand::Remove { key } => (key, "<removed>".to_owned()),
            })
            .collect()
    }

    #[test]
    fn select_writes_current_and_last_champ_in_the_js_shape() {
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        let pick = select_champion(
            &mut access,
            131,
            "Diana",
            SelectOptions {
                persist: true,
                match_active: false,
            },
        );
        assert_eq!(
            pick,
            ChampionPick {
                id: 131,
                name: "Diana".to_owned()
            }
        );
        // currentChamp first (setCurrentChamp), lastChamp_v1 second
        // (saveLastChamp); both are JSON.stringify({ id, name }).
        assert_eq!(
            sets(access),
            [
                (
                    "currentChamp".to_owned(),
                    r#"{"id":131,"name":"Diana"}"#.to_owned()
                ),
                (
                    "lastChamp_v1".to_owned(),
                    r#"{"id":131,"name":"Diana"}"#.to_owned()
                ),
            ]
        );
    }

    #[test]
    fn restore_selection_does_not_persist_the_last_champ() {
        // `persist: false` is the boot restore: lastChamp_v1 is already set.
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        select_champion(
            &mut access,
            222,
            "Jinx",
            SelectOptions {
                persist: false,
                match_active: false,
            },
        );
        assert_eq!(
            sets(access),
            [(
                "currentChamp".to_owned(),
                r#"{"id":222,"name":"Jinx"}"#.to_owned()
            )]
        );
    }

    #[test]
    fn an_active_match_keeps_the_current_champ() {
        // `if (!activeMatchContext) LolData.setCurrentChamp(...)`: while a
        // match runs, the selection must not overwrite the match's champion.
        let mut store = store_with(&[("currentChamp", r#"{"id":1,"name":"Annie"}"#)]);
        let mut access = StoreAccess::new(&mut store);
        let pick = select_champion(
            &mut access,
            131,
            "Diana",
            SelectOptions {
                persist: true,
                match_active: true,
            },
        );
        assert_eq!(pick.id, 131, "the selection itself still moves");
        assert_eq!(
            sets(access),
            [(
                "lastChamp_v1".to_owned(),
                r#"{"id":131,"name":"Diana"}"#.to_owned()
            )]
        );
        assert_eq!(
            store.get("currentChamp"),
            Some(r#"{"id":1,"name":"Annie"}"#)
        );
    }

    #[test]
    fn names_with_quotes_and_unicode_serialize_like_json_stringify() {
        let mut store = store_with(&[]);
        let mut access = StoreAccess::new(&mut store);
        select_champion(
            &mut access,
            876,
            "Lill\"ia\\ \u{e9}",
            SelectOptions {
                persist: true,
                match_active: false,
            },
        );
        assert_eq!(
            sets(access)[1].1,
            "{\"id\":876,\"name\":\"Lill\\\"ia\\\\ \u{e9}\"}"
        );
    }

    #[test]
    fn last_champ_reads_like_get_last_champ() {
        let read = |raw: &str| {
            let mut store = store_with(&[("lastChamp_v1", raw)]);
            last_champ(&mut StoreAccess::new(&mut store))
        };
        let diana = Some(ChampionPick {
            id: 131,
            name: "Diana".to_owned(),
        });
        assert_eq!(read(r#"{"id":131,"name":"Diana"}"#), diana);
        // `Number(c.id)`: a string id converts.
        assert_eq!(read(r#"{"id":"131","name":"Diana"}"#), diana);
        // `c && c.id`: a missing, zero or empty id is no pick.
        assert_eq!(read(r#"{"name":"Diana"}"#), None);
        assert_eq!(read(r#"{"id":0,"name":"Diana"}"#), None);
        assert_eq!(read(r#"{"id":"","name":"Diana"}"#), None);
        assert_eq!(read("null"), None);
        assert_eq!(read("[131]"), None);
        assert_eq!(read("{broken"), None);
        // Without the key there is no pick either.
        let mut store = store_with(&[]);
        assert_eq!(last_champ(&mut StoreAccess::new(&mut store)), None);
    }

    #[test]
    fn restore_prefers_the_last_champ_over_the_current_one() {
        // `getLastChamp() || LolData.getCurrentChamp()` of the boot restore.
        let mut store = store_with(&[
            ("lastChamp_v1", r#"{"id":131,"name":"Diana"}"#),
            ("currentChamp", r#"{"id":1,"name":"Annie"}"#),
        ]);
        assert_eq!(
            restore_pick(&mut StoreAccess::new(&mut store)).map(|pick| pick.id),
            Some(131)
        );
        let mut store = store_with(&[("currentChamp", r#"{"id":1,"name":"Annie"}"#)]);
        assert_eq!(
            restore_pick(&mut StoreAccess::new(&mut store)).map(|pick| pick.id),
            Some(1),
            "currentChamp covers users without a lastChamp"
        );
        let mut store = store_with(&[]);
        assert_eq!(restore_pick(&mut StoreAccess::new(&mut store)), None);
    }

    #[test]
    fn favorites_read_numbers_and_drop_falsy_entries() {
        let read = |raw: &str| {
            let mut store = store_with(&[("favChamps_v1", raw)]);
            fav_champs(&mut StoreAccess::new(&mut store))
        };
        assert_eq!(read("[131,222]"), [131, 222]);
        // `a.map(Number).filter(Boolean)`: strings convert, zero and
        // garbage drop.
        assert_eq!(read(r#"[131,"222",0,"x",null]"#), [131, 222]);
        // Not an array: the empty list.
        assert_eq!(read(r#"{"a":1}"#), Vec::<i64>::new());
        let mut store = store_with(&[]);
        assert_eq!(
            fav_champs(&mut StoreAccess::new(&mut store)),
            Vec::<i64>::new()
        );
    }

    #[test]
    fn toggling_a_favorite_appends_then_removes() {
        let mut store = store_with(&[("favChamps_v1", "[131]")]);
        let mut access = StoreAccess::new(&mut store);
        toggle_fav_champ(&mut access, 222);
        toggle_fav_champ(&mut access, 131);
        let writes = sets(access);
        assert_eq!(
            writes,
            [
                ("favChamps_v1".to_owned(), "[131,222]".to_owned()),
                ("favChamps_v1".to_owned(), "[222]".to_owned()),
            ]
        );
        assert_eq!(store.get("favChamps_v1"), Some("[222]"));
    }
}
