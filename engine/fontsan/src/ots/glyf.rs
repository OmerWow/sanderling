//! `loca` and `glyf`: TrueType outlines.

use super::metrics::Maxp;
use super::writer::Writer;
use super::{Reader, Refused};

/// How many parts of glyphs that are made of others are looked at in one font. A small font can
/// be made so that there are more than any computer can count.
const MOST_PARTS: usize = 1 << 24;

const X_IS_SHORT: u8 = 1 << 1;
const Y_IS_SHORT: u8 = 1 << 2;
const REPEATS: u8 = 1 << 3;
const X_IS_SAME: u8 = 1 << 4;
const Y_IS_SAME: u8 = 1 << 5;
const OVERLAPS: u8 = 1 << 6;
const RESERVED: u8 = 1 << 7;

const HAS_LONG_ARGUMENTS: u16 = 1 << 0;
const HAS_SCALE: u16 = 1 << 3;
const HAS_MORE: u16 = 1 << 5;
const HAS_TWO_SCALES: u16 = 1 << 6;
const HAS_MATRIX: u16 = 1 << 7;
const HAS_INSTRUCTIONS: u16 = 1 << 8;

/// Checks `loca`. Returns where each glyph starts, and where the last one ends.
pub(crate) fn offsets(
    data: &[u8],
    glyphs: u16,
    has_long_offsets: bool,
) -> Result<Vec<u32>, Refused> {
    let mut table = Reader::new(data);
    let mut offsets = Vec::with_capacity(usize::from(glyphs) + 1);
    let mut last = 0;
    for _ in 0..=glyphs {
        let offset = if has_long_offsets {
            table.u32()?
        } else {
            2 * u32::from(table.u16()?)
        };
        if offset < last {
            return Err(Refused);
        }
        last = offset;
        offsets.push(offset);
    }
    Ok(offsets)
}

pub(crate) fn write_offsets(offsets: &[u32], has_long_offsets: bool, out: &mut Vec<u8>) {
    for offset in offsets {
        if has_long_offsets {
            out.put_u32(*offset);
        } else {
            out.put_u16((offset / 2) as u16);
        }
    }
}

/// Checks `glyf`, and returns a new one. The offsets are changed to fit it, and limits in `maxp`
/// that are too low are raised.
pub(crate) fn glyf(
    data: &[u8],
    offsets: &mut [u32],
    maxp: &mut Maxp,
    is_tricky: bool,
) -> Result<Vec<u8>, Refused> {
    let glyph = |offsets: &[u32], index: usize| {
        let (start, end) = (offsets[index] as usize, offsets[index + 1] as usize);
        if start == end {
            return Ok(&[][..]);
        }
        data.get(start..end).ok_or(Refused)
    };
    let mut out = Vec::with_capacity(data.len());
    let mut new_offsets = Vec::with_capacity(offsets.len());
    let mut flags = Vec::new();
    let mut parts = Vec::new();
    let mut parts_left = MOST_PARTS;
    for index in 0..usize::from(maxp.glyphs) {
        new_offsets.push(out.len() as u32);
        let bytes = glyph(offsets, index)?;
        if bytes.is_empty() {
            continue;
        }
        let mut reader = Reader::new(bytes);
        let contours = reader.i16()?;
        let mut bounds = [reader.i16()?, reader.i16()?, reader.i16()?, reader.i16()?];
        if bounds == [32767, 32767, -32767, -32767] {
            // Some programs write this for a glyph without points.
            bounds = [0; 4];
        }
        let [x_min, y_min, x_max, y_max] = bounds;
        if contours < -1 || x_min > x_max || y_min > y_max {
            return Err(Refused);
        }
        match contours {
            // Empty, whatever comes after it.
            0 => continue,
            1.. => {
                let is_adjusted =
                    check_simple(&mut reader, contours, &mut bounds, maxp, &mut flags)?;
                let start = out.len();
                out.extend_from_slice(&bytes[..reader.offset()]);
                if is_adjusted && !is_tricky {
                    for (place, bound) in out[start + 2..].chunks_exact_mut(2).zip(bounds) {
                        place.copy_from_slice(&bound.to_be_bytes());
                    }
                }
            }
            _ => {
                parts.clear();
                let has_instructions = components(&mut reader, maxp.glyphs, 1, &mut parts)?;
                if has_instructions {
                    skip_instructions(&mut reader, maxp)?;
                }
                out.extend_from_slice(&bytes[..reader.offset()]);

                let mut points = 0;
                while let Some((part, depth)) = parts.pop() {
                    parts_left = parts_left.checked_sub(1).ok_or(Refused)?;
                    let bytes = glyph(offsets, usize::from(part))?;
                    if bytes.is_empty() {
                        continue;
                    }
                    points += count_points(bytes, depth, maxp, &mut parts)?;
                    let points = u16::try_from(points).map_err(|_| Refused)?;
                    if let Some(limits) = &mut maxp.limits {
                        limits.composite_points = limits.composite_points.max(points);
                    }
                }
            }
        }
        out.resize(out.len().next_multiple_of(4), 0);
    }
    new_offsets.push(out.len() as u32);
    offsets.copy_from_slice(&new_offsets);
    if out.is_empty() {
        // Windows does not take an empty table.
        out.push(0);
    }
    Ok(out)
}

