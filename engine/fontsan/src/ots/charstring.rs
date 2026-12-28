//! Goes through the outlines of a CFF font without drawing them. They are programs for a small
//! machine with a stack of numbers.
//! <https://adobe-type-tools.github.io/font-tech-notes/pdfs/5177.Type2.pdf>

use super::cff::{Cff, Index, MOST_NUMBERS_1, MOST_NUMBERS_2, blend};
use super::reader::{Checked, Reader, Refused, ensure};

const LONGEST: usize = 65535;
const MOST_STEMS: usize = 96;
const DEEPEST: u32 = 10;
const MOST_SUBROUTINES: i32 = 65536;

// CVE-2026-109781: a small font can call subroutines so often that checking it never ends. One
// glyph has a few hundred steps, and a large font a few million.
const MOST_STEPS: u32 = 1_000_000;
const MOST_STEPS_IN_FONT: u64 = 100_000_000;

/// Stands for every number that would have to be worked out. No subroutine can have it.
const UNKNOWN: i32 = i32::MAX;

pub fn check(cff: &Cff, table: Reader) -> Checked {
    let count = cff.charstrings.count();
    ensure(count != 0)?;
    let none = Index::default();
    let mut steps = 0;
    let mut stack = Vec::with_capacity(MOST_NUMBERS_2 + 1);
    for glyph in 0..count {
        let font = cff.font_of_glyph.get(glyph).map(|font| usize::from(*font));
        let of_fonts = &cff.subroutines_of_fonts;
        let subroutines = if !cff.font_of_glyph.is_empty() && !of_fonts.is_empty() {
            of_fonts.get(font.ok_or(Refused)?).ok_or(Refused)?
        } else if let Some(subroutines) = &cff.subroutines {
            subroutines
        } else if cff.cff2 && of_fonts.len() == 1 {
            &of_fonts[0]
        } else {
            &none
        };
        let variation = if cff.cff2 {
            usize::from(*cff.variations_of_fonts.get(font.unwrap_or(0)).ok_or(Refused)?)
        } else {
            0
        };
        stack.clear();
        let mut machine = Machine {
            cff,
            table,
            subroutines,
            stack,
            ended: false,
            // CFF2 has no widths there.
            width_seen: cff.cff2,
            stems: 0,
            variation,
            variation_seen: false,
            blended: false,
            steps: 0,
        };
        machine.run(cff.charstrings.get(glyph)?, 0)?;
        ensure(cff.cff2 || machine.ended)?;
        steps += u64::from(machine.steps);
        ensure(steps <= MOST_STEPS_IN_FONT)?;
        stack = machine.stack;
    }
    Ok(())
}

struct Machine<'a> {
    cff: &'a Cff,
    table: Reader<'a>,
    subroutines: &'a Index,
    stack: Vec<i32>,
    ended: bool,
    /// The first operator that clears the stack can have a width before its own numbers.
    width_seen: bool,
    stems: usize,
    variation: usize,
    variation_seen: bool,
    blended: bool,
    steps: u32,
}

