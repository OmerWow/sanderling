//! The icons of bookmarks, from the other browser's database.

use std::collections::HashMap;
use std::path::Path;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use sanderling_store::sqlite::{Database, Result, Table};

/// Larger ones are not worth keeping.
const LARGEST: usize = 32 * 1024;
/// How wide an icon is at best, in pixels.
const WIDTH: i64 = 32;

pub struct Icons {
    database: Database,
    /// The icons of each page.
    of_pages: HashMap<String, Vec<i64>>,
    /// The row with the best picture of each icon, and how far it is from the best width.
    pictures: HashMap<i64, (i64, u64)>,
}

impl Icons {
    /// The other browser can be running, and have the file open.
    pub fn open(path: &Path) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        Self::read(path).ok()
    }

    fn read(path: &Path) -> Result<Self> {
        let database = Database::open(path)?;
        let mut of_pages: HashMap<_, Vec<_>> = HashMap::new();
        database
            .table("icon_mapping", &["page_url", "icon_id"])?
            .each(|row| {
                let icons = of_pages.entry(row.text(0)?).or_default();
                icons.push(row.integer(1)?);
                Ok(())
            })?;
        let mut pictures = HashMap::new();
        table(&database)?.each(|row| {
            if (1..=LARGEST).contains(&row.size(0)) {
                let distance = row.integer(2)?.abs_diff(WIDTH);
                let best = pictures
                    .entry(row.integer(1)?)
                    .or_insert((row.id, distance));
                if distance < best.1 {
                    *best = (row.id, distance);
                }
            }
            Ok(())
        })?;
        Ok(Self {
            database,
            of_pages,
            pictures,
        })
    }

    /// The icon of a page closest to 32 pixels, as a PNG in base64.
    pub fn of(&self, page: &str) -> Option<String> {
        let icons = self.of_pages.get(page)?.iter();
        let (row, _) = icons
            .filter_map(|icon| self.pictures.get(icon))
            .min_by_key(|(_, distance)| *distance)?;
        let image = table(&self.database).ok()?.find(*row).ok()??.blob(0).ok()?;
        let is_png = image.starts_with(b"\x89PNG");
        is_png.then(|| BASE64_STANDARD.encode(image))
    }
}

fn table(database: &Database) -> Result<Table<'_>> {
    database.table("favicon_bitmaps", &["image_data", "icon_id", "width"])
}
