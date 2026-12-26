//! What a device must keep between runs, and what changed since the app last saved it.
//!
//! The MLS state is a map of key to value. Saving the whole map on every message does not
//! scale past a few conversations (the prototype measured 14 to 37 KiB per conversation),
//! so the app saves the entries that changed: [`Changes`]. It must save them **before**
//! sending the message they belong to. A device that sends, crashes and comes back with
//! the older state would encrypt its next message with a key it already used.

use std::collections::HashMap;

use zeroize::Zeroize;

/// The entries that changed since the last `Device::take_changes`. The values hold
/// private keys: the app encrypts them before writing them anywhere (docs/e2ee.md §8).
#[derive(Default)]
pub struct Changes {
    put: Vec<(Vec<u8>, Vec<u8>)>,
    delete: Vec<Vec<u8>>,
}

impl Changes {
    /// Entries to write: key and new value.
    pub fn put(&self) -> &[(Vec<u8>, Vec<u8>)] {
        &self.put
    }

    /// Keys to delete.
    pub fn delete(&self) -> &[Vec<u8>] {
        &self.delete
    }

    pub fn is_empty(&self) -> bool {
        self.put.is_empty() && self.delete.is_empty()
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        for (_, value) in &mut self.put {
            value.zeroize();
        }
    }
}

impl std::fmt::Debug for Changes {
    // Never the values.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Changes {{ put: {}, delete: {} }}", self.put.len(), self.delete.len())
    }
}

/// The state as the app last saved it, to tell what changed.
#[derive(Default)]
pub(crate) struct Saved {
    entries: HashMap<Vec<u8>, Vec<u8>>,
}

impl Saved {
    /// The state the app restored from: nothing in it needs saving again.
    pub(crate) fn from_entries(entries: &HashMap<Vec<u8>, Vec<u8>>) -> Self {
        Self { entries: entries.clone() }
    }

    /// What differs between `current` and what was saved, and remembers `current` as saved.
    pub(crate) fn changes(&mut self, current: &HashMap<Vec<u8>, Vec<u8>>) -> Changes {
        let mut changes = Changes::default();
        for (key, value) in current {
            if self.entries.get(key) != Some(value) {
                changes.put.push((key.clone(), value.clone()));
            }
        }
        for key in self.entries.keys() {
            if !current.contains_key(key) {
                changes.delete.push(key.clone());
            }
        }
        for (key, value) in &changes.put {
            if let Some(mut old) = self.entries.insert(key.clone(), value.clone()) {
                old.zeroize();
            }
        }
        for key in &changes.delete {
            if let Some(mut old) = self.entries.remove(key) {
                old.zeroize();
            }
        }
        // A stable order, so two runs of the same thing write the same thing.
        changes.put.sort();
        changes.delete.sort();
        changes
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        for value in self.entries.values_mut() {
            value.zeroize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> HashMap<Vec<u8>, Vec<u8>> {
        pairs.iter().map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec())).collect()
    }

    #[test]
    fn only_what_changed_is_handed_out_once() {
        let mut saved = Saved::default();
        let first = saved.changes(&map(&[("a", "1"), ("b", "2")]));
        assert_eq!(first.put(), [(b"a".to_vec(), b"1".to_vec()), (b"b".to_vec(), b"2".to_vec())]);
        assert!(first.delete().is_empty());

        // Nothing happened: nothing to save.
        assert!(saved.changes(&map(&[("a", "1"), ("b", "2")])).is_empty());

        // One value changed, one entry went away, one is new.
        let next = saved.changes(&map(&[("a", "9"), ("c", "3")]));
        assert_eq!(next.put(), [(b"a".to_vec(), b"9".to_vec()), (b"c".to_vec(), b"3".to_vec())]);
        assert_eq!(next.delete(), [b"b".to_vec()]);
        assert!(saved.changes(&map(&[("a", "9"), ("c", "3")])).is_empty());
    }

    #[test]
    fn a_restored_state_has_nothing_to_save() {
        let state = map(&[("a", "1")]);
        let mut saved = Saved::from_entries(&state);
        assert!(saved.changes(&state).is_empty());
    }
}
