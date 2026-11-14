//! The session caches of the match details and timelines
//! (`matchDetailCache`, `timelineCache`, `timelineV5Cache`): at most fifty
//! entries, evicted in insertion order. Without the cap the details would
//! pile up without limit.

/// How many entries a session cache keeps.
pub const CACHE_CAP: usize = 50;

/// An insertion-ordered map with a cap: like the JS `Map` the caches were,
/// writing an existing key keeps its place, and a new key past the cap
/// evicts the oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct InsertionCache<K, V> {
    entries: Vec<(K, V)>,
}

impl<K, V> Default for InsertionCache<K, V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<K: PartialEq + Clone, V> InsertionCache<K, V> {
    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, value)| value)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    /// Makes room for `key` (a new key at the cap evicts the oldest entry).
    /// The JS does this before it starts a fetch, so a pending request holds
    /// its place already.
    pub fn reserve(&mut self, key: &K) {
        if self.entries.len() >= CACHE_CAP && !self.contains(key) {
            self.entries.remove(0);
        }
    }

    /// Stores a value; an existing key keeps its place.
    pub fn insert(&mut self, key: K, value: V) {
        self.reserve(&key);
        match self.entries.iter_mut().find(|(known, _)| *known == key) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((key, value)),
        }
    }

    /// Replaces the value of a key that is still cached; an entry evicted
    /// meanwhile stays gone (a response that arrives late does not bring it
    /// back). `false` when the key is not cached.
    pub fn update(&mut self, key: &K, value: V) -> bool {
        match self.entries.iter_mut().find(|(known, _)| known == key) {
            Some(entry) => {
                entry.1 = value;
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, key: &K) {
        self.entries.retain(|(known, _)| known != key);
    }

    /// The keys, oldest first.
    pub fn keys(&self) -> Vec<K> {
        self.entries.iter().map(|(key, _)| key.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
