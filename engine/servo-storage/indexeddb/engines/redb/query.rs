/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: finds records in object stores and in indexes, in the order of their keys.

use sanderling_store::redb::ReadableTable;
use storage_traits::indexeddb::{CursorDirection, CursorStep, IndexedDBKeyRange, IndexedDBKeyType};

use super::encoding;
use super::tables::Tables;
use crate::shared::StoreError;

/// Where to look, with the id that the object store or the index has in the database.
#[derive(Clone, Copy)]
pub(super) enum Source {
    Store(u32),
    /// With the object store that it belongs to.
    Index(u32, u32),
}

pub(super) struct Found {
    pub key: Vec<u8>,
    pub primary_key: Vec<u8>,
    /// Empty if it was not asked for.
    pub data: Vec<u8>,
}

/// A place between two entries of an index: before the first one that is not lower than this key
/// and primary key. For an object store, the second part is empty.
type Place = (Vec<u8>, Vec<u8>);

/// The part of a table from one place to another.
pub(super) struct Part {
    from: Place,
    /// None for the end.
    to: Option<Place>,
}

/// No key is between a key and this.
fn just_after(mut key: Vec<u8>) -> Vec<u8> {
    key.push(0);
    key
}

fn before_key(key: &IndexedDBKeyType) -> Place {
    (encoding::serialize(key), Vec::new())
}

fn after_key(key: &IndexedDBKeyType) -> Place {
    (just_after(encoding::serialize(key)), Vec::new())
}

fn before_entry(key: &IndexedDBKeyType, primary_key: &IndexedDBKeyType) -> Place {
    (encoding::serialize(key), encoding::serialize(primary_key))
}

fn after_entry(key: &IndexedDBKeyType, primary_key: &IndexedDBKeyType) -> Place {
    let primary_key = just_after(encoding::serialize(primary_key));
    (encoding::serialize(key), primary_key)
}

impl Part {
    pub fn of(range: &IndexedDBKeyRange) -> Self {
        let from = match &range.lower {
            Some(key) if range.lower_open => after_key(key),
            Some(key) => before_key(key),
            None => Place::default(),
        };
        let to = range.upper.as_ref().map(|key| {
            if range.upper_open {
                before_key(key)
            } else {
                after_key(key)
            }
        });
        Self { from, to }
    }

    fn start_at(&mut self, place: Place) {
        if place > self.from {
            self.from = place;
        }
    }

    fn end_at(&mut self, place: Place) {
        if self.to.as_ref().is_none_or(|to| place < *to) {
            self.to = Some(place);
        }
    }

    fn is_empty(&self) -> bool {
        self.to.as_ref().is_some_and(|to| self.from >= *to)
    }

    /// The bounds in a table whose keys start with an id. The end is not in the range.
    pub fn of_records(&self, id: u32) -> std::ops::Range<(u32, &[u8])> {
        let end = match &self.to {
            _ if self.is_empty() => (id, &self.from.0[..]),
            Some(to) => (id, &to.0[..]),
            None => (id + 1, &[][..]),
        };
        (id, &self.from.0)..end
    }

    pub fn of_entries(&self, id: u32) -> std::ops::Range<(u32, &[u8], &[u8])> {
        let end = match &self.to {
            _ if self.is_empty() => (id, &self.from.0[..], &self.from.1[..]),
            Some(to) => (id, &to.0[..], &to.1[..]),
            None => (id + 1, &[][..], &[][..]),
        };
        (id, &self.from.0, &self.from.1)..end
    }
}

