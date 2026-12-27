//! Notes errors that end a part of the engine (panics) in a small file on this computer, so that
//! they can be found later. It is sent nowhere, and says nothing about pages.
//!
//! A page in a process of its own cannot write files. Its process remembers the error, and tells the
//! browser when that ended the page.

use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use chrono::{DateTime, Utc};

/// The name of the file, in Sanderling's data folder.
pub const FILE: &str = "crashes.txt";

/// The file starts again beyond this size, so that a page that fails over and over cannot fill the
/// disk.
const MAX_SIZE: u64 = 64 * 1024;

/// The longest note about a page. Its process may have been taken over, and say anything.
const LONGEST: usize = 300;

/// The file, and the version that notes something in it.
static NOTES: OnceLock<(PathBuf, String)> = OnceLock::new();

thread_local! {
    static LAST: Cell<Option<String>> = const { Cell::new(None) };
}

/// How messages of the standard library start, up to where there may be something from a page.
const KNOWN_MESSAGES: [&str; 9] = [
    "called `Option::unwrap()` on a `None` value",
    "called `Result::unwrap()` on an `Err` value",
    "index out of bounds",
    "range start index",
    "range end index",
    "assertion `left == right` failed",
    "assertion `left != right` failed",
    "RefCell already borrowed",
    "RefCell already mutably borrowed",
];

/// From now on, adds each panic to `file`, with the version of the browser. It is still printed as
/// before.
pub fn note_in(file: PathBuf, version: &str) {
    if NOTES.set((file, version.to_owned())).is_err() {
        return;
    }
    let print = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        print(info);
        note(&describe(info));
    }));
}

fn note(what: &str) {
    if let Some((file, version)) = NOTES.get() {
        // There is nobody to tell when this fails too.
        let _ = add(file, &line(Utc::now(), version, what));
    }
}

/// From now on, remembers the last panic of each thread, for [`last`].
pub fn remember() {
    let print = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        print(info);
        let _ = LAST.try_with(|last| last.set(Some(describe(info))));
    }));
}

/// What is known about the last panic of this thread.
pub fn last() -> Option<String> {
    LAST.try_with(Cell::take).ok().flatten()
}

/// Notes why a page has crashed. Only for pages in processes of their own: the errors of others are
/// noted already.
pub fn note_page(reason: &str) {
    /// All tabs of a process get the same news, one after the other.
    static NOTED: Mutex<Option<(DateTime<Utc>, String)>> = Mutex::new(None);

    let reason: String = reason
        .chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .take(LONGEST)
        .collect();
    let now = Utc::now();
    let mut noted = NOTED.lock().unwrap_or_else(PoisonError::into_inner);
    let is_known = (noted.as_ref())
        .is_some_and(|(time, known)| *known == reason && (now - *time).num_seconds() < 2);
    if !is_known {
        note(&format!("a page crashed: {reason}"));
        *noted = Some((now, reason));
    }
}

fn add(file: &Path, line: &str) -> std::io::Result<()> {
    if fs::metadata(file).is_ok_and(|file| file.len() > MAX_SIZE) {
        fs::remove_file(file)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(file)?;
    // In one go, because several threads can fail at once.
    file.write_all(line.as_bytes())
}

fn describe(info: &PanicHookInfo) -> String {
    let place = info.location().map(ToString::to_string);
    let payload = info.payload();
    let message = match payload.downcast_ref::<&'static str>() {
        Some(message) => message,
        None => payload.downcast_ref::<String>().map_or("", |m| known(m)),
    };
    format!(
        "at {}: {}",
        place.as_deref().unwrap_or("an unknown place"),
        message.replace('\n', " "),
    )
}

fn line(time: DateTime<Utc>, version: &str, what: &str) -> String {
    format!(
        "{}, {} {version} on {}, {what}\n",
        date(time),
        crate::NAME,
        std::env::consts::OS,
    )
}

fn date(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

/// A line of the file, for people. Up to preview 5, the browser noted the time in seconds, and not
/// which preview it was.
pub fn readable(line: &str) -> String {
    let old = || {
        let (seconds, rest) = line.split_once(" s since 1970, ")?;
        let time = DateTime::from_timestamp(seconds.parse().ok()?, 0)?;
        let what = rest.strip_prefix(crate::NAME)?.split_once(" on ")?.1;
        Some(format!(
            "{}, an older {} on {what}",
            date(time),
            crate::NAME
        ))
    };
    old().unwrap_or_else(|| line.to_owned())
}

/// The part of a message that is the same for all pages. A message that was put together while the
/// browser ran can contain an address or text of a page.
fn known(message: &str) -> &'static str {
    KNOWN_MESSAGES
        .into_iter()
        .find(|known| message.starts_with(known))
        .unwrap_or("(message left out, as it may say something about a page)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_without_page_data() {
        let message = "called `Result::unwrap()` on an `Err` value: \"https://example.com/\"";
        assert_eq!(known(message), KNOWN_MESSAGES[1]);
        assert!(!known("no such page: https://example.com/").contains("example"));
    }

    #[test]
    fn dates_and_versions() {
        let time = DateTime::from_timestamp(1_798_072_980, 0).unwrap();
        let new = line(time, "0.1.0-preview.6", "at a.rs:1:2: b");
        let expected = format!(
            "2026-12-24 00:43:00 UTC, Sanderling 0.1.0-preview.6 on {}, at a.rs:1:2: b",
            std::env::consts::OS
        );
        assert_eq!(new.trim_end(), expected);
        assert_eq!(readable(&expected), expected);
        assert_eq!(
            readable("1798072980 s since 1970, Sanderling 0.1.0 on windows, at a.rs:1:2: b"),
            "2026-12-24 00:43:00 UTC, an older Sanderling on windows, at a.rs:1:2: b"
        );
        for strange in [
            "",
            "x s since 1970, y",
            "99999999999999999 s since 1970, Sanderling",
        ] {
            assert_eq!(readable(strange), strange);
        }
    }

    #[test]
    fn size_is_limited() {
        let file = std::env::temp_dir().join(format!("crashes-{}.txt", std::process::id()));
        let line = "x".repeat(1000);
        for _ in 0..200 {
            add(&file, &line).unwrap();
        }
        let size = fs::metadata(&file).unwrap().len();
        fs::remove_file(&file).unwrap();
        assert!(size <= MAX_SIZE + 1000, "{size}");
    }
}
