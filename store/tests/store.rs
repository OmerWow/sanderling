//! Checks what `Store` adds to redb.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use sanderling_store::redb::{ReadableTable, ReadableTableMetadata, TableDefinition};
use sanderling_store::{Store, earlier};

const TABLE: TableDefinition<u64, &str> = TableDefinition::new("table");
const CACHE: usize = 1 << 20;
const FILE: &str = "SANDERLING_TEST_FILE";

fn folder(name: &str) -> PathBuf {
    let name = format!("sanderling-store-{name}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn add(store: &Arc<Store>, number: u64) {
    let change = store.change().unwrap();
    change
        .open_table(TABLE)
        .unwrap()
        .insert(number, "text")
        .unwrap();
    store.commit(change).unwrap();
}

fn count(store: &Store) -> u64 {
    let read = store.read().unwrap();
    read.open_table(TABLE).unwrap().len().unwrap()
}

#[test]
fn one_file_for_all() {
    let folder = folder("one");
    let path = folder.join("a.redb");
    let one = Store::open(&path, CACHE).unwrap();
    let other = Store::open(&path, CACHE).unwrap();
    add(&one, 1);
    assert_eq!(count(&other), 1);
    // A change that nobody commits is undone.
    drop(other.change().unwrap());
    drop((one, other));
    let again = Store::open(&path, CACHE).unwrap();
    assert_eq!(count(&again), 1);
    // The file can be deleted while someone still has it, also on Windows.
    let last = again.clone();
    again.close();
    std::fs::remove_file(&path).unwrap();
    assert!(last.read().is_err());
    add(&Store::open(&path, CACHE).unwrap(), 2);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The process ends without closing anything, as after a crash.
#[test]
fn survives_a_crash() {
    if let Ok(path) = std::env::var(FILE) {
        let store = Store::open(path.as_ref(), CACHE).unwrap();
        for number in 0..100 {
            add(&store, number);
        }
        std::thread::sleep(Duration::from_secs(2));
        std::mem::forget(store.change().unwrap());
        std::process::abort();
    }
    let folder = folder("crash");
    let path = folder.join("a.redb");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["survives_a_crash", "--exact"])
        .env(FILE, &path)
        .status()
        .unwrap();
    assert!(!status.success());
    assert_eq!(count(&Store::open(&path, CACHE).unwrap()), 100);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_damaged_file_is_put_aside() {
    let folder = folder("damaged");
    let path = folder.join("a.redb");
    std::fs::write(&path, "not a database, but long enough ".repeat(500)).unwrap();
    let store = Store::open(&path, CACHE).unwrap();
    add(&store, 1);
    assert!(folder.join("a.damaged.redb").is_file());
    store.close();
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn old_files_are_carried_over_once() {
    let folder = folder("earlier");
    let old = folder.join("old.sqlite");
    let store = Store::in_memory().unwrap();
    let is_due = || earlier::is_due(&store, "old", &old).unwrap();
    assert!(!is_due());
    std::fs::write(&old, "one").unwrap();
    assert!(is_due());
    let change = store.change().unwrap();
    earlier::note(&change, "old", &old, false).unwrap();
    store.commit(change).unwrap();
    assert!(!is_due());
    // The version before has run again.
    std::fs::write(&old, "one and two").unwrap();
    assert!(is_due());
    assert!(old.is_file());
    earlier::delete(&old);
    assert!(!is_due());
    std::fs::remove_dir_all(&folder).unwrap();
}

const DATA: TableDefinition<u64, &[u8]> = TableDefinition::new("data");

#[test]
fn files_do_not_stay_large() {
    let folder = folder("large");
    let path = folder.join("a.redb");
    let store = Store::open(&path, CACHE).unwrap();
    let value = [7; 6000];
    let add = |start: u64| {
        let change = store.change().unwrap();
        for number in start..start + 1000 {
            let mut table = change.open_table(DATA).unwrap();
            table.insert(number, &value[..]).unwrap();
        }
        store.commit(change).unwrap();
    };
    let is_compact = |count: u64| {
        let size = path.metadata().unwrap().len();
        assert!(size < count * 9000, "{size} bytes for {count} values");
    };
    add(0);
    store.compact();
    is_compact(1000);
    (1..5).for_each(|i| add(i * 1000));
    drop(store);
    is_compact(5000);
    let store = Store::open(&path, CACHE).unwrap();
    let read = store.read().unwrap();
    let table = read.open_table(DATA).unwrap();
    assert_eq!(table.len().unwrap(), 5000);
    assert!(table.get(4999).unwrap().unwrap().value() == value);
    drop((table, read));
    store.close();

    std::fs::remove_dir_all(folder).unwrap();
}
