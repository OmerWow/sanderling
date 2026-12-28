//! Reads files that SQLite itself has made. See make.py.

use std::path::{Path, PathBuf};

use sanderling_store::sqlite::{Database, Error, Value, files_of};

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/files")
        .join(name)
}

fn check(path: &Path) {
    let database = Database::open(path).unwrap();
    let columns = ["odd, name", "ID", "name", "amount", "data", "late"];
    let plain = database.table("plain", &columns).unwrap();
    let mut numbers = Vec::new();
    let check = |row: &sanderling_store::sqlite::Row| {
        let number = row.integer(1).unwrap();
        assert_eq!(row.id, number);
        assert_eq!(row.integer(0).unwrap(), -number * 1_000_000_000);
        assert_eq!(row.text(2).unwrap(), format!("näme {number}"));
        assert_eq!(row.real(3).unwrap(), number as f64 / 4.0);
        let data = vec![(number % 251) as u8; number as usize * 7 % 3000];
        assert_eq!(row.size(4), data.len());
        assert_eq!(row.blob(4).unwrap(), data);
        assert_eq!(row.value(5).unwrap(), Value::Null);
        number
    };
    plain
        .each(|row| {
            numbers.push(check(row));
            Ok(())
        })
        .unwrap();
    assert!(
        numbers
            .iter()
            .copied()
            .eq((1..60).filter(|number| *number != 7))
    );
    for number in 0..70 {
        let row = plain.find(number).unwrap();
        assert_eq!(row.is_some(), numbers.contains(&number));
        assert!(row.is_none_or(|row| check(&row) == number));
    }

    let keyed = database.table("KEYED", &["one", "two", "value"]).unwrap();
    let mut keys = Vec::new();
    keyed
        .each(|row| {
            let one = row.integer(0)?;
            assert_eq!(row.text(1)?, format!("key {}", one % 10));
            assert_eq!(row.blob(2)?.len(), (one as usize * 7 % 3000).min(900));
            keys.push((one % 10, one));
            Ok(())
        })
        .unwrap();
    assert_eq!(keys.len(), 59);
    assert!(keys.is_sorted());

    let missing = database.table("plain", &["id", "none"]);
    assert!(matches!(missing, Err(Error::Missing(_))));
    assert!(matches!(
        database.table("none", &[]),
        Err(Error::Missing(_))
    ));
}

#[test]
fn a_log_with_newer_pages() {
    check(&file("wal.sqlite"));
}

#[test]
fn a_change_that_was_cut_short() {
    check(&file("journal.sqlite"));
}

/// Reads all it can. Only the lack of panics and of endless loops counts.
fn read_all(path: &Path) {
    let Ok(database) = Database::open(path) else {
        return;
    };
    for (table, columns) in [
        ("plain", ["id", "name", "amount", "data"]),
        ("keyed", ["one", "two", "value", "value"]),
    ] {
        let Ok(table) = database.table(table, &columns) else {
            continue;
        };
        let _ = table.each(|row| {
            for column in 0..columns.len() {
                let _ = row.value(column);
            }
            Ok(())
        });
        for number in [1, 30, i64::MAX] {
            let _ = table.find(number);
        }
    }
}

#[test]
fn damaged_files() {
    let folder = std::env::temp_dir().join(format!("sanderling-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut state = 1_u64;
    let mut random = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for name in ["wal.sqlite", "journal.sqlite"] {
        let path = folder.join(name);
        let from: Vec<_> = files_of(&file(name))
            .into_iter()
            .zip(files_of(&path))
            .filter_map(|(from, to)| Some((std::fs::read(from).ok()?, to)))
            .collect();
        for round in 0..1500 {
            for (bytes, to) in &from {
                let mut bytes = bytes.clone();
                for _ in 0..random(12) {
                    // Most of what steers the reading is at the start of a page.
                    let mut place = random(bytes.len());
                    if round % 2 == 0 {
                        place = (place & !511) + random(110);
                    }
                    let value = [0, 1, 0x7f, 0x80, 0xff, random(256) as u8][random(6)];
                    if let Some(byte) = bytes.get_mut(place) {
                        *byte = value;
                    }
                }
                if round % 10 == 0 {
                    bytes.truncate(random(bytes.len()));
                }
                std::fs::write(to, bytes).unwrap();
            }
            read_all(&path);
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
