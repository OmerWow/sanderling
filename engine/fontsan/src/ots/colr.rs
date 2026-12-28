//! `COLR` puts glyphs together from layers with colours, gradients and other glyphs.

use std::collections::{HashMap, HashSet};

use super::facts::Facts;
use super::reader::{Checked, Reader, Refused, Work, ensure};
use super::variations;

/// How deep paints may be inside each other. OTS has no limit, and runs out of stack.
const DEEPEST: u32 = 256;

pub fn parse(data: &[u8], facts: &Facts) -> Checked {
    let glyphs = facts.glyphs()?;
    let entries = facts.palette_entries.ok_or(Refused)?;
    let work = Work::new();
    let mut table = Reader::limited(data, &work);
    let version = table.u16()?;
    let base_count = table.u16()?;
    let bases = table.u32()?;
    let layers = table.u32()?;
    let layer_count = table.u16()?;
    ensure(version <= 1)?;
    let mut offsets = [0; 5];
    if version == 1 {
        for offset in &mut offsets {
            *offset = table.u32()?;
        }
    }
    let [base_list, layer_list, clips, index_map, store] = offsets;
    let header = table.offset() as u64;

    if base_count != 0 {
        base_records(table.part(bases, header)?, base_count, layer_count, glyphs)?;
    }
    let mut paints = Paints {
        table,
        glyphs,
        entries,
        bases: HashMap::new(),
        layers: Vec::new(),
        color_lines: HashSet::new(),
        done: HashSet::new(),
        open: HashSet::new(),
    };
    if layer_count != 0 {
        let mut records = table.part(layers, header)?;
        for _ in 0..layer_count {
            ensure(records.u16()? < glyphs)?;
            paints.color(records.u16()?)?;
        }
    }
    if layer_list != 0 {
        paints.layer_list(layer_list, header)?;
    }
    if base_list != 0 {
        paints.base_list(base_list, header)?;
    }
    if clips != 0 {
        clip_list(table.part(clips, header)?, glyphs)?;
    }
    if index_map != 0 {
        variations::delta_set_index_map(table.part(index_map, header)?)?;
    }
    if store != 0 {
        variations::item_store(table.part(store, header)?, facts)?;
    }
    Ok(())
}

/// Glyphs have to be in order. Keeps the last one, plus one.
fn in_order(glyph: u16, next: &mut u32, glyphs: u16) -> Checked {
    ensure(glyph < glyphs && u32::from(glyph) >= *next)?;
    *next = u32::from(glyph) + 1;
    Ok(())
}

fn base_records(mut records: Reader, count: u16, layers: u16, glyphs: u16) -> Checked {
    let mut next = 0;
    for _ in 0..count {
        in_order(records.u16()?, &mut next, glyphs)?;
        let first = records.u16()?;
        let used = records.u16()?;
        ensure(u32::from(first) + u32::from(used) <= u32::from(layers))?;
    }
    Ok(())
}

fn clip_list(mut list: Reader, glyphs: u16) -> Checked {
    ensure(list.u8()? == 1)?;
    let count = list.u32()?;
    let mut next = 0;
    for _ in 0..count {
        let start = list.u16()?;
        let end = list.u16()?;
        let offset = list.u24()?;
        ensure(u32::from(start) >= next && start <= end && end < glyphs)?;
        next = u32::from(end) + 1;
        let mut clip = list.part(offset, 0u32)?;
        let format = clip.u8()?;
        let (left, bottom) = (clip.i16()?, clip.i16()?);
        let (right, top) = (clip.i16()?, clip.i16()?);
        match format {
            1 => {},
            2 => clip.skip(4)?,
            _ => return Err(Refused),
        }
        ensure(left <= right && bottom <= top)?;
    }
    Ok(())
}

/// Paints refer to others by offsets from themselves. Here all are places in the table, as fonts
/// use the same ones many times.
struct Paints<'a> {
    table: Reader<'a>,
    glyphs: u16,
    entries: u16,
    bases: HashMap<u16, usize>,
    layers: Vec<usize>,
    /// Also says whether they have places in the data for variable fonts.
    color_lines: HashSet<(usize, bool)>,
    done: HashSet<usize>,
    /// Those that can lead back to themselves, while they are looked at.
    open: HashSet<usize>,
}

