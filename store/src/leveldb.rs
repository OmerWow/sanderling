//! Reads databases of LevelDB, in which Chrome and Brave keep what sites and extensions have
//! stored. It only reads, also while the other browser has the database open: that one adds to its
//! files or writes new ones, and never changes what is there.
//!
//! A database is a folder. `CURRENT` names the manifest, a log of which tables there are. Tables
//! are sorted files (`.ldb`), and the newest changes are in a log (`.log`). Each change has a number,
//! and the highest one of a key counts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::Duration;

use crate::snappy;

/// Of the files, in bytes. They are read whole.
const LARGEST: u64 = 2 << 30;
/// How often to start again because the other browser has deleted a file in the meantime.
const TRIES: usize = 5;

const LOG_BLOCK: usize = 32 << 10;
const LOG_HEADER: usize = 7;
const FOOTER: usize = 48;
const MAGIC: [u8; 8] = 0xdb47_7524_8b80_fb57_u64.to_le_bytes();
/// Of the number and the kind of change after each key in a table.
const TAIL: usize = 8;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Damaged(&'static str),
    TooLarge,
}

impl std::error::Error for Error {}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::Damaged(what) => write!(formatter, "the database is damaged: {what}"),
            Self::TooLarge => formatter.write_str("the database is too large"),
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

type Result<T> = std::result::Result<T, Error>;

pub type Entries = BTreeMap<Vec<u8>, Vec<u8>>;

/// For each key the number of its last change, and the value unless it was deleted.
type Changes = BTreeMap<Vec<u8>, (u64, Option<Vec<u8>>)>;

/// Everything in the database. The order of the result is that of the bytes, also if the database
/// has another one. No folder is an empty database.
pub fn read(folder: &Path) -> Result<Entries> {
    read_below(folder, b"")
}

/// Everything whose key starts with `prefix`. That is only faster than `read` if there is one, and
/// then the database must have its keys in the order of their bytes, which is the usual one.
pub fn read_below(folder: &Path, prefix: &[u8]) -> Result<Entries> {
    let mut tries = 0;
    loop {
        match try_read(folder, prefix) {
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                if !folder.join("CURRENT").exists() && tries == 0 {
                    return Ok(Entries::new());
                }
                tries += 1;
                if tries == TRIES {
                    return Err(error.into());
                }
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

fn try_read(folder: &Path, prefix: &[u8]) -> Result<Entries> {
    let current = fs::read_to_string(folder.join("CURRENT"))?;
    let name = current.trim_end();
    let is_name = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
    if name.is_empty() || !name.bytes().all(is_name) {
        return Err(Error::Damaged("CURRENT names no file"));
    }
    let version = Version::read(&fs::read(folder.join(name))?)?;

    let mut size = 0;
    let mut open = |path: &Path| -> Result<Vec<u8>> {
        size += path.metadata()?.len();
        if size > LARGEST {
            return Err(Error::TooLarge);
        }
        Ok(fs::read(path)?)
    };
    let mut changes = Changes::new();
    for number in &version.tables {
        let bytes = match open(&folder.join(format!("{number:06}.ldb"))) {
            // What they were called long ago.
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                open(&folder.join(format!("{number:06}.sst")))?
            }
            bytes => bytes?,
        };
        read_table(&bytes, prefix, &mut changes)?;
    }
    let mut logs = BTreeSet::new();
    for entry in folder.read_dir()? {
        let name = entry?.file_name();
        let number = name.to_str().and_then(|name| name.strip_suffix(".log"));
        if let Some(number) = number.and_then(|number| number.parse::<u64>().ok())
            && (number >= version.log || number == version.earlier_log)
        {
            logs.insert(number);
        }
    }
    for number in logs {
        let bytes = open(&folder.join(format!("{number:06}.log")))?;
        for batch in records(&bytes) {
            read_batch(&batch, prefix, &mut changes)?;
        }
    }
    Ok(changes
        .into_iter()
        .filter_map(|(key, (_, value))| Some((key, value?)))
        .collect())
}

fn change(changes: &mut Changes, prefix: &[u8], key: &[u8], number: u64, value: Option<&[u8]>) {
    if !key.starts_with(prefix) {
        return;
    }
    match changes.get_mut(key) {
        Some(known) if known.0 > number => {}
        Some(known) => *known = (number, value.map(<[u8]>::to_vec)),
        None => {
            changes.insert(key.to_vec(), (number, value.map(<[u8]>::to_vec)));
        }
    }
}

/// Bytes from the start of something.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        let too_short = Error::Damaged("something ends too early");
        let (taken, rest) = self.0.split_at_checked(length).ok_or(too_short)?;
        self.0 = rest;
        Ok(taken)
    }

    fn varint(&mut self) -> Result<u64> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            number |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(number);
            }
        }
        Err(Error::Damaged("a number does not end"))
    }

    fn length(&mut self) -> Result<usize> {
        usize::try_from(self.varint()?).map_err(|_| Error::Damaged("a length is too large"))
    }

    fn bytes(&mut self) -> Result<&'a [u8]> {
        let length = self.length()?;
        self.take(length)
    }
}

