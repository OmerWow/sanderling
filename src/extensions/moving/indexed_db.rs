//! Reads the IndexedDB databases that an extension has in Chrome or Brave. There are two formats:
//! LevelDB, with everything of an extension in one database, and SQLite, with a file for each.
//! Chromium is changing from the first to the second.
//!
//! The values stay as V8 has written them. `page.js` turns them back into objects.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::prelude::{BASE64_STANDARD, Engine};
use sanderling_store::leveldb::{self, Entries};
use sanderling_store::snappy;
use sanderling_store::sqlite;
use serde_json::json;

use super::Error;

/// How deep arrays in keys can be. The other browser allows as many.
const DEEPEST: usize = 100;
/// Of one packed value, unpacked.
const LARGEST_VALUE: u64 = 1 << 30;

/// Texts are JSON already, because they can have halves of characters, which a `String` cannot.
pub type Json = String;

pub struct Database {
    pub name: Json,
    pub version: i64,
    pub stores: Vec<Store>,
}

#[derive(Default)]
pub struct Store {
    pub name: Json,
    pub key_path: Json,
    pub counts: bool,
    /// The key that the next record gets if the store counts.
    pub next_key: i64,
    pub indexes: Vec<Index>,
    pub records: Vec<Record>,
}

#[derive(Default)]
pub struct Index {
    pub name: Json,
    pub key_path: Json,
    pub is_unique: bool,
    pub has_many: bool,
}

pub struct Record {
    pub key: Json,
    /// As V8 writes it.
    pub value: Vec<u8>,
    /// In the order that the value counts them.
    pub blobs: Vec<Blob>,
}

#[derive(Clone)]
pub struct Blob {
    /// As a MIME type.
    pub kind: Json,
    /// The name and the time of a file, in milliseconds since 1970.
    pub file: Option<(Json, f64)>,
    pub content: Content,
}

#[derive(Clone)]
pub enum Content {
    File(PathBuf),
    Bytes(Vec<u8>),
    /// Something that only the other browser can open, such as a handle for a file of the user's.
    Nothing,
}

impl Store {
    /// With `null` for the key paths that are not there.
    fn whole(mut self) -> Self {
        let paths = self.indexes.iter_mut().map(|index| &mut index.key_path);
        for path in paths.chain([&mut self.key_path]) {
            if path.is_empty() {
                *path = "null".into();
            }
        }
        self.indexes.retain(|index| !index.name.is_empty());
        self
    }
}

/// The folders of an extension, whether they are there or not.
pub fn folders(profile: &Path, id: &str) -> [PathBuf; 3] {
    let below = |end: &str| {
        profile
            .join("IndexedDB")
            .join(format!("chrome-extension_{id}_0{end}"))
    };
    [
        below(".indexeddb.leveldb"),
        below(".indexeddb.blob"),
        below(""),
    ]
}

pub fn read(profile: &Path, id: &str) -> Result<Vec<Database>, Error> {
    let [leveldb, blobs, sqlite] = folders(profile, id);
    let mut databases = from_leveldb(&leveldb::read(&leveldb)?, &blobs)?;
    let files = match sqlite.read_dir() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(databases),
        files => files?,
    };
    for file in files {
        let path = file?.path();
        // The others belong to a database, such as its log.
        let name = path.file_name().and_then(|name| name.to_str());
        let is_database = name.is_some_and(|name| {
            name == "0" || (name.len() == 52 && name.bytes().all(|b| b.is_ascii_alphanumeric()))
        });
        if is_database && path.is_file() {
            let database = from_sqlite(&path)?;
            // While the other browser changes over, a database can be there twice.
            databases.retain(|other| other.name != database.name);
            databases.push(database);
        }
    }
    // One without a version was only about to be made.
    databases.retain(|database| database.version > 0);
    Ok(databases)
}

fn damaged(what: &str) -> Error {
    Error::Damaged(format!("the database is damaged: {what}"))
}

pub fn text(units: impl IntoIterator<Item = u16>) -> Json {
    let mut json = String::from("\"");
    for unit in char::decode_utf16(units) {
        match unit {
            Ok(c @ ('"' | '\\')) => json.extend(['\\', c]),
            Ok(c) if c < ' ' => json += &format!("\\u{:04x}", u32::from(c)),
            Ok(c) => json.push(c),
            Err(half) => json += &format!("\\u{:04x}", half.unpaired_surrogate()),
        }
    }
    json.push('"');
    json
}

