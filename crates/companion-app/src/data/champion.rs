//! The current champion selection and its persisted forms: `currentChamp`
//! (the pick the overlays and the banner read), `lastChamp_v1` (the restore
//! on start) and `favChamps_v1` (the quick-pick stars). The selection rules
//! port `selectChampion` and the `getLastChamp`/`getFavChamps` helpers of
//! ui/main.js; the persisted JSON stays byte-equal to what the old UI writes
//! (`JSON.stringify({ id, name })`, a plain number array).

use companion_core::champs_model::ChampRef;
use companion_core::prefs::keys as PrefKeys;
use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::data::{JsonRead, StoreAccess};
use crate::state::AppState;

/// The stored form of a pick: id first, then name, like the JS object
/// literal. The pick itself is core's [`ChampRef`]; only its persisted
/// shape lives here.
fn pick_json(pick: &ChampRef) -> Value {
    json!({ "id": pick.id, "name": pick.name })
}

/// The `currentChamp` record of a draft pick: the id always, the name only
/// when the session produced one. One builder for the stored key.
pub(crate) fn current_champ_json(id: &Value, name: Option<&Value>) -> Value {
    let mut stored = serde_json::Map::new();
    stored.insert("id".to_owned(), id.clone());
    if let Some(name) = name {
        stored.insert("name".to_owned(), name.clone());
    }
    Value::Object(stored)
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
pub(crate) fn select_champion(
    store: &mut StoreAccess<'_>,
    id: i64,
    name: &str,
    options: SelectOptions,
) -> ChampRef {
    let pick = ChampRef {
        id,
        name: name.to_owned(),
    };
    if !options.match_active {
        store.write_json(PrefKeys::CURRENT_CHAMP, &pick_json(&pick));
    }
    if options.persist {
        store.write_json(PrefKeys::LAST_CHAMP_V1, &pick_json(&pick));
    }
    pick
}

fn pick_of(value: &Value) -> Option<ChampRef> {
    let object = value.as_object()?;
    Some(ChampRef {
        id: id_of(object.get("id")?)?,
        name: object
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    })
}

/// `getLastChamp`.
pub(crate) fn last_champ(store: &mut impl JsonRead) -> Option<ChampRef> {
    pick_of(&store.read_json(PrefKeys::LAST_CHAMP_V1)?)
}

/// `LolData.getCurrentChamp`.
pub(crate) fn current_champ(store: &mut impl JsonRead) -> Option<ChampRef> {
    pick_of(&store.read_json(PrefKeys::CURRENT_CHAMP)?)
}

/// The champion the start restores: `getLastChamp() || getCurrentChamp()`
/// (the latter covers users with only a champ-select pick so far).
pub(crate) fn restore_pick(store: &mut impl JsonRead) -> Option<ChampRef> {
    last_champ(store).or_else(|| current_champ(store))
}

/// `getFavChamps`: `a.map(Number).filter(Boolean)` over a stored array, the
/// empty list for anything else.
pub(crate) fn fav_champs(store: &mut impl JsonRead) -> Vec<i64> {
    match store.read_json(PrefKeys::FAV_CHAMPS_V1) {
        Some(Value::Array(entries)) => entries.iter().filter_map(id_of).collect(),
        _ => Vec::new(),
    }
}

/// `toggleFavChamp`: removes the first occurrence or appends.
pub(crate) fn toggle_fav_champ(store: &mut StoreAccess<'_>, id: i64) {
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
    pub current: Signal<Option<ChampRef>>,
    /// Counts the selections, and whether the last one was a pick (which
    /// shows the build view) rather than the start restore. Every selection
    /// loads the champion page, also one of the champion already shown.
    pub picks: Signal<(u64, bool)>,
    /// A champion another tab hands to the builds tab (`uiScope`), like the
    /// champion page's "Save as build" does.
    pub scope_request: Signal<Option<ChampRef>>,
    /// The running match (`activeMatchContext`, written by the live tab's
    /// session): `None` without one, `Some(None)` before the own pick.
    pub match_context: Signal<Option<Option<i64>>>,
}

impl ChampionSelection {
    pub fn new() -> Self {
        Self {
            current: Signal::new(None),
            picks: Signal::new((0, false)),
            scope_request: Signal::new(None),
            match_context: Signal::new(None),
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

    fn publish(&self, state: &AppState, pick: ChampRef, show_build: bool) {
        // `updateBanner(id, name)`: the topbar names the pick.
        state.live.select_banner(state, pick.id, &pick.name);
        let mut current = self.current;
        current.set(Some(pick));
        self.count_pick(show_build);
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
        self.publish(state, pick, show_build);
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
            self.publish(state, pick, false);
        }
    }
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
    use crate::data::store_with;
    use companion_core::prefs::WriteCommand;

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
            ChampRef {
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
        let diana = Some(ChampRef {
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
