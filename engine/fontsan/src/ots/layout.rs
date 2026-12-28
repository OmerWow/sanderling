//! What `GSUB` and `GPOS` have in common, and the small tables that others use too.

use super::facts::Facts;
use super::reader::{Checked, Reader, Refused, ensure};

/// Any class may be used.
pub const ANY_CLASS: u16 = 0xffff;

/// Where a list ends, which offsets of 16 bits have to reach.
pub fn end(header: u32, size: u32, count: u16) -> Checked<u32> {
    let end = header + size * u32::from(count);
    ensure(end <= 0xffff)?;
    Ok(end)
}

/// How `GSUB` and `GPOS` differ.
pub struct Kind {
    pub types: std::ops::RangeInclusive<u16>,
    pub extension: u16,
    pub subtable: fn(&Layout, Reader, u16) -> Checked,
}

pub struct Layout<'a> {
    pub facts: &'a Facts,
    pub kind: &'a Kind,
    lookups: u16,
}

pub fn parse(mut table: Reader, facts: &Facts, kind: &Kind) -> Checked {
    let major = table.u16()?;
    let minor = table.u16()?;
    let scripts = table.u16()?;
    let features = table.u16()?;
    let lookups = table.u16()?;
    ensure(major == 1 && minor <= 1)?;
    let variations = if minor == 1 { table.u32()? } else { 0 };
    let header = table.offset() as u64;

    let mut layout = Layout { facts, kind, lookups: 0 };
    // Each part needs to know how long the one before is.
    if lookups != 0 {
        layout.lookup_list(table.part(lookups, header)?)?;
    }
    let mut feature_count = 0;
    if features != 0 {
        feature_count = layout.feature_list(table.part(features, header)?)?;
    }
    if scripts != 0 {
        script_list(table.part(scripts, header)?, feature_count)?;
    }
    if variations != 0 {
        layout.feature_variations(table.part(variations, header)?)?;
    }
    Ok(())
}

fn script_list(mut list: Reader, features: u16) -> Checked {
    let count = list.u16()?;
    let first = end(2, 6, count)?;
    for _ in 0..count {
        let tag = list.u32()?;
        let offset = list.u16()?;
        script(list.part(offset, first)?, tag, features)?;
    }
    Ok(())
}

fn script(mut script: Reader, tag: u32, features: u16) -> Checked {
    let default = script.u16()?;
    let count = script.u16()?;
    ensure(tag != u32::from_be_bytes(*b"DFLT") || default != 0)?;
    let first = end(4, 6, count)?;
    let mut last = 0;
    for _ in 0..count {
        let tag = script.u32()?;
        ensure(last <= tag)?;
        last = tag;
        let offset = script.u16()?;
        language(script.part(offset, first)?, features)?;
    }
    Ok(())
}

fn language(mut language: Reader, features: u16) -> Checked {
    const NONE: u16 = 0xffff;
    let lookup_order = language.u16()?;
    let required = language.u16()?;
    let count = language.u16()?;
    ensure(lookup_order == 0 && (required == NONE || required < features) && count <= features)?;
    for _ in 0..count {
        ensure(language.u16()? < features)?;
    }
    Ok(())
}

