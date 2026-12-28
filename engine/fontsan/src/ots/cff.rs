//! `CFF` and `CFF2` have outlines as small programs, which charstring.rs goes through.

use super::charstring;
use super::facts::Facts;
use super::reader::{Checked, Reader, Refused, ensure};
use super::variations;

/// How many numbers may come before an operator.
pub const MOST_NUMBERS_1: usize = 48;
pub const MOST_NUMBERS_2: usize = 513;

const STANDARD_STRINGS: usize = 390;

/// Where the parts of a list are in the table. Each ends where the next one starts.
#[derive(Default)]
pub struct Index {
    offsets: Vec<u32>,
    /// Where the list itself ends.
    end: usize,
}

impl Index {
    pub fn count(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    /// Start and length.
    pub fn get(&self, index: usize) -> Checked<(usize, usize)> {
        let start = *self.offsets.get(index).ok_or(Refused)? as usize;
        let end = *self.offsets.get(index + 1).ok_or(Refused)? as usize;
        Ok((start, end - start))
    }

    fn read(table: &mut Reader, cff2: bool) -> Checked<Index> {
        let count = if cff2 { table.u32()? } else { u32::from(table.u16()?) };
        if count == 0 {
            return Ok(Index { offsets: Vec::new(), end: table.offset() });
        }
        let size = table.u8()?;
        ensure((1..=4).contains(&size))?;
        let offsets_size = (u64::from(count) + 1) * u64::from(size);
        let length = table.len() as u64;
        let data = table.offset() as u64 + offsets_size;
        ensure(data < length)?;
        let mut offsets = Vec::with_capacity(count as usize + 1);
        let mut last = data;
        for number in table.bytes(offsets_size as usize)?.chunks_exact(size.into()) {
            let offset = number.iter().fold(0, |offset, byte| offset << 8 | u64::from(*byte));
            // They are counted from the byte before the data. Parts can be empty.
            ensure(offset >= 1 && (offset == 1 || !offsets.is_empty()))?;
            let place = data + offset - 1;
            ensure(place >= last && place <= length)?;
            last = place;
            offsets.push(place as u32);
        }
        Ok(Index { offsets, end: last as usize })
    }
}

/// What is known of the table when its charstrings are checked.
pub struct Cff {
    pub cff2: bool,
    pub charstrings: Index,
    pub global_subroutines: Index,
    /// For fonts without `font_of_glyph`.
    pub subroutines: Option<Index>,
    /// For each font inside this one.
    pub subroutines_of_fonts: Vec<Index>,
    /// Which of the fonts a glyph belongs to. Empty if there is only one.
    pub font_of_glyph: Vec<u16>,
    /// How many regions each set of variation data uses.
    pub regions: Vec<u16>,
    /// Which of those sets each font uses at first.
    pub variations_of_fonts: Vec<u16>,
    fonts: usize,
}

impl Cff {
    fn new(cff2: bool) -> Self {
        Cff {
            cff2,
            charstrings: Index::default(),
            global_subroutines: Index::default(),
            subroutines: None,
            subroutines_of_fonts: Vec::new(),
            font_of_glyph: Vec::new(),
            regions: Vec::new(),
            variations_of_fonts: Vec::new(),
            fonts: 0,
        }
    }

