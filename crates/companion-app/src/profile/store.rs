//! The account helpers of companion-core read and write through the string
//! storage seam; the window's storage mirror is `StoreAccess`, whose writes
//! the shell flushes as `storage_set`/`storage_remove`.

use companion_core::profile_overview::accounts::{StringRead, StringStore};

use crate::data::StoreAccess;

impl StringRead for StoreAccess<'_> {
    fn get(&self, key: &str) -> Option<String> {
        self.get_item(key).map(str::to_owned)
    }
}

impl StringStore for StoreAccess<'_> {
    fn set(&mut self, key: &str, value: &str) {
        self.set_item(key, value);
    }

    fn remove(&mut self, key: &str) {
        self.remove_item(key);
    }
}
