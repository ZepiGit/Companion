//! The data layer of the Dioxus app: the static catalogs over the `Backend`
//! seam, the champion selection and the builds storage bridge. The load
//! decisions are pure state machines over `companion-core` view models and
//! the storage bridges are pure functions over a [`StoreAccess`]; the Dioxus
//! handles stay thin and the shell wires them.

pub mod builds;
pub mod champion;
pub mod static_data;

use std::rc::Rc;

use companion_core::prefs::{Mutation, PrefStore};
use serde_json::Value;

use crate::state::AppBackend;

/// The data layer's Dioxus handle: installed once by the shell and read by
/// the tab surfaces.
#[derive(Clone)]
pub struct DataLayer {
    pub static_data: static_data::StaticData,
    pub champion: champion::ChampionSelection,
    /// The left column of the Champs tab: lists, hub, drawer and their loads.
    pub champs: crate::champs::ChampsState,
    /// Counts the manager redraws of the builds tab (`renderManager()` after a
    /// build-level action); each one rebuilds the memoized pro list.
    pub builds_redraws: dioxus::prelude::Signal<u64>,
}

impl DataLayer {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            champs: crate::champs::ChampsState::new(backend.clone()),
            static_data: static_data::StaticData::new(backend),
            champion: champion::ChampionSelection::new(),
            builds_redraws: dioxus::prelude::Signal::new(0),
        }
    }
}

/// `LolData.readJSON(key, null)`: the read side the storage bridges share.
/// An absent key, a stored `null` and an unparsable value all read as `None`.
pub trait JsonRead {
    fn read_json(&mut self, key: &str) -> Option<Value>;
}

/// A read-only look at the store for reactive reads. The JS `readJSON`
/// removes an unparsable value from the storage; a render-time read must not
/// write, so this reader leaves the repair to the next write path.
pub struct Peek<'a>(pub &'a PrefStore);

impl JsonRead for Peek<'_> {
    fn read_json(&mut self, key: &str) -> Option<Value> {
        match serde_json::from_str::<Value>(self.0.get(key)?) {
            Ok(Value::Null) | Err(_) => None,
            Ok(value) => Some(value),
        }
    }
}

/// A `PrefStore` borrow that remembers the writes its calls caused. The
/// storage helpers of `ui/shared.js` (`readJSON`, `setItem` + `JSON.stringify`)
/// read and write in one breath; the shell needs the resulting
/// `storage_set`/`storage_remove` commands afterwards to flush them, so the
/// helpers here collect the [`Mutation`]s instead of owning a backend.
pub struct StoreAccess<'a> {
    store: &'a mut PrefStore,
    mutations: Vec<Mutation>,
}

impl<'a> StoreAccess<'a> {
    pub fn new(store: &'a mut PrefStore) -> Self {
        Self {
            store,
            mutations: Vec::new(),
        }
    }

    /// The writes the calls so far issued, oldest first.
    pub fn into_mutations(self) -> Vec<Mutation> {
        self.mutations
    }

    /// `AppStorage.getItem`.
    pub fn get_item(&self, key: &str) -> Option<&str> {
        self.store.get(key)
    }

    /// `AppStorage.setItem(key, value)` for the keys that hold a plain
    /// string, not JSON (`targetMode_v1`), and for a value that is serialized
    /// already (the profile snapshots are written as the JSON text they hold).
    pub fn set_item(&mut self, key: &str, value: &str) {
        if let Some(mutation) = self.store.set_item(key, value) {
            self.mutations.push(mutation);
        }
    }

    /// `AppStorage.setItem(key, JSON.stringify(value))`.
    pub fn write_json(&mut self, key: &str, value: &Value) {
        let raw = serde_json::to_string(value).expect("a JSON value serializes");
        if let Some(mutation) = self.store.set_item(key, &raw) {
            self.mutations.push(mutation);
        }
    }

    /// `AppStorage.removeItem`.
    pub fn remove_item(&mut self, key: &str) {
        if let Some(mutation) = self.store.remove_item(key) {
            self.mutations.push(mutation);
        }
    }
}

impl JsonRead for StoreAccess<'_> {
    /// The unparsable value is removed from the storage like the JS does, so
    /// the next read is clean.
    fn read_json(&mut self, key: &str) -> Option<Value> {
        let raw = self.store.get(key)?;
        match serde_json::from_str::<Value>(raw) {
            Ok(Value::Null) => None,
            Ok(value) => Some(value),
            Err(_) => {
                self.remove_item(key);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::prefs::WriteCommand;
    use serde_json::json;

    fn store_with(entries: &[(&str, &str)]) -> PrefStore {
        PrefStore::with_snapshot("main", entries.iter().map(|(key, value)| (*key, *value)))
    }

    #[test]
    fn read_json_matches_the_shared_helper() {
        let mut store = store_with(&[("ok", r#"{"a":1}"#), ("null", "null"), ("bad", "{oops")]);
        let mut access = StoreAccess::new(&mut store);
        assert_eq!(access.read_json("ok"), Some(json!({ "a": 1 })));
        assert_eq!(access.read_json("missing"), None);
        assert_eq!(
            access.read_json("null"),
            None,
            "a stored null is the fallback"
        );
        assert!(
            access.into_mutations().is_empty(),
            "good reads write nothing"
        );

        // A corrupt value reads as the fallback AND is removed from the
        // storage, so the next read is clean (LolData.readJSON).
        let mut access = StoreAccess::new(&mut store);
        assert_eq!(access.read_json("bad"), None);
        let mutations = access.into_mutations();
        assert_eq!(mutations.len(), 1);
        assert_eq!(
            mutations[0].write,
            WriteCommand::Remove {
                key: "bad".to_owned()
            }
        );
        assert_eq!(store.get("bad"), None);
    }

    #[test]
    fn peek_reads_the_same_values_but_never_repairs() {
        let store = store_with(&[("ok", "[1]"), ("null", "null"), ("bad", "{oops")]);
        let mut peek = Peek(&store);
        assert_eq!(peek.read_json("ok"), Some(json!([1])));
        assert_eq!(peek.read_json("null"), None);
        assert_eq!(peek.read_json("missing"), None);
        assert_eq!(peek.read_json("bad"), None);
        assert_eq!(
            store.get("bad"),
            Some("{oops"),
            "a render-time read writes nothing"
        );
    }

    #[test]
    fn set_item_stores_the_plain_string_and_skips_no_ops() {
        let mut store = store_with(&[("same", "manual")]);
        let mut access = StoreAccess::new(&mut store);
        access.set_item("targetMode_v1", "manual");
        access.set_item("same", "manual");
        let mutations = access.into_mutations();
        assert_eq!(
            mutations.len(),
            1,
            "writing the visible value again is a no-op"
        );
        assert_eq!(
            mutations[0].write,
            WriteCommand::Set {
                key: "targetMode_v1".to_owned(),
                value: "manual".to_owned()
            },
            "no JSON quoting around the string"
        );
    }

    #[test]
    fn write_json_stores_the_compact_form_and_skips_no_ops() {
        let mut store = store_with(&[("same", "[1,2]")]);
        let mut access = StoreAccess::new(&mut store);
        access.write_json("k", &json!({ "id": 131, "name": "Diana" }));
        access.write_json("same", &json!([1, 2]));
        let mutations = access.into_mutations();
        assert_eq!(
            mutations.len(),
            1,
            "writing the visible value again is a no-op"
        );
        assert_eq!(
            mutations[0].write,
            WriteCommand::Set {
                key: "k".to_owned(),
                value: r#"{"id":131,"name":"Diana"}"#.to_owned()
            }
        );
    }
}