    fn check(&self, table: Reader) -> Checked {
        ensure(self.font_of_glyph.iter().all(|font| usize::from(*font) < self.fonts))?;
        // Without this, glyphs could be checked with other subroutines than they are drawn with.
        let private = self.subroutines_of_fonts.len();
        ensure(private == 0 || private == self.fonts)?;
        charstring::check(self, table)
    }
}

pub fn parse(data: &[u8], facts: &Facts) -> Checked {
    let mut table = Reader::new(data);
    let version = table.u16()?;
    let header = table.u8()?;
    let offset_size = table.u8()?;
    ensure(version == 0x0100 && header == 4 && (1..=4).contains(&offset_size))?;

    let names = Index::read(&mut table, false)?;
    ensure(names.count() == 1)?;
    let (start, length) = names.get(0)?;
    name(table.range(start, length)?)?;

    table.seek(names.end);
    let top = Index::read(&mut table, false)?;
    ensure(top.count() == 1)?;
    table.seek(top.end);
    let strings = Index::read(&mut table, false)?;
    ensure(strings.count() < 65000 - STANDARD_STRINGS)?;
    table.seek(strings.end);
    let global_subroutines = Index::read(&mut table, false)?;

    let mut cff = Cff::new(false);
    cff.global_subroutines = global_subroutines;
    let last_string = strings.count() + STANDARD_STRINGS;
    let (start, length) = top.get(0)?;
    let dict = table.range(start, length)?;
    Dicts { table, facts, glyphs: facts.glyphs()?, last_string, cff: &mut cff }.top(dict)?;
    cff.check(table)
}

pub fn parse2(data: &[u8], facts: &Facts) -> Checked {
    let mut table = Reader::new(data);
    let version = table.u16()?;
    let header = usize::from(table.u8()?);
    let top_size = usize::from(table.u16()?);
    ensure(version == 0x0200 && header < data.len() && top_size != 0)?;
    let dict = table.range(header, top_size)?;
    table.seek(header + top_size);
    let global_subroutines = Index::read(&mut table, true)?;

    let mut cff = Cff::new(true);
    cff.global_subroutines = global_subroutines;
    let glyphs = facts.glyphs()?;
    Dicts { table, facts, glyphs, last_string: STANDARD_STRINGS, cff: &mut cff }.top(dict)?;
    cff.check(table)
}

fn name(mut name: Reader) -> Checked {
    ensure(name.len() <= 127)?;
    for (index, byte) in name.bytes(name.len())?.iter().enumerate() {
        // A zero at the start marks a font as deleted.
        let fine = (33..=126).contains(byte) && !b"[](){}<>/%".contains(byte);
        ensure(fine || index == 0 && *byte == 0)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Operand {
    Integer(i32),
    /// What it is does not matter.
    Real,
}

impl Operand {
    fn integer(self) -> Checked<i32> {
        match self {
            Operand::Integer(number) => Ok(number),
            Operand::Real => Err(Refused),
        }
    }
}

/// Operators of two bytes start with 12.
const fn escaped(operator: u16) -> u16 {
    12 << 8 | operator
}

/// Adds numbers to `operands` up to the next operator. None at the end.
fn next_operator(dict: &mut Reader, operands: &mut Vec<Operand>, cff2: bool) -> Checked<Option<u16>> {
    // OTS counts the operator too.
    let most = if cff2 { MOST_NUMBERS_2 } else { MOST_NUMBERS_1 };
    while dict.remaining() > 0 {
        let first = dict.u8()?;
        let operand = match first {
            12 => {
                let second = dict.u8()?;
                ensure(matches!(second, 0..=14 | 17..=23 | 30..=38))?;
                ensure(operands.len() < most)?;
                return Ok(Some(escaped(second.into())));
            },
            0..=24 => {
                ensure(operands.len() < most)?;
                return Ok(Some(first.into()));
            },
            28 => Operand::Integer(dict.i16()?.into()),
            29 => Operand::Integer(dict.i32()?),
            30 => {
                real(dict)?;
                Operand::Real
            },
            32..=246 => Operand::Integer(i32::from(first) - 139),
            247..=250 => {
                Operand::Integer((i32::from(first) - 247) * 256 + i32::from(dict.u8()?) + 108)
            },
            // OTS adds the second byte here, and so takes some negative offsets for others.
            251..=254 => {
                Operand::Integer((251 - i32::from(first)) * 256 - i32::from(dict.u8()?) - 108)
            },
            _ => return Err(Refused),
        };
        operands.push(operand);
        ensure(operands.len() <= most)?;
    }
    Ok(None)
}

/// A number written as decimal digits, two in each byte.
fn real(dict: &mut Reader) -> Checked {
    let (mut points, mut exponents) = (0, 0);
    loop {
        let byte = dict.u8()?;
        if byte & 0xf0 == 0xf0 {
            return ensure(byte == 0xff);
        }
        // As in OTS, the first digit of each byte is not looked at.
        match byte & 0x0f {
            0xf => return Ok(()),
            0xd | 0xe => return Err(Refused),
            0xa => points += 1,
            0xb | 0xc => exponents += 1,
            _ => {},
        }
        ensure(points <= 1 && exponents <= 1)?;
    }
}

struct Dicts<'a, 'b> {
    table: Reader<'a>,
    facts: &'b Facts,
    glyphs: u16,
    last_string: usize,
    cff: &'b mut Cff,
}

impl<'a> Dicts<'a, '_> {
    /// The table from an offset that a dictionary has.
    fn at(&self, operands: &[Operand]) -> Checked<Reader<'a>> {
        let [offset] = operands else {
            return Err(Refused);
        };
        let offset = usize::try_from(offset.integer()?).map_err(|_| Refused)?;
        ensure(offset < self.table.len())?;
        let mut table = self.table;
        table.seek(offset);
        Ok(table)
    }

    fn string(&self, operand: Operand) -> Checked {
        let string = usize::try_from(operand.integer()?).map_err(|_| Refused)?;
        ensure(string <= self.last_string)
    }

    fn top(&mut self, dict: Reader) -> Checked {
        if self.cff.cff2 {
            self.variation_store(dict)?;
        }
        self.dict(dict, true)
    }

    /// Other parts need to know this, wherever it comes in the dictionary.
    fn variation_store(&mut self, mut dict: Reader) -> Checked {
        let mut operands = Vec::new();
        while let Some(operator) = next_operator(&mut dict, &mut operands, true)? {
            if operator == 24 {
                let mut table = self.at(&operands)?;
                let length = usize::from(table.u16()?);
                if length != 0 {
                    let store = table.range(table.offset(), length)?;
                    self.cff.regions = variations::item_store(store, self.facts)?;
                }
                return Ok(());
            }
            operands.clear();
        }
        Ok(())
    }

    /// The dictionary of the table, or of a font inside it.
    fn dict(&mut self, mut dict: Reader, top: bool) -> Checked {
        let cff2 = self.cff.cff2;
        let mut operands = Vec::new();
        let mut operators = 0u32;
        let mut has_strings = false;
        let mut private_seen = false;
        let mut store_seen = false;
        let mut charset = None;
        while let Some(operator) = next_operator(&mut dict, &mut operands, cff2)? {
            if cff2 {
                ensure(match operator {
                    17 | 24 | 0x0c07 | 0x0c24 | 0x0c25 => top,
                    18 => !top,
                    _ => false,
                })?;
            }
            operators += 1;
            let one = operands.len() == 1;
            match operator {
                // Names and other texts.
                0..=4 | 0x0c00 | 0x0c15 | 0x0c16 | 0x0c26 => {
                    ensure(one)?;
                    self.string(operands[0])?;
                },
                // Lists: box, id, matrix, base font.
                5 | 14 | 0x0c07 | 0x0c17 => ensure(!operands.is_empty())?,
                // Numbers: id, slant, underline, paint, stroke, base.
                13 | 0x0c02..=0x0c05 | 0x0c08 | 0x0c14 => ensure(one)?,
                // Only for fonts whose glyphs have numbers instead of names.
                0x0c1f..=0x0c23 => ensure(one && has_strings)?,
                // The kind of charstrings.
                0x0c06 => ensure(one && operands[0].integer()? == 2)?,
                // Whether all glyphs have the same width.
                0x0c01 => ensure(one && matches!(operands[0].integer()?, 0 | 1))?,
                // Names of the glyphs. The first three are known sets.
                15 => {
                    ensure(one)?;
                    if !matches!(operands[0], Operand::Integer(0..=2) | Operand::Real) {
                        let table = self.at(&operands)?;
                        ensure(charset.replace(table).is_none())?;
                    }
                },
                // Encoding, with two known ones. Additions to them are not supported.
                16 => {
                    ensure(one)?;
                    if !matches!(operands[0], Operand::Integer(0 | 1) | Operand::Real) {
                        ensure(self.at(&operands)?.u8()? & 0x80 == 0)?;
                    }
                },
                17 => {
                    ensure(top && self.cff.charstrings.count() == 0)?;
                    let charstrings = Index::read(&mut self.at(&operands)?, cff2)?;
                    let count = charstrings.count();
                    ensure(count >= 2 && count == usize::from(self.glyphs))?;
                    self.cff.charstrings = charstrings;
                },
                18 => {
                    // Fonts would get out of step with their subroutines.
                    ensure(top || !private_seen)?;
                    private_seen = true;
                    let [length, offset] = operands[..] else {
                        return Err(Refused);
                    };
                    self.private(offset.integer()?, length.integer()?, top)?;
                },
                // Seen to before.
                24 => {
                    ensure(cff2 && !store_seen)?;
                    store_seen = true;
                },
                // Registry, ordering and supplement, which have to come first.
                0x0c1e => {
                    ensure(operators == 1 && operands.len() == 3)?;
                    self.string(operands[0])?;
                    self.string(operands[1])?;
                    has_strings = true;
                },
                0x0c24 => {
                    ensure(top && self.cff.fonts == 0)?;
                    let fonts = Index::read(&mut self.at(&operands)?, cff2)?;
                    for font in 0..fonts.count() {
                        let (start, length) = fonts.get(font)?;
                        self.dict(self.table.range(start, length)?, false)?;
                    }
                    self.cff.fonts = fonts.count();
                },
                0x0c25 => {
                    ensure(top)?;
                    let table = self.at(&operands)?;
                    self.font_of_glyph(table)?;
                },
                _ => return Err(Refused),
            }
            operands.clear();
        }
        if cff2 && !top {
            ensure(private_seen)?;
        }
        match charset {
            Some(charset) => self.charset(charset, has_strings),
            None => Ok(()),
        }
    }

    fn charset(&self, mut table: Reader, numbered: bool) -> Checked {
        let format = table.u8()?;
        ensure(format <= 2)?;
        // The first glyph is left out.
        let mut glyph = 1;
        while glyph < u32::from(self.glyphs) {
            let name = table.u16()?;
            ensure(numbered || usize::from(name) <= self.last_string)?;
            glyph += 1 + match format {
                0 => 0,
                1 => u32::from(table.u8()?),
                _ => u32::from(table.u16()?),
            };
        }
        Ok(())
    }

    fn font_of_glyph(&mut self, mut table: Reader) -> Checked {
        let glyphs = u32::from(self.glyphs);
        let format = table.u8()?;
        // OTS lets a second one of the first format replace what is there.
        ensure(format == 0 || self.cff.font_of_glyph.is_empty())?;
        if format == 0 {
            let fonts = table.bytes(glyphs as usize)?;
            self.cff.font_of_glyph = fonts.iter().map(|font| u16::from(*font)).collect();
            return Ok(());
        }
        ensure(format == 3 || format == 4 && self.cff.cff2)?;
        let wide = format == 4;
        let number = |table: &mut Reader| if wide { table.u32() } else { table.u16().map(u32::from) };
        let count = number(&mut table)?;
        ensure(count != 0)?;
        let mut fonts = Vec::with_capacity(glyphs as usize);
        ensure(number(&mut table)? == 0 && glyphs != 0)?;
        for range in 0..count {
            let font = if wide { table.u16()? } else { table.u8()?.into() };
            // Where the next range starts, or after the last one, where it ends.
            let next = number(&mut table)?;
            let last = range == count - 1;
            ensure(next as usize > fonts.len() && (next < glyphs || last && next == glyphs))?;
            fonts.resize(next as usize, font);
        }
        // Glyphs after the end have no font, which is found when they are checked.
        self.cff.font_of_glyph = fonts;
        Ok(())
    }

    /// Hints, and where the subroutines are.
    fn private(&mut self, offset: i32, length: i32, top: bool) -> Checked {
        let cff2 = self.cff.cff2;
        // CVE-2026-5732 was a negative offset here.
        let offset = usize::try_from(offset).map_err(|_| Refused)?;
        let length = usize::try_from(length).map_err(|_| Refused)?;
        ensure(length < self.table.len())?;
        let mut dict = self.table.range(offset, length)?;

        let mut subroutines = None;
        let mut variation = 0;
        let mut blended = false;
        let mut operands = Vec::new();
        while let Some(operator) = next_operator(&mut dict, &mut operands, cff2)? {
            let one = operands.len() == 1;
            match operator {
                // Lists of pairs: heights that are lined up.
                6..=9 => ensure(operands.len() % 2 == 0)?,
                // Usual widths of stems.
                0x0c0c | 0x0c0d => ensure(!operands.is_empty())?,
                // Numbers, of which CFF2 has fewer.
                20 | 21 | 0x0c13 => ensure(one && !cff2)?,
                10 | 11 | 0x0c09..=0x0c0b | 0x0c11 | 0x0c12 => ensure(one)?,
                // Whether to draw it bold.
                0x0c0e => ensure(one && !cff2 && matches!(operands[0].integer()?, 0 | 1))?,
                // Counted from this dictionary. Offsets back are possible, but nobody uses them.
                19 => {
                    ensure(one && (!top || subroutines.is_none()))?;
                    let place = usize::try_from(operands[0].integer()?).map_err(|_| Refused)?;
                    ensure(place < 1 << 30 && place + offset < self.table.len())?;
                    let mut table = self.table;
                    table.seek(place + offset);
                    subroutines = Some(Index::read(&mut table, cff2)?);
                },
                // Which set of variation data to use.
                22 => {
                    ensure(cff2 && one && !blended)?;
                    let set = usize::try_from(operands[0].integer()?).map_err(|_| Refused)?;
                    ensure(set < self.cff.regions.len())?;
                    variation = set;
                },
                // Mixes numbers for the current shape, and leaves those for the next operator.
                23 => {
                    ensure(cff2)?;
                    let regions = usize::from(*self.cff.regions.get(variation).ok_or(Refused)?);
                    let count = match operands.last().ok_or(Refused)? {
                        Operand::Integer(count) => u16::try_from(*count).map_err(|_| Refused)?,
                        Operand::Real => 0,
                    };
                    blend(&mut operands, count.into(), regions)?;
                    blended = true;
                    continue;
                },
                _ => return Err(Refused),
            }
            operands.clear();
        }
        if top {
            if subroutines.is_some() {
                ensure(self.cff.subroutines.is_none())?;
                self.cff.subroutines = subroutines;
            }
        } else {
            self.cff.subroutines_of_fonts.push(subroutines.unwrap_or_default());
            self.cff.variations_of_fonts.push(variation as u16);
        }
        Ok(())
    }
}

/// Takes away the differences for each region, and how many numbers there are.
pub fn blend<T>(numbers: &mut Vec<T>, count: usize, regions: usize) -> Checked {
    let used = (count as u64 * regions as u64) + 1;
    let left = (numbers.len() as u64).checked_sub(used).ok_or(Refused)?;
    ensure(left >= count as u64)?;
    numbers.truncate(left as usize);
    Ok(())
}