fn skip_instructions(glyph: &mut Reader, maxp: &mut Maxp) -> Result<(), Refused> {
    let length = glyph.u16()?;
    if let Some(limits) = &mut maxp.limits {
        limits.instructions = limits.instructions.max(length);
    }
    glyph.skip(length.into())
}

/// Checks a glyph that has outlines of its own. Returns whether its bounds were too small and
/// have been changed.
fn check_simple(
    glyph: &mut Reader,
    contours: i16,
    bounds: &mut [i16; 4],
    maxp: &mut Maxp,
    flags: &mut Vec<u8>,
) -> Result<bool, Refused> {
    let mut points = 0;
    for contour in 0..contours {
        let last = glyph.u16()?;
        if last == 0xffff || (contour > 0 && last < points) {
            return Err(Refused);
        }
        points = last + 1;
    }
    if let Some(limits) = &mut maxp.limits {
        limits.points = limits.points.max(points);
    }
    skip_instructions(glyph, maxp)?;

    let points = usize::from(points);
    flags.clear();
    while flags.len() < points {
        let flag = glyph.u8()?;
        if flag & RESERVED != 0 || (flag & OVERLAPS != 0 && !flags.is_empty()) {
            return Err(Refused);
        }
        let mut count = 1;
        if flag & REPEATS != 0 {
            let more = glyph.u8()?;
            if more == 0 {
                return Err(Refused);
            }
            count += usize::from(more);
            if flags.len() + count > points {
                return Err(Refused);
            }
        }
        flags.resize(flags.len() + count, flag);
    }

    let [x_min, y_min, x_max, y_max] = bounds;
    let is_x_adjusted = check_axis(glyph, flags, X_IS_SHORT, X_IS_SAME, x_min, x_max)?;
    let is_y_adjusted = check_axis(glyph, flags, Y_IS_SHORT, Y_IS_SAME, y_min, y_max)?;
    Ok(is_x_adjusted || is_y_adjusted)
}

fn check_axis(
    glyph: &mut Reader,
    flags: &[u8],
    is_short: u8,
    is_same: u8,
    min: &mut i16,
    max: &mut i16,
) -> Result<bool, Refused> {
    let (old_min, old_max) = (*min, *max);
    let mut position: i16 = 0;
    for flag in flags {
        let change = match (flag & is_short != 0, flag & is_same != 0) {
            (true, true) => i16::from(glyph.u8()?),
            (true, false) => -i16::from(glyph.u8()?),
            (false, true) => 0,
            (false, false) => glyph.i16()?,
        };
        position = position.wrapping_add(change);
        *min = position.min(*min);
        *max = position.max(*max);
    }
    Ok((*min, *max) != (old_min, old_max))
}

/// Reads which glyphs one is made of. Returns whether instructions come after that.
fn components(
    glyph: &mut Reader,
    glyphs: u16,
    depth: u16,
    parts: &mut Vec<(u16, u16)>,
) -> Result<bool, Refused> {
    loop {
        let (flags, part) = (glyph.u16()?, glyph.u16()?);
        if part >= glyphs {
            return Err(Refused);
        }
        let mut length = if flags & HAS_LONG_ARGUMENTS != 0 {
            4
        } else {
            2
        };
        if flags & HAS_SCALE != 0 {
            length += 2;
        } else if flags & HAS_TWO_SCALES != 0 {
            length += 4;
        } else if flags & HAS_MATRIX != 0 {
            length += 8;
        }
        glyph.skip(length)?;
        parts.push((part, depth));
        if flags & HAS_MORE == 0 {
            return Ok(flags & HAS_INSTRUCTIONS != 0);
        }
    }
}

/// The points of a glyph that is a part of another. The parts that it has itself are added to
/// `parts`.
fn count_points(
    bytes: &[u8],
    depth: u16,
    maxp: &mut Maxp,
    parts: &mut Vec<(u16, u16)>,
) -> Result<u32, Refused> {
    let mut glyph = Reader::new(bytes);
    let contours = glyph.i16()?;
    glyph.skip(8)?;
    if contours < -1 {
        return Err(Refused);
    }
    if contours == 0 {
        return Ok(0);
    }
    if let Some(limits) = &mut maxp.limits {
        limits.component_depth = limits.component_depth.max(depth);
    }
    if contours > 0 {
        glyph.skip(2 * (contours as usize - 1))?;
        return Ok(glyph.u16()?.wrapping_add(1).into());
    }
    // A glyph that is a part of itself gets here.
    let depth = depth.checked_add(1).ok_or(Refused)?;
    components(&mut glyph, maxp.glyphs, depth, parts)?;
    Ok(0)
}