pub fn list(items: &[Json]) -> Json {
    format!("[{}]", items.join(","))
}

fn number(kind: &str, number: f64) -> Json {
    // JSON has no infinite numbers.
    if number.is_finite() {
        json!({ kind: number }).to_string()
    } else {
        json!({ kind: if number > 0.0 { "Infinity" } else { "-Infinity" } }).to_string()
    }
}

fn binary(bytes: &[u8]) -> Json {
    json!({ "b": BASE64_STANDARD.encode(bytes) }).to_string()
}

fn wide(bytes: &[u8], join: fn([u8; 2]) -> u16) -> impl Iterator<Item = u16> {
    bytes
        .chunks_exact(2)
        .map(move |pair| join([pair[0], pair[1]]))
}

/// Takes apart what is before the value itself, which can be packed or in a blob.
fn unpack(mut value: Vec<u8>, blobs: &mut Vec<Blob>) -> Result<Vec<u8>, Error> {
    const IN_BLOB: &[u8] = &[0xff, 0x11, 1];
    const PACKED: &[u8] = &[0xff, 0x11, 2];
    if value.starts_with(IN_BLOB) {
        // It is always the last one.
        let blob = blobs.pop().ok_or_else(|| damaged("a value is missing"))?;
        value = match blob.content {
            Content::File(path) => fs::read(path)?,
            Content::Bytes(bytes) => bytes,
            Content::Nothing => return Err(damaged("a value is missing")),
        };
    }
    if let Some(packed) = value.strip_prefix(PACKED) {
        value = snappy::unpack(packed).ok_or_else(|| damaged("a value cannot be unpacked"))?;
    }
    Ok(value)
}