impl Paints<'_> {
    fn color(&self, index: u16) -> Checked {
        const TEXT_COLOR: u16 = 0xffff;
        ensure(index < self.entries || index == TEXT_COLOR)
    }

    /// Where something is whose offset is counted from `from`.
    fn place(&self, from: usize, offset: u32) -> Checked<usize> {
        let place = from + offset as usize;
        ensure(place < self.table.len())?;
        Ok(place)
    }

    fn layer_list(&mut self, offset: u32, header: u64) -> Checked {
        let mut list = self.table.part(offset, header)?;
        let count = list.u32()?;
        for _ in 0..count {
            let paint = list.u32()?;
            ensure(paint != 0)?;
            self.layers.push(self.place(offset as usize, paint)?);
        }
        Ok(())
    }

    fn base_list(&mut self, offset: u32, header: u64) -> Checked {
        let mut list = self.table.part(offset, header)?;
        let count = list.u32()?;
        let mut next = 0;
        let mut paints = Vec::new();
        for _ in 0..count {
            let glyph = list.u16()?;
            in_order(glyph, &mut next, self.glyphs)?;
            let paint = list.u32()?;
            ensure(paint != 0)?;
            let place = self.place(offset as usize, paint)?;
            self.bases.insert(glyph, place);
            paints.push(place);
        }
        // Paints can refer to glyphs further down the list.
        paints.into_iter().try_for_each(|paint| self.paint(paint, 0))
    }

    fn paint(&mut self, at: usize, depth: u32) -> Checked {
        if self.done.contains(&at) {
            return Ok(());
        }
        ensure(depth < DEEPEST)?;
        let mut paint = self.table.part(at as u64, 0u32)?;
        let format = paint.u8()?;
        // From here on, those with odd numbers are for variable fonts, up to the skews.
        let varies = format % 2 == 1;
        let place_in_variations = if varies { 4 } else { 0 };
        match format {
            1 => self.layers(at, paint, depth)?,
            2 | 3 => {
                self.color(paint.u16()?)?;
                paint.skip(2 + place_in_variations)?;
            },
            4..=9 => {
                let line = paint.u24()?;
                let numbers = if format < 8 { 6 } else { 4 };
                paint.skip(2 * numbers + place_in_variations)?;
                self.color_line(self.place(at, line)?, varies)?;
            },
            10 => {
                let inner = paint.u24()?;
                ensure(paint.u16()? < self.glyphs)?;
                self.inner(at, inner, depth)?;
            },
            11 => self.color_glyph(at, paint, depth)?,
            12 | 13 => {
                let inner = paint.u24()?;
                let transform = self.place(at, paint.u24()?)?;
                self.table.part(transform as u64, 0u32)?.skip(6 * 4 + place_in_variations)?;
                self.inner(at, inner, depth)?;
            },
            14..=31 => {
                let inner = paint.u24()?;
                let numbers = match format {
                    14 | 15 => 2, // Moved.
                    16 | 17 => 2, // Scaled, then also around a centre, and with one number.
                    18 | 19 => 4,
                    20 | 21 => 1,
                    22 | 23 => 3,
                    24 | 25 => 1, // Turned, then also around a centre.
                    26 | 27 => 3,
                    28 | 29 => 2, // Skewed, likewise.
                    _ => 4,
                };
                paint.skip(2 * numbers + place_in_variations)?;
                self.inner(at, inner, depth)?;
            },
            32 => {
                let source = paint.u24()?;
                let _mode = paint.u8()?;
                let backdrop = paint.u24()?;
                self.inner(at, source, depth)?;
                self.inner(at, backdrop, depth)?;
            },
            // To be ignored.
            _ => {},
        }
        self.done.insert(at);
        Ok(())
    }

    /// A paint that is used by the one at `from`.
    fn inner(&mut self, from: usize, offset: u32, depth: u32) -> Checked {
        ensure(offset != 0)?;
        self.paint(self.place(from, offset)?, depth + 1)
    }

    fn layers(&mut self, at: usize, mut paint: Reader, depth: u32) -> Checked {
        // Whoever draws this has to notice such circles. OTS lets them pass.
        if !self.open.insert(at) {
            return Ok(());
        }
        let count = usize::from(paint.u8()?);
        let first = paint.u32()? as usize;
        let end = first.checked_add(count).ok_or(Refused)?;
        ensure(end <= self.layers.len())?;
        for layer in first..end {
            self.paint(self.layers[layer], depth + 1)?;
        }
        self.open.remove(&at);
        Ok(())
    }

    fn color_glyph(&mut self, at: usize, mut paint: Reader, depth: u32) -> Checked {
        if !self.open.insert(at) {
            return Ok(());
        }
        let base = *self.bases.get(&paint.u16()?).ok_or(Refused)?;
        self.paint(base, depth + 1)?;
        self.open.remove(&at);
        Ok(())
    }

    fn color_line(&mut self, at: usize, varies: bool) -> Checked {
        if !self.color_lines.insert((at, varies)) {
            return Ok(());
        }
        let mut line = self.table.part(at as u64, 0u32)?;
        let _extend = line.u8()?;
        let count = line.u16()?;
        for _ in 0..count {
            let _position = line.i16()?;
            self.color(line.u16()?)?;
            let _alpha = line.i16()?;
            if varies {
                line.skip(4)?;
            }
        }
        Ok(())
    }
}
