//! Reads what an extension has in `localStorage` in Chrome or Brave. All sites share one database,
//! of LevelDB in older versions and of SQLite in newer ones.

use std::path::Path;

use sanderling_store::{leveldb, sqlite};

use super::Error;
use super::indexed_db::{Json, decompress, list, text};

/// Pairs of a name and a value, as a JSON list.
pub fn read(profile: &Path, id: &str) -> Result<Vec<Json>, Error> {
    let file = profile.join("LocalStorage");
    if file.is_file() {
        return from_sqlite(&file, id);
    }
    let prefix = format!("_chrome-extension://{id}\0");
    let folder = profile.join("Local Storage").join("leveldb");
    let entries = leveldb::read_below(&folder, prefix.as_bytes())?;
    let entries = entries.iter();
    Ok(entries
        .filter_map(|(key, value)| pair(&key[prefix.len()..], value))
        .collect())
}

fn from_sqlite(file: &Path, id: &str) -> Result<Vec<Json>, Error> {
    let database = sqlite::Database::open(file)?;
    let address = format!("chrome-extension://{id}");
    let mut map = None;
    database
        .table("maps", &["row_id", "storage_key"])?
        .each(|row| {
            let key = row.raw(1)?;
            if key.strip_suffix(b"/").unwrap_or(&key) == address.as_bytes() {
                map = Some(row.integer(0)?);
            }
            Ok(())
        })?;
    let Some(map) = map else {
        return Ok(Vec::new());
    };
    let mut pairs = Vec::new();
    let mut problem = None;
    let columns = ["map_id", "value_compression_type", "key", "value"];
    database.table("map_entries", &columns)?.each(|row| {
        if row.integer(0)? == map {
            match decompress(row.integer(1)?, row.raw(3)?) {
                Ok(value) => pairs.extend(pair(&row.raw(2)?, &value)),
                Err(error) => problem = Some(error),
            }
        }
        Ok(())
    })?;
    match problem {
        Some(problem) => Err(problem),
        None => Ok(pairs),
    }
}

fn pair(key: &[u8], value: &[u8]) -> Option<Json> {
    Some(list(&[string(key)?, string(value)?]))
}

/// The first byte says how the text is written.
fn string(bytes: &[u8]) -> Option<Json> {
    let (kind, bytes) = bytes.split_first()?;
    match kind {
        0 => Some(text(
            bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]])),
        )),
        1 => Some(text(bytes.iter().map(|byte| u16::from(*byte)))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs() {
        let pair = pair(b"\x01caf\xe9", b"\0W[\"\0").unwrap();
        assert_eq!(pair, r#"["café","字\""]"#);
        assert_eq!(string(b""), None);
        assert_eq!(string(b"\x02a"), None);
    }
}
