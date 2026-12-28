//! What tables have to know about others of the same font.

use std::collections::BTreeSet;

use super::reader::{Checked, Refused};

/// Each is None if the font does not have that table, or if it was dropped.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// From `maxp`.
    pub glyphs: Option<u16>,
    /// From `fvar`.
    pub axes: Option<u16>,
    /// From `GDEF`.
    pub mark_sets: Option<u16>,
    /// From `CPAL`.
    pub palette_entries: Option<u16>,
    /// From `name`.
    pub name_ids: Option<BTreeSet<u16>>,
}

impl Facts {
    pub fn glyphs(&self) -> Checked<u16> {
        self.glyphs.ok_or(Refused)
    }
}
