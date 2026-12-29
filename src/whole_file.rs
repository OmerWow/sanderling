//! Writing files so that there is always a whole one, the old or the new, even if the computer goes
//! off in the middle.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often to try again on Windows, where virus scanners and backups open files that have just
/// been written. The window may be waiting, so not for long.
const TRIES: u32 = if cfg!(windows) { 10 } else { 0 };
const PAUSE: Duration = Duration::from_millis(20);

/// Puts a file in the place of the one that is there. Makes its folder if necessary.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = unfinished(path);
    let written = File::create(&new).and_then(|mut file| {
        file.write_all(bytes)?;
        // Otherwise the new name can reach the disk before the content does.
        file.sync_all()
    });
    let result = written.and_then(|()| retry(|| fs::rename(&new, path)));
    if result.is_err() {
        // The disk may be full, and this is of no use.
        let _ = fs::remove_file(&new);
    }
    result
}

/// Reads a file, also if another program has it open for a moment.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    retry(|| fs::read(path))
}

fn unfinished(path: &Path) -> PathBuf {
    let mut name: OsString = path.file_name().unwrap_or_default().to_owned();
    name.push(".new");
    path.with_file_name(name)
}

fn retry<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    /// "The process cannot access the file because it is being used by another process."
    const IN_USE: i32 = 32;
    let mut tries = TRIES;
    loop {
        match action() {
            Err(error)
                if tries > 0
                    && (error.kind() == ErrorKind::PermissionDenied
                        || error.raw_os_error() == Some(IN_USE)) =>
            {
                tries -= 1;
                std::thread::sleep(PAUSE);
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_new() {
        let folder = std::env::temp_dir().join(format!("sanderling-whole-{}", std::process::id()));
        let path = folder.join("deeper").join("settings.json");
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(read(&path).unwrap(), b"two");
        assert_eq!(path.parent().unwrap().read_dir().unwrap().count(), 1);

        // Nothing can be written there, and the old one stays.
        fs::create_dir(unfinished(&path)).unwrap();
        assert!(write(&path, b"three").is_err());
        assert_eq!(read(&path).unwrap(), b"two");
        fs::remove_dir_all(folder).unwrap();
    }
}
