/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: keeps `localStorage` of all origins in one file. Servo had an SQLite database for
//! each.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use log::warn;
use sanderling_store::redb::{ReadableTable, Table, TableDefinition, TableError};
use sanderling_store::sqlite::Database;
use sanderling_store::{Store, earlier};

use crate::shared::StoreError;
use crate::webstorage::OriginEntry;

/// The values, by origin and key.
const ITEMS: TableDefinition<(&str, &str), &str> = TableDefinition::new("items");

/// The most memory for what was read, in bytes. The items of open pages are in memory anyway.
const CACHE_SIZE: usize = 2 * 1024 * 1024;

pub(super) fn open(config_dir: &Path) -> Result<Arc<Store>, StoreError> {
    match Store::open(&config_dir.join("webstorage.redb"), CACHE_SIZE) {
        Ok(store) => Ok(store),
        Err(error) => {
            // Such as a second browser with the same folder. Pages work, but nothing is kept.
            warn!("Could not open localStorage: {error}");
            Ok(Store::in_memory()?)
        },
    }
}

/// The part of the file that belongs to an origin.
pub(super) struct OriginFile {
    store: Arc<Store>,
    origin: String,
}

impl OriginFile {
    /// `earlier` is the folder with the database of an earlier version.
    pub fn new(
        store: Arc<Store>,
        origin: String,
        earlier: Option<PathBuf>,
    ) -> Result<Self, StoreError> {
        let file = Self { store, origin };
        if let Some(earlier) = earlier {
            file.carry_over(&earlier.join("webstorage.sqlite"))?;
        }
        Ok(file)
    }

    fn carry_over(&self, path: &Path) -> Result<(), StoreError> {
        if !earlier::is_due(&self.store, &self.origin, path)? {
            return Ok(());
        }
        let mut items = OriginEntry::default();
        let result = Database::open(path).and_then(|old| {
            old.table("data", &["key", "value"])?.each(|row| {
                items.insert(row.text(0)?, row.text(1)?);
                Ok(())
            })
        });
        let result = result.map_err(StoreError::from);
        let is_damaged = match &result {
            Ok(()) => false,
            Err(error) if error.is_damage() => {
                warn!("Could not read all of {path:?}: {error}");
                true
            },
            // It may work the next time.
            Err(_) => return result,
        };
        let change = self.store.change()?;
        {
            let mut table = change.open_table(ITEMS)?;
            if !is_damaged {
                self.delete_items(&mut table)?;
            }
            for (key, value) in items.inner() {
                table.insert((&*self.origin, &**key), &**value)?;
            }
        }
        earlier::note(&change, &self.origin, path, is_damaged)?;
        Ok(self.store.commit_now(change)?)
    }

    fn delete_items(
        &self,
        table: &mut Table<'_, (&'static str, &'static str), &'static str>,
    ) -> Result<(), StoreError> {
        let next = format!("{}\0", self.origin);
        table.retain_in((&*self.origin, "")..(&*next, ""), |_, _| false)?;
        Ok(())
    }

    pub fn load(&self) -> Result<OriginEntry, StoreError> {
        let mut items = OriginEntry::default();
        let table = match self.store.read()?.open_table(ITEMS) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(items),
            Err(error) => return Err(error.into()),
        };
        for item in table.range((&*self.origin, "")..)? {
            let (key, value) = item?;
            let (origin, key) = key.value();
            if origin != self.origin {
                break;
            }
            items.insert(key.to_owned(), value.value().to_owned());
        }
        Ok(items)
    }

    pub fn clear(&self) -> Result<(), StoreError> {
        let change = self.store.change()?;
        self.delete_items(&mut change.open_table(ITEMS)?)?;
        Ok(self.store.commit(change)?)
    }

    /// Deletes everything, also what is known about the file of an earlier version.
    pub fn delete_all(&self) -> Result<(), StoreError> {
        let change = self.store.change()?;
        self.delete_items(&mut change.open_table(ITEMS)?)?;
        earlier::forget(&change, &self.origin)?;
        Ok(self.store.commit_now(change)?)
    }

    pub fn delete(&self, key: &str) -> Result<(), StoreError> {
        let change = self.store.change()?;
        change.open_table(ITEMS)?.remove((&*self.origin, key))?;
        Ok(self.store.commit(change)?)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        let change = self.store.change()?;
        change
            .open_table(ITEMS)?
            .insert((&*self.origin, key), value)?;
        Ok(self.store.commit(change)?)
    }
}
