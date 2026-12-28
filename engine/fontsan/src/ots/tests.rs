use std::time::{Duration, Instant};

use super::facts::Facts;
use super::reader::Refused;
use super::{cff, colr, cpal, gdef, gpos, gsub, math};

const FIRA_SANS: &[u8] = include_bytes!("../../tests/data/FiraSans-Regular.ttf");

const END: u8 = 14;
const CALL: u8 = 10;
const RETURN: u8 = 11;

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return out;
    }
    out.push(2);
    let mut end = 1;
    out.extend(1u16.to_be_bytes());
    for item in items {
        end += item.len() as u16;
        out.extend(end.to_be_bytes());
    }
    out.extend(items.concat());
    out
}

/// A number of a dictionary, always five bytes long.
fn number(value: i32) -> Vec<u8> {
    [&[29], &value.to_be_bytes()[..]].concat()
}

/// A `CFF` table with an empty glyph and this one. `change` gets where the subroutines are, counted from the
/// private dictionary, and says what to write there.
fn outlines(glyph: Vec<u8>, subroutines: &[Vec<u8>], change: impl Fn(i32) -> i32) -> Vec<u8> {
    let top_length = 5 + 1 + 5 + 5 + 1;
    let start = [vec![1, 0, 4, 2], index(&[b"Test".to_vec()])].concat();
    let glyphs = index(&[vec![END], glyph]);
    let glyphs_at = start.len() + index(&[vec![0; top_length]]).len() + 2 * index(&[]).len();
    let private_at = glyphs_at + glyphs.len();
    let private = [number(change(6)), vec![19]].concat();
    let top = [
        number(glyphs_at as i32),
        vec![17],
        number(private.len() as i32),
        number(private_at as i32),
        vec![18],
    ]
    .concat();
    assert_eq!(top.len(), top_length);
    [start, index(&[top]), index(&[]), index(&[]), glyphs, private, index(subroutines)].concat()
}

fn check_outlines(table: &[u8]) -> Result<(), Refused> {
    cff::parse(table, &Facts { glyphs: Some(2), ..Facts::default() })
}

/// Puts a call to subroutine `at` in a glyph or another subroutine.
fn call(at: u8) -> [u8; 2] {
    // Numbers are stored with 139 added, and subroutines are counted from -107.
    [at + 139 - 107, CALL]
}

#[test]
fn takes_an_outline_with_subroutines() {
    let glyph = [&call(0)[..], &[END]].concat();
    let table = outlines(glyph, &[vec![RETURN]], |at| at);
    assert!(check_outlines(&table).is_ok());
}

#[test]
fn refuses_an_outline_without_its_subroutine() {
    let glyph = [&call(1)[..], &[END]].concat();
    let table = outlines(glyph, &[vec![RETURN]], |at| at);
    assert!(check_outlines(&table).is_err());
}

/// CVE-2026-5732.
#[test]
fn refuses_subroutines_before_the_table() {
    for place in [-1, -6, -40, -100_000, i32::MIN, i32::MAX, 1 << 30, 100_000] {
        let table = outlines(vec![END], &[vec![RETURN]], |_| place);
        assert!(check_outlines(&table).is_err(), "{place}");
    }
}

/// CVE-2026-109781: nine subroutines that each call the next one 200 times.
#[test]
fn refuses_outlines_without_end() {
    let mut subroutines: Vec<_> = (1..9).map(|next| [&call(next).repeat(200)[..], &[RETURN]].concat()).collect();
    subroutines.push(vec![RETURN]);
    let glyph = [&call(0)[..], &[END]].concat();
    let table = outlines(glyph, &subroutines, |at| at);
    let start = Instant::now();
    assert!(check_outlines(&table).is_err());
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// A subroutine that calls itself.
#[test]
fn refuses_circles_in_outlines() {
    let glyph = [&call(0)[..], &[END]].concat();
    let table = outlines(glyph, &[[&call(0)[..], &[RETURN]].concat()], |at| at);
    assert!(check_outlines(&table).is_err());
}

fn table<'a>(font: &'a [u8], tag: &[u8; 4]) -> &'a [u8] {
    let number = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
    let entry = (12..).step_by(16).find(|at| &font[*at..*at + 4] == tag).unwrap();
    &font[number(entry + 8)..][..number(entry + 12)]
}

fn facts() -> Facts {
    let maxp = table(FIRA_SANS, b"maxp");
    Facts { glyphs: Some(u16::from_be_bytes([maxp[4], maxp[5]])), ..Facts::default() }
}

#[test]
fn takes_a_real_font() {
    let mut facts = facts();
    facts.mark_sets = Some(gdef::parse(table(FIRA_SANS, b"GDEF"), &facts).ok().unwrap());
    assert!(gpos::parse(table(FIRA_SANS, b"GPOS"), &facts).is_ok());
    assert!(gsub::parse(table(FIRA_SANS, b"GSUB"), &facts).is_ok());
}

/// Whatever a table holds, each checker says yes or no, and soon. Tests stop at numbers that
/// are too large for their type.
#[test]
fn damaged_tables_do_no_harm() {
    let mut facts = facts();
    facts.mark_sets = Some(0);
    let glyph = [&call(0)[..], &[END]].concat();
    let outlines = outlines(glyph, &[vec![RETURN]], |at| at);
    let mut seed = 1u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize % below
    };
    let tables = [table(FIRA_SANS, b"GDEF"), table(FIRA_SANS, b"GPOS"), table(FIRA_SANS, b"GSUB"), &outlines];
    for original in tables {
        for _ in 0..300 {
            let mut data = original.to_vec();
            for _ in 0..1 + random(3) {
                let reach = [data.len(), data.len().min(64)][random(2)];
                let at = random(reach);
                data[at] = [0, 1, 0x7f, 0x80, 0xff, random(256) as u8][random(6)];
            }
            data.truncate(data.len() - [0, random(data.len())][random(2)]);
            // Each gets the others' tables too.
            let _ = gdef::parse(&data, &facts);
            let _ = gpos::parse(&data, &facts);
            let _ = gsub::parse(&data, &facts);
            let _ = colr::parse(&data, &facts);
            let _ = cpal::parse(&data, &facts);
            let _ = math::parse(&data, &facts);
            let _ = check_outlines(&data);
            let _ = cff::parse2(&data, &facts);
        }
    }
}
