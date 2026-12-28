/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: what is in the file of a database.

use sanderling_store::redb::{
    ReadOnlyTable, ReadTransaction, ReadableTable, Table, TableDefinition, WriteTransaction,
};
use storage_traits::indexeddb::KeyPath;

use crate::shared::StoreError;

/// An object store: its id, its key path, and the next number of its key generator or 0.
type StoreValue = (u32, Option<&'static [u8]>, i64);
/// An index: its id, its key path, whether it is unique and whether it has an entry for each part
/// of an array.
type IndexValue = (u32, &'static [u8], bool, bool);
/// The id of an object store and the key of a record.
type RecordKey = (u32, &'static [u8]);
/// The id of an index, a key in it, and the key of the record in the object store.
type EntryKey = (u32, &'static [u8], &'static [u8]);
/// The same entry by its record: the id of the object store, the key of the record, the id of the
/// index and the key in it.
type RecordEntryKey = (u32, &'static [u8], u32, &'static [u8]);
/// The id of an object store and the name of an index.
type IndexKey = (u32, &'static str);

const NUMBERS: TableDefinition<&str, u64> = TableDefinition::new("numbers");
const STORES: TableDefinition<&str, StoreValue> = TableDefinition::new("stores");
const INDEXES: TableDefinition<IndexKey, IndexValue> = TableDefinition::new("indexes");
const RECORDS: TableDefinition<RecordKey, &[u8]> = TableDefinition::new("records");
const ENTRIES: TableDefinition<EntryKey, ()> = TableDefinition::new("entries");
const RECORD_ENTRIES: TableDefinition<RecordEntryKey, ()> = TableDefinition::new("record_entries");

/// The numbers in `NUMBERS`.
pub(super) const VERSION: &str = "version";
pub(super) const NEXT_ID: &str = "next id";

pub(super) type Numbers<'t> = Table<'t, &'static str, u64>;
pub(super) type Stores<'t> = Table<'t, &'static str, StoreValue>;
pub(super) type Indexes<'t> = Table<'t, IndexKey, IndexValue>;
pub(super) type Records<'t> = Table<'t, RecordKey, &'static [u8]>;
pub(super) type Entries<'t> = Table<'t, EntryKey, ()>;
pub(super) type RecordEntries<'t> = Table<'t, RecordEntryKey, ()>;

/// The tables that requests read from, in a transaction of either kind.
pub(super) struct Tables<N, S, I, R, E> {
    pub numbers: N,
    pub stores: S,
    pub indexes: I,
    pub records: R,
    pub entries: E,
}

pub(super) type ReadTables = Tables<
    ReadOnlyTable<&'static str, u64>,
    ReadOnlyTable<&'static str, StoreValue>,
    ReadOnlyTable<IndexKey, IndexValue>,
    ReadOnlyTable<RecordKey, &'static [u8]>,
    ReadOnlyTable<EntryKey, ()>,
>;

pub(super) struct WriteTables<'t> {
    pub all: Tables<Numbers<'t>, Stores<'t>, Indexes<'t>, Records<'t>, Entries<'t>>,
    pub record_entries: RecordEntries<'t>,
}

pub(super) fn to_read(transaction: &ReadTransaction) -> Result<ReadTables, StoreError> {
    Ok(Tables {
        numbers: transaction.open_table(NUMBERS)?,
        stores: transaction.open_table(STORES)?,
        indexes: transaction.open_table(INDEXES)?,
        records: transaction.open_table(RECORDS)?,
        entries: transaction.open_table(ENTRIES)?,
    })
}

/// Makes the tables if they are not there.
pub(super) fn to_write(transaction: &WriteTransaction) -> Result<WriteTables<'_>, StoreError> {
    Ok(WriteTables {
        all: Tables {
            numbers: transaction.open_table(NUMBERS)?,
            stores: transaction.open_table(STORES)?,
            indexes: transaction.open_table(INDEXES)?,
            records: transaction.open_table(RECORDS)?,
            entries: transaction.open_table(ENTRIES)?,
        },
        record_entries: transaction.open_table(RECORD_ENTRIES)?,
    })
}

/// Whether a database was made in this file.
pub(super) fn are_there(transaction: &ReadTransaction) -> Result<bool, StoreError> {
    use sanderling_store::redb::TableError;
    match transaction.open_table(NUMBERS) {
        Ok(numbers) => Ok(numbers.get(VERSION)?.is_some()),
        Err(TableError::TableDoesNotExist(_)) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Deletes everything.
pub(super) fn clear(transaction: &WriteTransaction) -> Result<(), StoreError> {
    transaction.delete_table(NUMBERS)?;
    transaction.delete_table(STORES)?;
    transaction.delete_table(INDEXES)?;
    transaction.delete_table(RECORDS)?;
    transaction.delete_table(ENTRIES)?;
    transaction.delete_table(RECORD_ENTRIES)?;
    Ok(())
}

pub(super) struct ObjectStore {
    pub id: u32,
    pub name: String,
    pub key_path: Option<KeyPath>,
    /// The number that the next generated key gets. 0 if there is no key generator.
    pub next_key: i64,
}

pub(super) struct Index {
    pub id: u32,
    pub name: String,
    pub key_path: KeyPath,
    pub unique: bool,
    pub multi_entry: bool,
}

fn read_key_path(bytes: &[u8]) -> Result<KeyPath, StoreError> {
    postcard::from_bytes(bytes).map_err(|_| StoreError::Damaged("a key path"))
}

impl<N, S, I, R, E> Tables<N, S, I, R, E>
where
    S: ReadableTable<&'static str, StoreValue>,
    I: ReadableTable<IndexKey, IndexValue>,
{
    pub fn store(&self, name: &str) -> Result<ObjectStore, StoreError> {
        let found = self.stores.get(name)?.ok_or(StoreError::NotFound)?;
        let (id, key_path, next_key) = found.value();
        Ok(ObjectStore {
            id,
            name: name.to_owned(),
            key_path: key_path.map(read_key_path).transpose()?,
            next_key,
        })
    }

    pub fn index(&self, store: u32, name: &str) -> Result<Option<Index>, StoreError> {
        let Some(found) = self.indexes.get((store, name))? else {
            return Ok(None);
        };
        let (id, key_path, unique, multi_entry) = found.value();
        Ok(Some(Index {
            id,
            name: name.to_owned(),
            key_path: read_key_path(key_path)?,
            unique,
            multi_entry,
        }))
    }

    pub fn indexes_of(&self, store: u32) -> Result<Vec<Index>, StoreError> {
        let mut indexes = Vec::new();
        for found in self.indexes.range((store, "")..(store + 1, ""))? {
            let (key, value) = found?;
            let (id, key_path, unique, multi_entry) = value.value();
            indexes.push(Index {
                id,
                name: key.value().1.to_owned(),
                key_path: read_key_path(key_path)?,
                unique,
                multi_entry,
            });
        }
        Ok(indexes)
    }
}

impl WriteTables<'_> {
    pub fn next_id(&mut self) -> Result<u32, StoreError> {
        let next = self
            .all
            .numbers
            .get(NEXT_ID)?
            .map_or(1, |next| next.value());
        let id = u32::try_from(next).ok().filter(|id| *id < u32::MAX);
        let id = id.ok_or(StoreError::Damaged("the next id"))?;
        self.all.numbers.insert(NEXT_ID, next + 1)?;
        Ok(id)
    }

    pub fn put_store(&mut self, store: &ObjectStore) -> Result<(), StoreError> {
        let key_path = store
            .key_path
            .as_ref()
            .map(|path| postcard::to_stdvec(path).expect("Key paths can always be written"));
        let value = (store.id, key_path.as_deref(), store.next_key);
        self.all.stores.insert(store.name.as_str(), value)?;
        Ok(())
    }

    pub fn put_index(&mut self, store: u32, index: &Index) -> Result<(), StoreError> {
        let key_path =
            postcard::to_stdvec(&index.key_path).expect("Key paths can always be written");
        let value = (index.id, &key_path[..], index.unique, index.multi_entry);
        self.all
            .indexes
            .insert((store, index.name.as_str()), value)?;
        Ok(())
    }

    pub fn put_entry(
        &mut self,
        store: u32,
        index: u32,
        value: &[u8],
        primary_key: &[u8],
    ) -> Result<(), StoreError> {
        self.all.entries.insert((index, value, primary_key), ())?;
        self.record_entries
            .insert((store, primary_key, index, value), ())?;
        Ok(())
    }
}
