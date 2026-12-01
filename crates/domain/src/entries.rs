//! Port of `EntryList`. The container is part of the M1 contract; the
//! algorithms (`recompute_from`, `recompute_completion`, grouping, weekday
//! frequency) are added by the algorithm track.

use std::collections::BTreeMap;

use crate::models::Entry;
use crate::time::LocalDate;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntryList {
    entries: BTreeMap<LocalDate, Entry>,
}

impl EntryList {
    pub fn new() -> Self {
        Self::default()
    }

    /// The entry for `date`, or `Entry(date, UNKNOWN)` if none was added.
    pub fn get(&self, date: LocalDate) -> Entry {
        self.entries
            .get(&date)
            .cloned()
            .unwrap_or_else(|| Entry::new(date, Entry::UNKNOWN))
    }

    /// One entry per day in `[from, to]`, **newest first**. Empty if `from > to`.
    pub fn get_by_interval(&self, from: LocalDate, to: LocalDate) -> Vec<Entry> {
        if from.is_newer_than(to) {
            return Vec::new();
        }
        (from.0..=to.0)
            .rev()
            .map(|d| self.get(LocalDate(d)))
            .collect()
    }

    /// Adds `entry`, replacing any entry on the same date.
    pub fn add(&mut self, entry: Entry) {
        self.entries.insert(entry.date, entry);
    }

    /// All stored entries (including UNKNOWN placeholders), **newest first**.
    pub fn get_known(&self) -> Vec<Entry> {
        self.entries.values().rev().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

impl FromIterator<Entry> for EntryList {
    fn from_iter<I: IntoIterator<Item = Entry>>(iter: I) -> Self {
        let mut list = EntryList::new();
        for e in iter {
            list.add(e);
        }
        list
    }
}