/// Finds the first `count` records in the range, or all if it is 0. With a `step`, finds the
/// record that the cursor goes to.
pub(super) fn select<N, S, I, R, E>(
    tables: &Tables<N, S, I, R, E>,
    source: Source,
    range: &IndexedDBKeyRange,
    step: Option<&CursorStep>,
    count: u32,
    with_data: bool,
) -> Result<Vec<Found>, StoreError>
where
    R: ReadableTable<(u32, &'static [u8]), &'static [u8]>,
    E: ReadableTable<(u32, &'static [u8], &'static [u8]), ()>,
{
    let is_index = matches!(source, Source::Index(..));
    let mut part = Part::of(range);
    let mut backwards = false;
    let mut each_key_once = false;
    let mut skipped = 0;
    if let Some(step) = step {
        backwards = matches!(
            step.direction,
            CursorDirection::Prev | CursorDirection::PrevUnique
        );
        each_key_once = is_index &&
            matches!(
                step.direction,
                CursorDirection::NextUnique | CursorDirection::PrevUnique
            );
        skipped = step.count.saturating_sub(1) as usize;

        if let Some(to) = &step.key {
            match step.primary_key.as_ref().filter(|_| is_index) {
                Some(primary) if backwards => part.end_at(after_entry(to, primary)),
                Some(primary) => part.start_at(before_entry(to, primary)),
                None if backwards => part.end_at(after_key(to)),
                None => part.start_at(before_key(to)),
            }
        }
        if let Some(position) = &step.position {
            let primary = step.object_store_position.as_ref();
            match primary.filter(|_| is_index && !each_key_once) {
                Some(primary) if backwards => part.end_at(before_entry(position, primary)),
                Some(primary) => part.start_at(after_entry(position, primary)),
                None if backwards => part.end_at(before_key(position)),
                None => part.start_at(after_key(position)),
            }
        }
    }
    let most = if count == 0 {
        usize::MAX
    } else {
        count as usize
    };

    let (store, index) = match source {
        Source::Store(id) => {
            let records = tables.records.range(part.of_records(id))?;
            let read = |found: Result<_, _>| {
                let (key, data): (
                    sanderling_store::redb::AccessGuard<'_, (u32, &'static [u8])>,
                    sanderling_store::redb::AccessGuard<'_, &'static [u8]>,
                ) = found?;
                let key = key.value().1.to_vec();
                Ok(Found {
                    primary_key: key.clone(),
                    key,
                    data: if with_data {
                        data.value().to_vec()
                    } else {
                        Vec::new()
                    },
                })
            };
            return if backwards {
                records.rev().skip(skipped).take(most).map(read).collect()
            } else {
                records.skip(skipped).take(most).map(read).collect()
            };
        },
        Source::Index(id, store) => (store, id),
    };

    let mut entries = Vec::new();
    if each_key_once {
        // Of the records with the same key, the one with the lowest primary key counts, in both
        // directions.
        while entries.len() < most {
            let mut range = tables.entries.range(part.of_entries(index))?;
            let next = if backwards {
                range.next_back()
            } else {
                range.next()
            };
            let Some(next) = next.transpose()? else { break };
            let (_, key, primary_key) = next.0.value();
            let key = key.to_vec();
            let mut primary_key = primary_key.to_vec();
            if backwards {
                part.end_at((key.clone(), Vec::new()));
                let from = part.from.clone().max((key.clone(), Vec::new()));
                let same = (index, &from.0[..], &from.1[..])..;
                if let Some(first) = tables.entries.range(same)?.next().transpose()? {
                    primary_key = first.0.value().2.to_vec();
                }
            } else {
                part.start_at((just_after(key.clone()), Vec::new()));
            }
            if skipped > 0 {
                skipped -= 1;
            } else {
                entries.push((key, primary_key));
            }
        }
    } else {
        let range = tables.entries.range(part.of_entries(index))?;
        let mut range: Box<dyn Iterator<Item = _>> = if backwards {
            Box::new(range.rev())
        } else {
            Box::new(range)
        };
        for _ in 0..skipped {
            range.next().transpose()?;
        }
        for found in range.take(most) {
            let (entry, _) = found?;
            let (_, key, primary_key) = entry.value();
            entries.push((key.to_vec(), primary_key.to_vec()));
        }
    }
    let mut found = Vec::with_capacity(entries.len());
    for (key, primary_key) in entries {
        let mut data = Vec::new();
        if with_data {
            let Some(record) = tables.records.get((store, &primary_key[..]))? else {
                return Err(StoreError::Damaged("an index has a record that is missing"));
            };
            data = record.value().to_vec();
        }
        found.push(Found {
            key,
            primary_key,
            data,
        });
    }
    Ok(found)
}

pub(super) fn count<N, S, I, R, E>(
    tables: &Tables<N, S, I, R, E>,
    source: Source,
    range: &IndexedDBKeyRange,
) -> Result<u64, StoreError>
where
    R: ReadableTable<(u32, &'static [u8]), &'static [u8]>,
    E: ReadableTable<(u32, &'static [u8], &'static [u8]), ()>,
{
    let part = Part::of(range);
    let mut count = 0;
    match source {
        Source::Store(id) => {
            for record in tables.records.range(part.of_records(id))? {
                record?;
                count += 1;
            }
        },
        Source::Index(id, _) => {
            for entry in tables.entries.range(part.of_entries(id))? {
                entry?;
                count += 1;
            }
        },
    }
    Ok(count)
}