impl Layout<'_> {
    pub fn glyphs(&self) -> Checked<u16> {
        self.facts.glyphs()
    }

    fn lookup_list(&mut self, mut list: Reader) -> Checked {
        self.lookups = list.u16()?;
        let first = end(2, 2, self.lookups)?;
        for _ in 0..self.lookups {
            let offset = list.u16()?;
            self.lookup(list.part(offset, first)?)?;
        }
        Ok(())
    }

    fn lookup(&self, mut lookup: Reader) -> Checked {
        const USE_MARK_SET: u16 = 0x10;
        let kind = lookup.u16()?;
        let flags = lookup.u16()?;
        let count = lookup.u16()?;
        ensure(self.kind.types.contains(&kind))?;
        let marks = flags & USE_MARK_SET != 0;
        let first = end(if marks { 8 } else { 6 }, 2, count)?;
        let mut offsets = lookup;
        lookup.skip(2 * usize::from(count))?;
        if marks {
            let set = lookup.u16()?;
            ensure(self.facts.mark_sets.is_none_or(|sets| set < sets))?;
        }
        for _ in 0..count {
            let offset = offsets.u16()?;
            (self.kind.subtable)(self, lookup.part(offset, first)?, kind)?;
        }
        Ok(())
    }

    fn feature_list(&self, mut list: Reader) -> Checked<u16> {
        let count = list.u16()?;
        let first = end(2, 6, count)?;
        for _ in 0..count {
            let _tag = list.u32()?;
            let offset = list.u16()?;
            self.feature(list.part(offset, first)?)?;
        }
        Ok(count)
    }

    fn feature(&self, mut feature: Reader) -> Checked {
        let parameters = feature.u16()?;
        let count = feature.u16()?;
        let first = end(4, 2, count)?;
        if parameters != 0 {
            feature.part(parameters, first)?;
        }
        for _ in 0..count {
            ensure(feature.u16()? < self.lookups)?;
        }
        Ok(())
    }

    fn feature_variations(&self, mut table: Reader) -> Checked {
        let _version = table.u32()?;
        let count = table.u32()?;
        let axes = self.facts.axes.ok_or(Refused)?;
        let first = 8 + 8 * u64::from(count);
        for _ in 0..count {
            let conditions = table.u32()?;
            let substitution = table.u32()?;
            if conditions != 0 {
                condition_set(table.part(conditions, first)?, axes)?;
            }
            if substitution != 0 {
                self.feature_substitution(table.part(substitution, first)?)?;
            }
        }
        Ok(())
    }

    fn feature_substitution(&self, mut table: Reader) -> Checked {
        let _version = table.u32()?;
        let count = table.u16()?;
        let first = 6 + 6 * u32::from(count);
        for _ in 0..count {
            let _feature = table.u16()?;
            let offset = table.u32()?;
            self.feature(table.part(offset, first)?)?;
        }
        Ok(())
    }

    pub fn extension(&self, mut subtable: Reader) -> Checked {
        let format = subtable.u16()?;
        let kind = subtable.u16()?;
        let offset = subtable.u32()?;
        ensure(format == 1 && self.kind.types.contains(&kind) && kind != self.kind.extension)?;
        (self.kind.subtable)(self, subtable.part(offset, 8u32)?, kind)
    }

    /// Goes through a list of 16-bit offsets that follows here.
    fn each(
        &self,
        table: &mut Reader,
        header: u32,
        count: u16,
        may_be_missing: bool,
        check: impl Fn(&Self, Reader) -> Checked,
    ) -> Checked {
        let first = end(header, 2, count)?;
        for _ in 0..count {
            let offset = table.u16()?;
            if offset != 0 || !may_be_missing {
                check(self, table.part(offset, first)?)?;
            }
        }
        Ok(())
    }

    /// Glyphs that a rule looks for.
    fn sequence(&self, table: &mut Reader, count: u16) -> Checked {
        let glyphs = self.glyphs()?;
        for _ in 0..count {
            ensure(table.u16()? <= glyphs)?;
        }
        Ok(())
    }

    fn lookup_records(&self, table: &mut Reader, count: u16) -> Checked {
        let glyphs = self.glyphs()?;
        for _ in 0..count {
            let position = table.u16()?;
            let lookup = table.u16()?;
            ensure(position < glyphs && lookup < self.lookups)?;
        }
        Ok(())
    }

    fn coverages(&self, table: &Reader, offsets: &mut Reader, count: u16, first: u32) -> Checked {
        for _ in 0..count {
            let offset = offsets.u16()?;
            coverage(table.part(offset, first)?, self.glyphs()?, 0)?;
        }
        Ok(())
    }

    pub fn context(&self, mut table: Reader) -> Checked {
        let glyphs = self.glyphs()?;
        match table.u16()? {
            1 => {
                let covered = table.u16()?;
                let count = table.u16()?;
                coverage(table.part(covered, end(6, 2, count)?)?, glyphs, 0)?;
                self.each(&mut table, 6, count, false, |layout, mut set| {
                    let count = set.u16()?;
                    layout.each(&mut set, 2, count, false, Self::rule)
                })
            },
            2 => {
                let covered = table.u16()?;
                let classes = table.u16()?;
                let count = table.u16()?;
                let first = end(8, 2, count)?;
                coverage(table.part(covered, first)?, glyphs, 0)?;
                class_definition(table.part(classes, first)?, glyphs, ANY_CLASS)?;
                self.each(&mut table, 8, count, true, |layout, mut set| {
                    let count = set.u16()?;
                    layout.each(&mut set, 2, count, false, Self::class_rule)
                })
            },
            3 => {
                let count = table.u16()?;
                let lookups = table.u16()?;
                ensure(count < glyphs)?;
                let first = 6 + 2 * u32::from(count) + 4 * u32::from(lookups);
                ensure(first <= 0xffff)?;
                let whole = table;
                self.coverages(&whole, &mut table, count, first)?;
                self.lookup_records(&mut table, lookups)
            },
            _ => Err(Refused),
        }
    }

    fn rule(&self, mut rule: Reader) -> Checked {
        let count = rule.u16()?;
        let lookups = rule.u16()?;
        self.sequence(&mut rule, count.checked_sub(1).ok_or(Refused)?)?;
        self.lookup_records(&mut rule, lookups)
    }

    /// Classes can be anything.
    fn class_rule(&self, mut rule: Reader) -> Checked {
        let count = rule.u16()?;
        let lookups = rule.u16()?;
        ensure(count != 0 && count < self.glyphs()?)?;
        rule.skip(2 * (usize::from(count) - 1))?;
        self.lookup_records(&mut rule, lookups)
    }

    pub fn chaining_context(&self, mut table: Reader) -> Checked {
        let glyphs = self.glyphs()?;
        match table.u16()? {
            1 => {
                let covered = table.u16()?;
                let count = table.u16()?;
                coverage(table.part(covered, end(6, 2, count)?)?, glyphs, 0)?;
                self.each(&mut table, 6, count, false, |layout, mut set| {
                    let count = set.u16()?;
                    layout.each(&mut set, 2, count, false, Self::chain_rule)
                })
            },
            2 => {
                let covered = table.u16()?;
                let before = table.u16()?;
                let input = table.u16()?;
                let after = table.u16()?;
                let count = table.u16()?;
                let first = end(12, 2, count)?;
                coverage(table.part(covered, first)?, glyphs, 0)?;
                for (classes, may_be_missing) in [(before, true), (input, false), (after, true)] {
                    if classes != 0 || !may_be_missing {
                        class_definition(table.part(classes, first)?, glyphs, ANY_CLASS)?;
                    }
                }
                self.each(&mut table, 12, count, true, |layout, mut set| {
                    let count = set.u16()?;
                    layout.each(&mut set, 2, count, false, Self::chain_class_rule)
                })
            },
            3 => {
                // The offsets come before the end that they are compared with is known.
                let whole = table;
                let mut lists = [(whole, 0); 3];
                let mut total = 0;
                for list in &mut lists {
                    let count = table.u16()?;
                    *list = (table, count);
                    table.skip(2 * usize::from(count))?;
                    total += u32::from(count);
                }
                let lookups = table.u16()?;
                self.lookup_records(&mut table, lookups)?;
                let first = 10 + 2 * total + 4 * u32::from(lookups);
                ensure(first <= 0xffff)?;
                for (mut offsets, count) in lists {
                    self.coverages(&whole, &mut offsets, count, first)?;
                }
                Ok(())
            },
            _ => Err(Refused),
        }
    }

    fn chain_rule(&self, mut rule: Reader) -> Checked {
        let before = rule.u16()?;
        self.sequence(&mut rule, before)?;
        let input = rule.u16()?;
        self.sequence(&mut rule, input.checked_sub(1).ok_or(Refused)?)?;
        let after = rule.u16()?;
        self.sequence(&mut rule, after)?;
        let lookups = rule.u16()?;
        self.lookup_records(&mut rule, lookups)
    }

    fn chain_class_rule(&self, mut rule: Reader) -> Checked {
        let before = rule.u16()?;
        rule.skip(2 * usize::from(before))?;
        let input = rule.u16()?;
        rule.skip(2 * usize::from(input.checked_sub(1).ok_or(Refused)?))?;
        let after = rule.u16()?;
        rule.skip(2 * usize::from(after))?;
        let lookups = rule.u16()?;
        self.lookup_records(&mut rule, lookups)
    }
}

