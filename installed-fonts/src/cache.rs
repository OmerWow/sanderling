//! Keeps on disk what the files of fonts say, since reading them all takes a while.

use std::collections::HashMap;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::scan::{Face, File};

/// Is another one after every change of a file.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    seconds: i64,
    nanoseconds: i64,
    size: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Self> {
        let metadata = path.metadata().ok()?;
        // Not when the content was written, which packages keep from the day they were made.
        Some(Self {
            seconds: metadata.ctime(),
            nanoseconds: metadata.ctime_nsec(),
            size: metadata.size(),
        })
    }

    /// Of this program. Another version may read or keep something else.
    fn of_program() -> Option<Self> {
        Self::of(&std::env::current_exe().ok()?)
    }
}

type Known = HashMap<String, (Stamp, Vec<Face>)>;

/// Nothing if anything is wrong with it.
pub fn read(path: &Path) -> Known {
    let Some((data, program)) = std::fs::read(path).ok().zip(Stamp::of_program()) else {
        return Known::new();
    };
    match postcard::take_from_bytes::<Stamp>(&data) {
        Ok((stamp, rest)) if stamp == program => postcard::from_bytes(rest).unwrap_or_default(),
        _ => Known::new(),
    }
}

pub fn write(path: &Path, files: &[File]) {
    if let Err(error) = try_to_write(path, files) {
        log::warn!("The fonts cannot be kept in {}: {error}", path.display());
    }
}

fn try_to_write(path: &Path, files: &[File]) -> io::Result<()> {
    let known: HashMap<&str, (Stamp, &[Face])> = files
        .iter()
        .filter_map(|file| Some((&*file.path, (file.stamp?, file.faces.as_deref()?))))
        .collect();
    let program = Stamp::of_program().ok_or(io::ErrorKind::NotFound)?;
    let mut data = postcard::to_stdvec(&program).map_err(io::Error::other)?;
    data = postcard::to_extend(&known, data).map_err(io::Error::other)?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Others never see half of it.
    let new = path.with_extension(std::process::id().to_string());
    std::fs::write(&new, data)?;
    std::fs::rename(&new, path).inspect_err(|_| drop(std::fs::remove_file(&new)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::pattern::Name;
    use crate::scan;

    #[test]
    fn notices_changes() {
        let folder = std::env::temp_dir().join(format!("sanderling-fonts-{}", std::process::id()));
        let fonts = folder.join("fonts");
        std::fs::create_dir_all(&fonts).unwrap();
        let font = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../engine/fontsan/tests/data/FiraSans-Regular.ttf"
        );
        std::fs::copy(font, fonts.join("a.ttf")).unwrap();
        let cache = folder.join("cache/fonts");
        let mut config = Config::default();
        config.folders.push(fonts.clone());
        let show = |fonts| format!("{fonts:?}");

        let first = scan::all(&config, Some(&cache));
        assert_eq!(first.len(), 1);
        assert!(
            first[0]
                .first(Name::FAMILY)
                .unwrap()
                .as_text()
                .unwrap()
                .text
                .starts_with("Fira Sans")
        );
        assert_eq!(read(&cache).len(), 1);
        assert_eq!(show(scan::all(&config, Some(&cache))), show(first));

        // A new one, and one that is no font any more.
        std::fs::copy(font, fonts.join("b.ttf")).unwrap();
        std::fs::write(fonts.join("a.ttf"), "nothing").unwrap();
        let second = scan::all(&config, Some(&cache));
        assert_eq!(second.len(), 1);
        assert!(
            second[0]
                .first(Name::FILE)
                .unwrap()
                .as_text()
                .unwrap()
                .text
                .ends_with("b.ttf")
        );

        // Half of it, as after a full disk.
        let whole = std::fs::read(&cache).unwrap();
        std::fs::write(&cache, &whole[..whole.len() / 2]).unwrap();
        assert!(read(&cache).is_empty());
        assert_eq!(show(scan::all(&config, Some(&cache))), show(second));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
