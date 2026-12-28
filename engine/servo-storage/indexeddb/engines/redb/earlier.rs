/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: takes over a database that an earlier version has kept in SQLite.

use std::path::Path;

use sanderling_store::redb::WriteTransaction;
use sanderling_store::sqlite::{self, Database};

use super::tables::{self, Index, NEXT_ID, ObjectStore, VERSION};
use crate::shared::StoreError;

fn number(value: i64) -> sqlite::Result<u32> {
    let number = u32::try_from(value).ok().filter(|id| *id < u32::MAX);
    number.ok_or(sqlite::Error::Damaged("an id"))
}

/// Replaces everything in the new file with what is in the old one. Keys are stored in the same
/// way in both.
pub(super) fn carry_over(change: &WriteTransaction, path: &Path) -> Result<(), StoreError> {
    let old = Database::open(path)?;
    tables::clear(change)?;
    let mut new = tables::to_write(change)?;
    // Errors of the new file end the reading of the old one, and are kept here.
    let mut failure = Ok(());
    let mut keep = |result: Result<(), StoreError>| {
        result.map_err(|error| {
            failure = Err(error);
            sqlite::Error::Damaged("the new file has an error")
        })
    };
    let mut highest_id = 0;
    let mut version = None;

    let mut read = || -> sqlite::Result<()> {
        let of_database = old.table("database", &["version"])?;
        of_database.each(|row| {
            version = Some(row.integer(0)? as u64);
            Ok(())
        })?;
        let stores = old.table(
            "object_store",
            &["id", "name", "key_path", "auto_increment"],
        )?;
        stores.each(|row| {
            let key_path = row.blob(2)?;
            let store = ObjectStore {
                id: number(row.integer(0)?)?,
                name: row.text(1)?,
                key_path: if key_path.is_empty() {
                    None
                } else {
                    Some(
                        postcard::from_bytes(&key_path)
                            .map_err(|_| sqlite::Error::Damaged("a key path"))?,
                    )
                },
                next_key: row.integer(3)?,
            };
            highest_id = highest_id.max(store.id);
            keep(new.put_store(&store))
        })?;
        let indexes = old.table(
            "object_store_index",
            &[
                "id",
                "object_store_id",
                "name",
                "key_path",
                "unique_index",
                "multi_entry_index",
            ],
        )?;
        indexes.each(|row| {
            let index = Index {
                id: number(row.integer(0)?)?,
                name: row.text(2)?,
                key_path: postcard::from_bytes(&row.blob(3)?)
                    .map_err(|_| sqlite::Error::Damaged("a key path"))?,
                unique: row.integer(4)? != 0,
                multi_entry: row.integer(5)? != 0,
            };
            highest_id = highest_id.max(index.id);
            keep(new.put_index(number(row.integer(1)?)?, &index))
        })?;
        let records = old.table("object_data", &["object_store_id", "key", "data"])?;
        records.each(|row| {
            let (store, key, data) = (number(row.integer(0)?)?, row.blob(1)?, row.blob(2)?);
            let result = new.all.records.insert((store, &key[..]), &data[..]);
            keep(result.map(|_| ()).map_err(StoreError::from))
        })?;
        let entries = old.table(
            "index_data",
            &["index_id", "value", "object_data_key", "object_store_id"],
        )?;
        entries.each(|row| {
            let (index, store) = (number(row.integer(0)?)?, number(row.integer(3)?)?);
            keep(new.put_entry(store, index, &row.blob(1)?, &row.blob(2)?))
        })
    };
    let result = read();
    failure?;
    result?;
    let version = version.ok_or(StoreError::Damaged("the version of a database"))?;
    new.all.numbers.insert(VERSION, version)?;
    new.all.numbers.insert(NEXT_ID, u64::from(highest_id) + 1)?;
    Ok(())
}
