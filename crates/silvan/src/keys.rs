use std::collections::{HashMap, hash_map::Entry};
use std::{fmt, hash::Hash};

/// The first conflict found by [`validate_keys`], in iteration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DuplicateKey<K> {
    /// The key at its first occurrence.
    pub key: K,
    /// Zero-based position of the original key.
    pub first_index: usize,
    /// Zero-based position of the first repeated key.
    pub duplicate_index: usize,
}

impl<K: fmt::Debug> fmt::Display for DuplicateKey<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "duplicate key {:?} at indices {} and {}",
            self.key, self.first_index, self.duplicate_index
        )
    }
}

impl<K: fmt::Debug> std::error::Error for DuplicateKey<K> {}

/// Check a proposed collection of keys before publishing it to a keyed loop.
///
/// Pass the complete proposed order, including existing keys when appending.
/// The check stops at the first repeat and uses one map entry per distinct key.
/// It accepts borrowed keys and requires no UI features. It never updates a signal.
///
/// ```
/// use silvan::validate_keys;
///
/// let current = [10, 20];
/// let incoming = [30, 20];
/// let error = validate_keys(current.iter().chain(&incoming).copied()).unwrap_err();
/// assert_eq!(error.key, 20);
/// assert_eq!((error.first_index, error.duplicate_index), (1, 3));
/// ```
pub fn validate_keys<K: Eq + Hash>(
    keys: impl IntoIterator<Item = K>,
) -> Result<(), DuplicateKey<K>> {
    let mut seen = HashMap::new();
    for (index, key) in keys.into_iter().enumerate() {
        match seen.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(index);
            }
            Entry::Occupied(entry) => {
                // Return the stored key without requiring K: Clone.
                let (key, first_index) = entry.remove_entry();
                return Err(DuplicateKey {
                    key,
                    first_index,
                    duplicate_index: index,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_empty_and_unique_keys() {
        assert_eq!(validate_keys(std::iter::empty::<u64>()), Ok(()));
        assert_eq!(validate_keys([u64::MAX, 0, 8]), Ok(()));
    }

    #[test]
    fn reports_first_repeat_in_input_order_and_stops_reading() {
        let keys = [9, 3, 5, 3]
            .into_iter()
            .chain(std::iter::from_fn(|| panic!("read beyond first repeat")));
        let error = validate_keys(keys).unwrap_err();
        assert_eq!(
            error,
            DuplicateKey {
                key: 3,
                first_index: 1,
                duplicate_index: 3
            }
        );
        assert_eq!(error.to_string(), "duplicate key 3 at indices 1 and 3");
    }

    #[test]
    fn records_can_lend_keys_and_append_indices_span_both_batches() {
        let records = [(String::from("cut"), 1), (String::from("drill"), 2)];
        let incoming = [(String::from("fit"), 3), (String::from("cut"), 4)];
        let keys = records.iter().chain(&incoming).map(|(id, _)| id);
        let error = validate_keys(keys).unwrap_err();
        assert_eq!(error.key, "cut");
        assert_eq!((error.first_index, error.duplicate_index), (0, 3));
    }
}