/// Which files count.
#[derive(Default)]
struct Version {
    tables: BTreeSet<u64>,
    /// Logs from this one on.
    log: u64,
    earlier_log: u64,
}

impl Version {
    fn read(manifest: &[u8]) -> Result<Self> {
        let mut version = Self::default();
        let mut is_empty = true;
        for record in records(manifest) {
            is_empty = false;
            let mut fields = Fields(&record);
            while !fields.0.is_empty() {
                match fields.varint()? {
                    // The name of the order.
                    1 => _ = fields.bytes()?,
                    2 => version.log = fields.varint()?,
                    3 | 4 => _ = fields.varint()?,
                    5 => {
                        fields.varint()?;
                        fields.bytes()?;
                    }
                    6 => {
                        fields.varint()?;
                        version.tables.remove(&fields.varint()?);
                    }
                    7 => {
                        fields.varint()?;
                        version.tables.insert(fields.varint()?);
                        fields.varint()?;
                        fields.bytes()?;
                        fields.bytes()?;
                    }
                    9 => version.earlier_log = fields.varint()?,
                    _ => return Err(Error::Damaged("the list of files has an unknown entry")),
                }
            }
        }
        if is_empty {
            return Err(Error::Damaged("there is no list of files"));
        }
        Ok(version)
    }
}

/// The records of a log up to the first that is not whole. That one was cut off when the other
/// browser ended, or is being written now.
fn records(log: &[u8]) -> Vec<Vec<u8>> {
    let mut records = Vec::new();
    let mut parts: Option<Vec<u8>> = None;
    for block in log.chunks(LOG_BLOCK) {
        let mut rest = block;
        while rest.len() >= LOG_HEADER {
            let (header, after) = rest.split_at(LOG_HEADER);
            let checksum = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
            let length = usize::from(u16::from_le_bytes([header[4], header[5]]));
            let kind = header[6];
            // Space that was set aside and never used.
            if kind == 0 && length == 0 {
                break;
            }
            let Some((content, after)) = after.split_at_checked(length) else {
                return records;
            };
            if masked_crc(&[&[kind], content]) != checksum {
                return records;
            }
            rest = after;
            match (kind, &mut parts) {
                (1, _) => {
                    parts = None;
                    records.push(content.to_vec());
                }
                (2, _) => parts = Some(content.to_vec()),
                (3, Some(parts)) => parts.extend_from_slice(content),
                (4, Some(whole)) => {
                    whole.extend_from_slice(content);
                    records.extend(parts.take());
                }
                _ => return records,
            }
        }
    }
    records
}

fn read_batch(batch: &[u8], prefix: &[u8], changes: &mut Changes) -> Result<()> {
    let mut fields = Fields(batch);
    let first = fields.take(8)?;
    let first = u64::from_le_bytes(first.try_into().unwrap_or_default());
    let count = fields.take(4)?;
    let count = u32::from_le_bytes(count.try_into().unwrap_or_default());
    for index in 0..u64::from(count) {
        let is_value = fields.take(1)?[0] == 1;
        let key = fields.bytes()?;
        let value = is_value.then(|| fields.bytes()).transpose()?;
        change(changes, prefix, key, first.wrapping_add(index), value);
    }
    Ok(())
}