impl Machine<'_> {
    fn run(&mut self, (start, length): (usize, usize), depth: u32) -> Checked {
        ensure(depth <= DEEPEST && length <= LONGEST)?;
        let mut code = self.table.range(start, length)?;
        self.ended = false;
        while code.remaining() > 0 {
            self.steps += 1;
            ensure(self.steps <= MOST_STEPS)?;
            let first = code.u8()?;
            let number = match first {
                // OTS takes this for a positive number, and so never for a subroutine that others
                // would not call.
                28 => i32::from(code.u16()?),
                32..=246 => i32::from(first) - 139,
                247..=250 => (i32::from(first) - 247) * 256 + i32::from(code.u8()?) + 108,
                251..=254 => (251 - i32::from(first)) * 256 - i32::from(code.u8()?) - 108,
                // With a fraction.
                255 => {
                    code.skip(4)?;
                    UNKNOWN
                },
                10 | 29 => {
                    let part = self.subroutine(first == 29)?;
                    self.run(part, depth + 1)?;
                    if self.ended {
                        return Ok(());
                    }
                    continue;
                },
                11 => return ensure(!self.cff.cff2),
                14 => {
                    ensure(!self.cff.cff2)?;
                    self.ended = true;
                    self.width_seen = true;
                    return Ok(());
                },
                12 => {
                    let second = code.u8()?;
                    self.escaped(second)?;
                    continue;
                },
                _ => {
                    self.operator(first, &mut code)?;
                    continue;
                },
            };
            self.push(number)?;
        }
        // Only CFF2 can just end.
        ensure(self.cff.cff2)
    }

    fn push(&mut self, number: i32) -> Checked {
        self.stack.push(number);
        ensure(self.stack.len() <= if self.cff.cff2 { MOST_NUMBERS_2 } else { MOST_NUMBERS_1 })
    }

    fn subroutine(&mut self, global: bool) -> Checked<(usize, usize)> {
        let list = if global { &self.cff.global_subroutines } else { self.subroutines };
        let number = self.stack.pop().ok_or(Refused)?;
        ensure(number != UNKNOWN)?;
        let number = number + match list.count() {
            0..1240 => 107,
            1240..33900 => 1131,
            _ => 32768,
        };
        ensure((0..MOST_SUBROUTINES).contains(&number))?;
        list.get(number as usize)
    }

    fn add_stems(&mut self) -> Checked {
        self.stems += self.stack.len() / 2;
        ensure(self.stems <= MOST_STEMS)
    }

    fn operator(&mut self, operator: u8, code: &mut Reader) -> Checked {
        let count = self.stack.len();
        let extra = usize::from(!self.width_seen);
        match operator {
            // hstem, vstem, hstemhm, vstemhm.
            1 | 3 | 18 | 23 => {
                ensure(count >= 2 && (count % 2 == 0 || !self.width_seen))?;
                self.add_stems()?;
                self.width_seen = true;
            },
            // rmoveto, then vmoveto and hmoveto.
            21 => {
                ensure(count == 2 || count == 2 + extra)?;
                self.width_seen = true;
            },
            4 | 22 => {
                ensure(count == 1 || count == 1 + extra)?;
                self.width_seen = true;
            },
            // hintmask and cntrmask. Numbers before them are more stems.
            19 | 20 => {
                ensure(count % 2 == 0 || !self.width_seen)?;
                self.add_stems()?;
                ensure(self.stems != 0)?;
                code.skip(self.stems.div_ceil(8))?;
                self.width_seen = true;
            },
            // Lines and curves.
            5..=8 | 24..=27 | 30 | 31 => {
                ensure(self.width_seen)?;
                ensure(match operator {
                    5 => count >= 2 && count % 2 == 0,
                    6 | 7 => count >= 1,
                    8 => count >= 6 && count % 6 == 0,
                    24 => count >= 8 && (count - 2) % 6 == 0,
                    25 => count >= 8 && count % 2 == 0,
                    // vvcurveto, hhcurveto, vhcurveto, hvcurveto.
                    _ => count >= 4 && count % 4 <= 1,
                })?;
            },
            // vsindex
            15 => {
                ensure(self.cff.cff2 && count == 1 && !self.blended && !self.variation_seen)?;
                let set = usize::try_from(self.stack[0]).map_err(|_| Refused)?;
                ensure(set < self.cff.regions.len())?;
                self.variation_seen = true;
                self.variation = set;
            },
            // blend, which leaves numbers for the next operator.
            16 => {
                ensure(self.cff.cff2)?;
                let count = *self.stack.last().ok_or(Refused)?;
                let regions = *self.cff.regions.get(self.variation).ok_or(Refused)?;
                let count = usize::try_from(count).map_err(|_| Refused)?;
                blend(&mut self.stack, count, regions.into())?;
                self.blended = true;
                return Ok(());
            },
            _ => return Err(Refused),
        }
        self.stack.clear();
        Ok(())
    }

    /// Those of two bytes. Results are not worked out.
    fn escaped(&mut self, operator: u8) -> Checked {
        let count = self.stack.len();
        let (taken, given) = match operator {
            // hflex, flex, hflex1, flex1.
            34..=37 => {
                let wanted = [7, 13, 9, 11][usize::from(operator) - 34];
                ensure(self.width_seen && count == wanted)?;
                self.stack.clear();
                return Ok(());
            },
            // CFF2 has none of the others.
            _ if self.cff.cff2 => return Err(Refused),
            // dotsection, which is old and does nothing.
            0 => return ensure(count == 0),
            // and, or, add, sub, div, eq, mul.
            3 | 4 | 10 | 11 | 12 | 15 | 24 => (2, 1),
            // not, abs, neg, sqrt.
            5 | 9 | 14 | 26 => (1, 1),
            // drop
            18 => (1, 0),
            // ifelse
            22 => (4, 1),
            // dup
            27 => (1, 2),
            // exch
            28 => (2, 2),
            // Those that reach into memory or the stack can't be checked without the numbers, and
            // random is random. Fonts do not use them.
            _ => return Err(Refused),
        };
        self.stack.truncate(count.checked_sub(taken).ok_or(Refused)?);
        for _ in 0..given {
            self.push(UNKNOWN)?;
        }
        Ok(())
    }
}
