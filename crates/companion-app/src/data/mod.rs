//! The data layer of the Dioxus app: the static catalogs over the `Backend`
//! seam, the champion selection and the builds storage bridge. The load
//! decisions are pure state machines over `companion-core` view models and
//! the storage bridges are pure functions over a [`StoreAccess`]; the Dioxus
//! handles stay thin and the shell wires them.

pub mod builds;
pub mod champion;
pub mod static_data;

use std::collections::BTreeMap;
use std::rc::Rc;

use companion_core::prefs::{Mutation, PrefStore, RemoteChange, StorageChange};
use serde_json::Value;

use crate::state::AppBackend;

/// Outside a router panel the component itself is the visible host.
pub(crate) fn tab_visible(state: &crate::state::AppState) -> bool {
    use dioxus::prelude::*;
    try_consume_context::<companion_core::shell::TabId>()
        .is_none_or(|tab| tab == *state.active_tab.read())
}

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
    /// The Builds tab's visible surface: recommendations or the saved-build editor.
    pub builds_view: dioxus::prelude::Signal<crate::builds::BuildsView>,
}

impl DataLayer {
    pub fn new(backend: Rc<AppBackend>) -> Self {
        Self {
            champs: crate::champs::ChampsState::new(backend.clone()),
            static_data: static_data::StaticData::new(backend),
            champion: champion::ChampionSelection::new(),
            builds_redraws: dioxus::prelude::Signal::new(0),
            builds_view: dioxus::prelude::Signal::new(crate::builds::BuildsView::Recommendations),
        }
    }
}

/// `LolData.readJSON(key, null)`: the read side the storage bridges share.
/// An absent key, a stored `null` and an unparsable value all read as `None`.
pub trait JsonRead {
    fn read_json(&mut self, key: &str) -> Option<Value>;
}

/// Parses a stored text for [`JsonRead`]: `Ok(None)` for a stored `null`,
/// `Err` for an unparsable value (the repair the write path owes, which a
/// render-time read must not do).
fn parse_json(raw: &str) -> Result<Option<Value>, ()> {
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Null) => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(_) => Err(()),
    }
}

/// A read-only look at the store for reactive reads. The JS `readJSON`
/// removes an unparsable value from the storage; a render-time read must not
/// write, so this reader leaves the repair to the next write path.
pub struct Peek<'a>(pub &'a PrefStore);

impl JsonRead for Peek<'_> {
    fn read_json(&mut self, key: &str) -> Option<Value> {
        parse_json(self.0.get(key)?).ok().flatten()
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
        self.set_item(key, &raw);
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
        match parse_json(self.store.get(key)?) {
            Ok(value) => value,
            Err(()) => {
                self.remove_item(key);
                None
            }
        }
    }
}

/// The source a change of the storage itself arrives under: the backend, a
/// source no window writes as, so the mirror treats it as foreign.
const STORAGE_SOURCE: &str = "backend";

/// Takes a `storage_initialize` snapshot over into the mirror after the
/// storage changed under it without a change event per key (a settings
/// import): every key the snapshot adds, changes or no longer holds arrives
/// the way a foreign `app-storage-changed` would, so a local write still on
/// its way keeps its value. Returns the changes that moved a visible value.
pub fn adopt_snapshot(
    store: &mut PrefStore,
    snapshot: &BTreeMap<String, String>,
) -> Vec<StorageChange> {
    let dropped: Vec<String> = store
        .entries()
        .filter(|(key, _)| !snapshot.contains_key(*key))
        .map(|(key, _)| key.to_owned())
        .collect();
    dropped
        .into_iter()
        .map(|key| (key, None))
        .chain(
            snapshot
                .iter()
                .map(|(key, value)| (key.clone(), Some(value.clone()))),
        )
        .filter_map(|(key, value)| {
            store.apply_remote_change(&RemoteChange {
                key,
                value,
                source_id: STORAGE_SOURCE.to_owned(),
            })
        })
        .collect()
}

/// A store holding `entries`, for the storage tests of the data layer.
#[cfg(test)]
pub(crate) fn store_with(entries: &[(&str, &str)]) -> PrefStore {
    PrefStore::with_snapshot("main", entries.iter().map(|(key, value)| (*key, *value)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_core::prefs::WriteCommand;
    use serde_json::json;

    fn snapshot(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    /// A replace import leaves SQLite with the imported keys only: the mirror
    /// takes the new values, drops what the storage no longer holds, and the
    /// next read-modify-write starts from the imported document.
    #[test]
    fn a_snapshot_replaces_what_the_storage_changed_under_the_mirror() {
        let mut store = store_with(&[
            ("builds_v2", r#"{"old":true}"#),
            ("mode_v1", "rift"),
            ("gone_v1", "1"),
        ]);
        let changes = adopt_snapshot(
            &mut store,
            &snapshot(&[
                ("builds_v2", r#"{"imported":true}"#),
                ("mode_v1", "rift"),
                ("new_v1", "x"),
            ]),
        );
        let moved: Vec<(&str, Option<&str>)> = changes
            .iter()
            .map(|change| (change.key.as_str(), change.new_value.as_deref()))
            .collect();
        assert_eq!(
            moved,
            [
                ("gone_v1", None),
                ("builds_v2", Some(r#"{"imported":true}"#)),
                ("new_v1", Some("x")),
            ],
            "an unchanged key is no change"
        );
        assert_eq!(store.get("builds_v2"), Some(r#"{"imported":true}"#));
        assert_eq!(store.get("gone_v1"), None);
        assert_eq!(store.get("new_v1"), Some("x"));

        let mut access = StoreAccess::new(&mut store);
        access.write_json("builds_v2", &json!({ "edited": true }));
        let mutations = access.into_mutations();
        assert_eq!(
            mutations[0].change.old_value.as_deref(),
            Some(r#"{"imported":true}"#),
            "the next edit starts from the imported value"
        );
    }

    #[test]
    fn a_local_write_on_its_way_keeps_its_value_against_the_snapshot() {
        let mut store = store_with(&[("mode_v1", "rift")]);
        let pending = store.set_item("mode_v1", "aram").expect("a write");
        let changes = adopt_snapshot(&mut store, &snapshot(&[("mode_v1", "arena")]));
        assert!(changes.is_empty(), "the write runs after the import");
        assert_eq!(store.get("mode_v1"), Some("aram"));
        store.write_succeeded(&pending.ticket);
        assert!(
            adopt_snapshot(&mut store, &snapshot(&[("mode_v1", "aram")])).is_empty(),
            "the stored value is the visible one"
        );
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