fn read_table(table: &[u8], prefix: &[u8], changes: &mut Changes) -> Result<()> {
    let start = table.len().checked_sub(FOOTER);
    let footer = start.map(|start| &table[start..]);
    let footer = footer.filter(|footer| footer.ends_with(&MAGIC));
    let footer = footer.ok_or(Error::Damaged("a table has no end"))?;
    let mut fields = Fields(footer);
    // Where the list of filters is.
    fields.varint()?;
    fields.varint()?;
    let index = block(table, &mut fields)?;
    let mut blocks = Vec::new();
    let mut is_past = false;
    each_entry(&index, |last, place| {
        // `last` is not before the last key of the block, and before the first one of the next.
        let last = &last[..last.len().saturating_sub(TAIL)];
        if !is_past && (prefix.is_empty() || last >= prefix) {
            blocks.push(place.to_vec());
            is_past = !prefix.is_empty() && !last.starts_with(prefix);
        }
        Ok(())
    })?;
    for place in blocks {
        let content = block(table, &mut Fields(&place))?;
        each_entry(&content, |key, value| {
            let end = key.len().checked_sub(TAIL);
            let end = end.ok_or(Error::Damaged("a key is too short"))?;
            let (key, tail) = key.split_at(end);
            let tail = u64::from_le_bytes(tail.try_into().unwrap_or_default());
            let value = (tail & 0xff == 1).then_some(value);
            change(changes, prefix, key, tail >> 8, value);
            Ok(())
        })?;
    }
    Ok(())
}

/// Reads the block whose place is next in `fields`.
fn block(table: &[u8], fields: &mut Fields) -> Result<Vec<u8>> {
    let (start, length) = (fields.length()?, fields.length()?);
    let mut rest = Fields(table);
    rest.take(start)?;
    let content = rest.take(length)?;
    let kind = rest.take(1)?;
    let checksum = rest.take(4)?;
    let checksum = u32::from_le_bytes(checksum.try_into().unwrap_or_default());
    if masked_crc(&[content, kind]) != checksum {
        return Err(Error::Damaged("a block has changed"));
    }
    match kind[0] {
        0 => Ok(content.to_vec()),
        1 => snappy::unpack(content).ok_or(Error::Damaged("a block cannot be unpacked")),
        _ => Err(Error::Damaged("a block is packed in an unknown way")),
    }
}

fn each_entry(block: &[u8], mut read: impl FnMut(&[u8], &[u8]) -> Result<()>) -> Result<()> {
    let damaged = Error::Damaged("a block has no end");
    let (rest, count) = block.split_last_chunk::<4>().ok_or(damaged)?;
    // Places to start from when looking for one key.
    let starts = (u32::from_le_bytes(*count) as usize).saturating_mul(4);
    let end = rest.len().checked_sub(starts);
    let end = end.ok_or(Error::Damaged("a block has no end"))?;
    let mut fields = Fields(&rest[..end]);
    let mut key = Vec::new();
    while !fields.0.is_empty() {
        let same = fields.length()?;
        let new = fields.length()?;
        let length = fields.length()?;
        if same > key.len() {
            return Err(Error::Damaged("a key has no start"));
        }
        key.truncate(same);
        key.extend_from_slice(fields.take(new)?);
        read(&key, fields.take(length)?)?;
    }
    Ok(())
}

const CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                value >> 1 ^ 0x82f6_3b78
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