fn condition_set(mut set: Reader, axes: u16) -> Checked {
    let count = set.u16()?;
    for _ in 0..count {
        let offset = set.u32()?;
        let mut condition = set.part(offset, set.offset() as u64)?;
        // Others are to be ignored.
        if condition.u16()? == 1 {
            let axis = condition.u16()?;
            let least = condition.i16()?;
            let most = condition.i16()?;
            ensure(axis < axes && least >= -0x4000 && most <= 0x4000)?;
        }
    }
    Ok(())
}

/// No class may be larger than `classes`.
pub fn class_definition(mut table: Reader, glyphs: u16, classes: u16) -> Checked {
    match table.u16()? {
        1 => {
            let start = table.u16()?;
            let count = table.u16()?;
            ensure(start <= glyphs && count <= glyphs)?;
            for _ in 0..count {
                ensure(table.u16()? <= classes)?;
            }
            Ok(())
        },
        2 => {
            let count = table.u16()?;
            ensure(count <= glyphs)?;
            let mut last = 0;
            for _ in 0..count {
                let (start, end, class) = (table.u16()?, table.u16()?, table.u16()?);
                ensure(start <= end && (last == 0 || start > last) && class <= classes)?;
                last = end;
            }
            Ok(())
        },
        _ => Err(Refused),
    }
}