/// Bytes from the start of something in LevelDB.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let taken = self.0.split_at_checked(length);
        let (taken, rest) = taken.ok_or_else(|| damaged("something ends too early"))?;
        self.0 = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    /// With the lowest byte first.
    fn integer(&mut self, length: usize) -> Result<u64, Error> {
        let bytes = self.take(length)?.iter().rev();
        Ok(bytes.fold(0, |number, byte| number << 8 | u64::from(*byte)))
    }

    fn varint(&mut self) -> Result<u64, Error> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            number |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(number);
            }
        }
        Err(damaged("a number does not end"))
    }

    fn length(&mut self) -> Result<usize, Error> {
        usize::try_from(self.varint()?).map_err(|_| damaged("a length is too large"))
    }

    fn text(&mut self) -> Result<Json, Error> {
        let length = self.length()?.saturating_mul(2);
        Ok(text(wide(self.take(length)?, u16::from_be_bytes)))
    }

    fn double(&mut self) -> Result<f64, Error> {
        Ok(f64::from_bits(self.integer(8)?))
    }

    fn key(&mut self, depth: usize) -> Result<Json, Error> {
        Ok(match self.byte()? {
            1 => format!(r#"{{"s":{}}}"#, self.text()?),
            2 => number("d", self.double()?),
            3 => number("n", self.double()?),
            4 if depth < DEEPEST => {
                let mut items = Vec::new();
                for _ in 0..self.length()? {
                    items.push(self.key(depth + 1)?);
                }
                format!(r#"{{"a":{}}}"#, list(&items))
            }
            6 => {
                let length = self.length()?;
                binary(self.take(length)?)
            }
            _ => return Err(damaged("a key has an unknown kind")),
        })
    }

    fn key_path(&mut self) -> Result<Json, Error> {
        // Long ago it was only the text.
        let Some(rest) = self.0.strip_prefix(&[0, 0]) else {
            return Ok(text(wide(self.0, u16::from_be_bytes)));
        };
        self.0 = rest;
        Ok(match self.byte()? {
            0 => "null".into(),
            1 => self.text()?,
            2 => {
                let mut items = Vec::new();
                for _ in 0..self.length()? {
                    items.push(self.text()?);
                }
                list(&items)
            }
            _ => return Err(damaged("a key path has an unknown kind")),
        })
    }

    fn blobs(&mut self, folder: &Path) -> Result<Vec<Blob>, Error> {
        let mut blobs = Vec::new();
        while !self.0.is_empty() {
            let kind = self.byte()?;
            if kind == 2 {
                let length = self.length()?;
                self.take(length)?;
                blobs.push(Blob {
                    kind: "\"\"".into(),
                    file: None,
                    content: Content::Nothing,
                });
                continue;
            }
            let id = self.varint()?;
            let path = folder.join(format!("{:02x}", id >> 8 & 0xff));
            let mime = self.text()?;
            // The size.
            self.varint()?;
            let file = match kind {
                0 => None,
                1 => Some((self.text()?, milliseconds(self.varint()? as i64))),
                _ => return Err(damaged("a blob has an unknown kind")),
            };
            blobs.push(Blob {
                kind: mime,
                file,
                content: Content::File(path.join(format!("{id:x}"))),
            });
        }
        Ok(blobs)
    }
}

/// From microseconds since 1601.
fn milliseconds(time: i64) -> f64 {
    const FROM_1601_TO_1970: f64 = 11_644_473_600_000.0;
    (time as f64 / 1000.0).trunc() - FROM_1601_TO_1970
}

/// Numbers in the values of the lists have as many bytes as they need.
fn whole(bytes: &[u8]) -> Result<i64, Error> {
    Ok(Fields(bytes).integer(bytes.len().min(8))? as i64)
}

/// The database, the store and the index that a key is about, and the rest of it.
fn place(key: &[u8]) -> Result<([u64; 3], &[u8]), Error> {
    let mut fields = Fields(key);
    let lengths = fields.byte()?;
    let place = [
        fields.integer(usize::from(lengths >> 5) + 1)?,
        fields.integer(usize::from(lengths >> 2 & 7) + 1)?,
        fields.integer(usize::from(lengths & 3) + 1)?,
    ];
    Ok((place, fields.0))
}

fn from_leveldb(entries: &Entries, blobs: &Path) -> Result<Vec<Database>, Error> {
    /// The kinds of indexes that every store has.
    const RECORDS: u64 = 1;
    const BLOBS: u64 = 3;

    #[derive(Default)]
    struct Parts {
        name: Option<Json>,
        version: i64,
        stores: BTreeMap<u64, Store>,
        indexes: BTreeMap<(u64, u64), Index>,
    }

    let mut databases: BTreeMap<u64, Parts> = BTreeMap::new();
    let mut records = Vec::new();
    let mut blobs_of: HashMap<(u64, u64, &[u8]), &[u8]> = HashMap::new();
    for (key, value) in entries {
        // The first few are about LevelDB itself.
        let (place, rest) = place(key)?;
        let mut rest = Fields(rest);
        match place {
            [0, 0, 0] => {
                if rest.byte()? == 201 {
                    // The site.
                    rest.text()?;
                    let id = whole(value)? as u64;
                    databases.entry(id).or_default().name = Some(rest.text()?);
                }
            }
            [database, 0, 0] => {
                let parts = databases.entry(database).or_default();
                match rest.byte()? {
                    4 => parts.version = Fields(value).varint()? as i64,
                    50 => {
                        let store = parts.stores.entry(rest.varint()?).or_default();
                        match rest.byte()? {
                            0 => store.name = text(wide(value, u16::from_be_bytes)),
                            1 => store.key_path = Fields(value).key_path()?,
                            2 => store.counts = whole(value)? != 0,
                            7 => store.next_key = whole(value)?,
                            _ => {}
                        }
                    }
                    100 => {
                        let id = (rest.varint()?, rest.varint()?);
                        let index = parts.indexes.entry(id).or_default();
                        match rest.byte()? {
                            0 => index.name = text(wide(value, u16::from_be_bytes)),
                            1 => index.is_unique = whole(value)? != 0,
                            2 => index.key_path = Fields(value).key_path()?,
                            3 => index.has_many = whole(value)? != 0,
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            [database, store, RECORDS] => records.push((database, store, rest.0, value)),
            [database, store, BLOBS] => {
                blobs_of.insert((database, store, rest.0), value);
            }
            _ => {}
        }
    }
    for (database, store, key, value) in records {
        // What is left of deleted ones goes later.
        let parts = databases.get_mut(&database);
        let Some(parts) = parts.and_then(|parts| parts.stores.get_mut(&store)) else {
            continue;
        };
        let mut blobs = match blobs_of.get(&(database, store, key)) {
            Some(list) => Fields(list).blobs(&blobs.join(format!("{database:x}")))?,
            None => Vec::new(),
        };
        let mut value = Fields(value);
        // The version of the record.
        value.varint()?;
        parts.records.push(Record {
            key: Fields(key).key(0)?,
            value: unpack(value.0.to_vec(), &mut blobs)?,
            blobs,
        });
    }
    let mut found = Vec::new();
    for mut parts in databases.into_values() {
        let Some(name) = parts.name else { continue };
        for ((store, _), index) in parts.indexes {
            if let Some(store) = parts.stores.get_mut(&store) {
                store.indexes.push(index);
            }
        }
        // One without a name is being deleted.
        let stores = parts.stores.into_values();
        found.push(Database {
            name,
            version: parts.version,
            stores: stores
                .filter(|store| !store.name.is_empty())
                .map(Store::whole)
                .collect(),
        });
    }
    Ok(found)
}

fn from_sqlite(path: &Path) -> Result<Database, Error> {
    let file = sqlite::Database::open(path)?;
    let mut database = Database {
        name: text([]),
        version: 0,
        stores: Vec::new(),
    };
    // The first version of the format has a table for this, and the second one a list.
    match file.table("indexed_db_metadata", &["name", "version"]) {
        Ok(table) => table.each(|row| {
            database.name = text(wide(&row.raw(0)?, u16::from_le_bytes));
            database.version = row.integer(1)?;
            Ok(())
        })?,
        Err(sqlite::Error::Missing(_)) => {}
        Err(error) => return Err(error.into()),
    }
    file.table("meta", &["key", "value"])?.each(|row| {
        match row.text(0)?.as_str() {
            "idb_name" => database.name = text(wide(&row.raw(1)?, u16::from_le_bytes)),
            "idb_version" => database.version = row.integer(1)?,
            _ => {}
        }
        Ok(())
    })?;

    let key_path = |row: &sqlite::Row, column: usize| -> sqlite::Result<Json> {
        if row.value(column)? == sqlite::Value::Null {
            return Ok("null".into());
        }
        let units: Vec<_> = wide(&row.raw(column)?, u16::from_le_bytes).collect();
        let parts: Vec<_> = units.split(|unit| *unit == u16::from(b' ')).collect();
        Ok(match parts.as_slice() {
            [one] => text(one.iter().copied()),
            many => {
                let many = many.iter().map(|part| text(part.iter().copied()));
                list(&many.collect::<Vec<_>>())
            }
        })
    };
    let mut stores: BTreeMap<i64, Store> = BTreeMap::new();
    let columns = [
        "id",
        "name",
        "key_path",
        "auto_increment",
        "key_generator_current_number",
    ];
    file.table("object_stores", &columns)?.each(|row| {
        let store = Store {
            name: text(wide(&row.raw(1)?, u16::from_le_bytes)),
            key_path: key_path(row, 2)?,
            counts: row.integer(3)? != 0,
            next_key: row.integer(4)?,
            ..Store::default()
        };
        stores.insert(row.integer(0)?, store);
        Ok(())
    })?;
    let columns = [
        "object_store_id",
        "name",
        "key_path",
        "is_unique",
        "multi_entry",
    ];
    file.table("indexes", &columns)?.each(|row| {
        let index = Index {
            name: text(wide(&row.raw(1)?, u16::from_le_bytes)),
            key_path: key_path(row, 2)?,
            is_unique: row.integer(3)? != 0,
            has_many: row.integer(4)? != 0,
        };
        if let Some(store) = stores.get_mut(&row.integer(0)?) {
            store.indexes.push(index);
        }
        Ok(())
    })?;

    let mut chunks: BTreeMap<(i64, i64), Vec<u8>> = BTreeMap::new();
    let columns = ["blob_row_id", "chunk_index", "bytes"];
    file.table("overflow_blob_chunks", &columns)?.each(|row| {
        chunks.insert((row.integer(0)?, row.integer(1)?), row.blob(2)?);
        Ok(())
    })?;
    let mut blobs: HashMap<i64, Blob> = HashMap::new();
    let columns = [
        "row_id",
        "object_type",
        "mime_type",
        "file_name",
        "last_modified",
        "bytes",
    ];
    // Next to the database, with a name that ends before any dot.
    let outside = PathBuf::from(format!("{}_", path.display()));
    file.table("blobs", &columns)?.each(|row| {
        let id = row.integer(0)?;
        let kind = row.integer(1)?;
        let content = if kind == 2 {
            Content::Nothing
        } else if row.value(5)? == sqlite::Value::Null {
            Content::File(outside.join(format!("{id:x}")))
        } else {
            let mut bytes = row.blob(5)?;
            for (_, chunk) in chunks.range((id, 0)..=(id, i64::MAX)) {
                bytes.extend_from_slice(chunk);
            }
            Content::Bytes(bytes)
        };
        let blob = Blob {
            kind: text(row.text(2)?.encode_utf16()),
            file: (kind == 1)
                .then(|| -> sqlite::Result<_> {
                    let name = text(row.text(3)?.encode_utf16());
                    Ok((name, milliseconds(row.integer(4)?)))
                })
                .transpose()?,
            content,
        };
        blobs.insert(id, blob);
        Ok(())
    })?;
    let mut blobs_of: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let columns = ["record_row_id", "blob_row_id"];
    file.table("blob_references", &columns)?.each(|row| {
        blobs_of
            .entry(row.integer(0)?)
            .or_default()
            .push(row.integer(1)?);
        Ok(())
    })?;

    let mut problem = None;
    let columns = [
        "row_id",
        "object_store_id",
        "compression_type",
        "key",
        "value",
    ];
    file.table("records", &columns)?.each(|row| {
        let Some(store) = stores.get_mut(&row.integer(1)?) else {
            return Ok(());
        };
        let mut ids = blobs_of.remove(&row.integer(0)?).unwrap_or_default();
        ids.sort_unstable();
        let mut blobs: Vec<_> = ids.iter().filter_map(|id| blobs.get(id).cloned()).collect();
        let record = decompress(row.integer(2)?, row.blob(4)?)
            .and_then(|value| unpack(value, &mut blobs))
            .and_then(|value| Ok((sortable_key(&row.blob(3)?)?, value)));
        match record {
            Ok((key, value)) => store.records.push(Record { key, value, blobs }),
            Err(error) => problem = Some(error),
        }
        Ok(())
    })?;
    if let Some(problem) = problem {
        return Err(problem);
    }
    database.stores = stores.into_values().collect();
    Ok(database)
}

/// For SQLite, where a column says how a value is packed.
pub fn decompress(kind: i64, value: Vec<u8>) -> Result<Vec<u8>, Error> {
    match kind {
        0 => Ok(value),
        1 => {
            let could_not = |_| damaged("a value cannot be unpacked");
            let decoder = ruzstd::decoding::StreamingDecoder::new(&value[..]);
            let mut unpacked = Vec::new();
            (decoder.map_err(|_| damaged("a value cannot be unpacked"))?)
                .take(LARGEST_VALUE)
                .read_to_end(&mut unpacked)
                .map_err(could_not)?;
            Ok(unpacked)
        }
        2 => snappy::unpack(&value).ok_or_else(|| damaged("a value cannot be unpacked")),
        _ => Err(damaged("a value is packed in an unknown way")),
    }
}

/// Reads a key that is written so that the bytes have the order of the keys.
fn sortable_key(bytes: &[u8]) -> Result<Json, Error> {
    let mut fields = Fields(bytes);
    let kind = fields.byte()?;
    let key = sortable(&mut fields, kind, 0)?;
    if fields.0.is_empty() {
        Ok(key)
    } else {
        Err(damaged("a key goes on"))
    }
}

fn sortable(fields: &mut Fields, kind: u8, depth: usize) -> Result<Json, Error> {
    let double = |fields: &mut Fields| -> Result<f64, Error> {
        let bytes = fields.take(8)?;
        let bits = u64::from_be_bytes(bytes.try_into().unwrap_or_default());
        // The order of negative numbers is turned around.
        let sign = 1 << 63;
        let bits = if bits & sign != 0 { bits ^ sign } else { !bits };
        Ok(f64::from_bits(bits))
    };
    Ok(match kind {
        0x10 => number("n", double(fields)?),
        0x20 => number("d", double(fields)?),
        0x30 => {
            let mut units = Vec::new();
            loop {
                let first = fields.byte()?;
                units.push(match first {
                    0 => break,
                    1..=0x7f => u16::from(first - 1),
                    0xff => u16::from_be_bytes([fields.byte()?, fields.byte()?]),
                    _ => u16::from_be_bytes([first & 0x3f, fields.byte()?]),
                });
            }
            format!(r#"{{"s":{}}}"#, text(units))
        }
        0x40 => {
            // Eight bytes at a time. The number after them is 9 if there are more, and otherwise
            // how many of the last eight count.
            let mut content = Vec::new();
            loop {
                match fields.byte()? {
                    9 => content.extend_from_slice(fields.take(8)?),
                    left @ 0..=8 => {
                        if !content.is_empty() {
                            content.truncate(content.len() - 8 + usize::from(left));
                        }
                        break;
                    }
                    _ => return Err(damaged("a key has an unknown part")),
                }
            }
            binary(&content)
        }
        0x50 if depth < DEEPEST => {
            let mut items = Vec::new();
            loop {
                match fields.byte()? {
                    0 => break,
                    kind => items.push(sortable(fields, kind, depth + 1)?),
                }
            }
            format!(r#"{{"a":{}}}"#, list(&items))
        }
        _ => return Err(damaged("a key has an unknown kind")),
    })
}

impl Database {
    /// As JSON for `page.js`, without the records. `files` has the names of those with the records,
    /// for each store.
    pub fn describe(&self, files: &[Vec<String>]) -> Json {
        let stores = self.stores.iter().zip(files).map(|(store, files)| {
            let indexes = store.indexes.iter().map(|index| {
                format!(
                    r#"{{"name":{},"keyPath":{},"unique":{},"multiEntry":{}}}"#,
                    index.name, index.key_path, index.is_unique, index.has_many
                )
            });
            format!(
                r#"{{"name":{},"keyPath":{},"autoIncrement":{},"nextKey":{},"indexes":{},"files":{}}}"#,
                store.name,
                store.key_path,
                store.counts,
                store.next_key,
                list(&indexes.collect::<Vec<_>>()),
                json!(files)
            )
        });
        let stores = list(&stores.collect::<Vec<_>>());
        format!(
            r#"{{"name":{},"version":{},"stores":{stores}}}"#,
            self.name, self.version
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(text("a\"\\\n字😀".encode_utf16()), r#""a\"\\\u000a字😀""#);
        assert_eq!(text([0x61, 0xd800, 0x62]), r#""a\ud800b""#);
    }

    #[test]
    fn keys() {
        let key = |bytes: &[u8]| Fields(bytes).key(0).ok();
        assert_eq!(key(&[1, 2, 0, 0x61, 0x5b, 0x57]).unwrap(), r#"{"s":"a字"}"#);
        assert_eq!(key(&[6, 2, 0, 255]).unwrap(), r#"{"b":"AP8="}"#);
        let minus_two = [&[3][..], &(-2.5_f64).to_le_bytes()].concat();
        let array = [&[4, 2][..], &minus_two, &[4, 0]].concat();
        assert_eq!(key(&array).unwrap(), r#"{"a":[{"n":-2.5},{"a":[]}]}"#);
        assert_eq!(key(&[1, 9, 0]), None);
        assert_eq!(key(&[4; 1000]), None);
    }

    #[test]
    fn sortable_keys() {
        let key = |bytes: &[u8]| sortable_key(bytes).ok();
        let double = |number: f64| match number.to_bits() {
            bits if number < 0.0 => (!bits).to_be_bytes(),
            bits => (bits | 1 << 63).to_be_bytes(),
        };
        let number = |number: f64| [&[0x10][..], &double(number)].concat();
        assert_eq!(key(&number(1.5)).unwrap(), r#"{"n":1.5}"#);
        assert_eq!(key(&number(-1.5)).unwrap(), r#"{"n":-1.5}"#);
        let infinite = number(f64::NEG_INFINITY);
        assert_eq!(key(&infinite).unwrap(), r#"{"n":"-Infinity"}"#);
        let text = [0x30, 0x62, 0x80, 0xe9, 0xff, 0x5b, 0x57, 0];
        assert_eq!(key(&text).unwrap(), r#"{"s":"aé字"}"#);
        let binary = [0x40, 9, 1, 2, 0, 0, 0, 0, 0, 0, 3];
        assert_eq!(key(&binary).unwrap(), r#"{"b":"AQIA"}"#);
        assert_eq!(key(&[0x40, 0]).unwrap(), r#"{"b":""}"#);
        assert_eq!(
            key(&[0x50, 0x50, 0, 0x30, 0, 0]).unwrap(),
            r#"{"a":[{"a":[]},{"s":""}]}"#
        );
        assert_eq!(key(&[0x50, 0x30, 0]), None);
        assert_eq!(key(&[0x30, 0, 0]), None);
    }
}