/// CRC-32C, changed as LevelDB does.
fn masked_crc(parts: &[&[u8]]) -> u32 {
    let mut value = !0_u32;
    for byte in parts.iter().copied().flatten() {
        value = CRC[usize::from(value as u8 ^ byte)] ^ value >> 8;
    }
    (!value).rotate_right(15).wrapping_add(0xa282_ead8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut number: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        while number > 0x7f {
            bytes.push(number as u8 | 0x80);
            number >>= 7;
        }
        bytes.push(number as u8);
        bytes
    }

    fn with_length(bytes: &[u8]) -> Vec<u8> {
        [&varint(bytes.len()), bytes].concat()
    }

    fn log(records: &[Vec<u8>]) -> Vec<u8> {
        let mut log = Vec::new();
        for record in records {
            let mut rest = &record[..];
            let mut is_first = true;
            loop {
                let mut room = LOG_BLOCK - log.len() % LOG_BLOCK;
                if room < LOG_HEADER {
                    log.resize(log.len() + room, 0);
                    room = LOG_BLOCK;
                }
                let (part, after) = rest.split_at(rest.len().min(room - LOG_HEADER));
                let kind = match (is_first, after.is_empty()) {
                    (true, true) => 1,
                    (true, false) => 2,
                    (false, false) => 3,
                    (false, true) => 4,
                };
                log.extend(masked_crc(&[&[kind], part]).to_le_bytes());
                log.extend((part.len() as u16).to_le_bytes());
                log.push(kind);
                log.extend(part);
                (rest, is_first) = (after, false);
                if rest.is_empty() {
                    break;
                }
            }
        }
        log
    }

    fn batch(number: u64, changes: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
        let mut bytes = number.to_le_bytes().to_vec();
        bytes.extend((changes.len() as u32).to_le_bytes());
        for (key, value) in changes {
            bytes.push(u8::from(value.is_some()));
            bytes.extend(with_length(key.as_bytes()));
            bytes.extend(value.map(with_length).unwrap_or_default());
        }
        bytes
    }

    fn table(blocks: &[&[(&str, u64, Option<&str>)]]) -> Vec<u8> {
        let pack = |entries: &[(Vec<u8>, Vec<u8>)]| {
            let mut bytes = Vec::new();
            for (key, value) in entries {
                bytes.push(0);
                bytes.extend(varint(key.len()));
                bytes.extend(varint(value.len()));
                bytes.extend(key);
                bytes.extend(value);
            }
            bytes.extend([0, 0, 0, 0, 1, 0, 0, 0]);
            bytes
        };
        let mut file = Vec::new();
        let mut add = |block: Vec<u8>| {
            let place = [varint(file.len()), varint(block.len())].concat();
            file.extend(&block);
            file.push(0);
            file.extend(masked_crc(&[&block, &[0]]).to_le_bytes());
            place
        };
        let key = |key: &str, number: u64, is_value: bool| {
            let tail = number << 8 | u64::from(is_value);
            [key.as_bytes(), &tail.to_le_bytes()].concat()
        };
        let mut index = Vec::new();
        for block in blocks {
            let entries: Vec<_> = block
                .iter()
                .map(|(name, number, value)| {
                    let bytes = value.unwrap_or_default().as_bytes().to_vec();
                    (key(name, *number, value.is_some()), bytes)
                })
                .collect();
            let last = entries.last().unwrap().0.clone();
            index.push((last, add(pack(&entries))));
        }
        let index = add(pack(&index));
        let mut footer = [vec![0, 0], index].concat();
        footer.resize(FOOTER - 8, 0);
        file.extend(footer);
        file.extend(MAGIC);
        file
    }

    #[test]
    fn the_last_change_counts() {
        let folder =
            std::env::temp_dir().join(format!("sanderling-leveldb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        assert!(read(&folder).unwrap().is_empty());
        fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, bytes: &[u8]| fs::write(folder.join(name), bytes).unwrap();

        let added = |number: u8| [vec![7, 0, number, 1], vec![0, 0]].concat();
        let manifest = [added(5), added(6), vec![6, 0, 5], vec![2, 8]].concat();
        write("MANIFEST-000002", &log(&[manifest]));
        write("CURRENT", b"MANIFEST-000002\n");
        write("000005.ldb", b"deleted and not looked at");
        let blocks: [&[_]; 2] = [
            &[("a", 1, Some("old")), ("b", 2, Some("kept"))],
            &[
                ("c", 3, Some("gone")),
                ("d1", 4, None),
                ("d2", 5, Some("two")),
            ],
        ];
        write("000006.ldb", &table(&blocks));
        write("000007.log", &log(&[batch(1, &[("not", Some(b"used"))])]));
        let long = vec![7; 100_000];
        let mut newest = log(&[
            batch(6, &[("a", Some(b"new")), ("c", None)]),
            batch(8, &[("e", Some(&long)), ("d3", Some(b""))]),
        ]);
        let whole = newest.len();
        newest.extend(log(&[batch(10, &[("a", Some(b"half"))])]));
        write("000008.log", &newest[..whole + 12]);

        let entries = read(&folder).unwrap();
        let expected: [(&str, &[u8]); 5] = [
            ("a", b"new"),
            ("b", b"kept"),
            ("d2", b"two"),
            ("d3", b""),
            ("e", &long),
        ];
        let expected = expected.map(|(key, value)| (key.into(), value.to_vec()));
        assert!(entries == Entries::from(expected));
        let keys: Vec<_> = read_below(&folder, b"d").unwrap().into_keys().collect();
        assert_eq!(keys, [b"d2", b"d3"]);

        let mut changed = table(&blocks);
        changed[10] ^= 1;
        write("000006.ldb", &changed);
        assert!(matches!(read(&folder), Err(Error::Damaged(_))));
        fs::remove_file(folder.join("000006.ldb")).unwrap();
        assert!(matches!(read(&folder), Err(Error::Io(_))));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn checksums() {
        // From LevelDB's own tests.
        let unmasked = |bytes: &[u8]| {
            masked_crc(&[bytes])
                .wrapping_sub(0xa282_ead8)
                .rotate_left(15)
        };
        assert_eq!(unmasked(&[0; 32]), 0x8a91_36aa);
        assert_eq!(unmasked(&[0xff; 32]), 0x62a8_ab43);
    }
}