/// `expected` is how many glyphs there have to be, or zero if any number will do.
pub fn coverage(mut table: Reader, glyphs: u16, expected: u16) -> Checked {
    let covered = match table.u16()? {
        1 => {
            let count = table.u16()?;
            ensure(count <= glyphs)?;
            for _ in 0..count {
                ensure(table.u16()? <= glyphs)?;
            }
            count
        },
        2 => {
            let count = table.u16()?;
            ensure(count <= glyphs)?;
            let mut last = 0;
            let mut index = 0u16;
            for _ in 0..count {
                let (start, end, first) = (table.u16()?, table.u16()?, table.u16()?);
                // Some fonts from Adobe have ranges that share one glyph.
                ensure(start <= end && (last == 0 || start >= last) && first == index)?;
                last = end;
                index = index.wrapping_add((end - start).wrapping_add(1));
            }
            index
        },
        _ => return Err(Refused),
    };
    ensure(expected == 0 || expected == covered)
}

/// Small corrections for some sizes, or a place in the data for variable fonts.
pub fn device(mut table: Reader) -> Checked {
    const VARIATION: u16 = 0x8000;
    let start = table.u16()?;
    let end = table.u16()?;
    let format = table.u16()?;
    if format == VARIATION {
        return Ok(());
    }
    ensure(start <= end && (1..=3).contains(&format))?;
    let units = usize::from(end - start) / (1 << (4 - format)) + 1;
    table.skip(2 * units)
}
