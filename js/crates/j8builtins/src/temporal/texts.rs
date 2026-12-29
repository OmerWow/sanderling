//! What the grammar of `Temporal` refuses or allows in texts, where the parser of the crate `temporal` differs.
use j8framework::{Error, ErrorKind, Scope};
use temporal::{Duration, PlainTime, TemporalError};

use super::Temporal;

impl Temporal {
    /// Refuses a text with an annotation like `[Bad/00]`: each part of a time zone's name starts with a letter, a dot or an underscore.
    pub(super) fn checked<'t>(a: &Scope<'_, '_>, text: &'t str) -> Result<&'t [u8], Error> {
        for annotation in text.split('[').skip(1) {
            let name = annotation.split(']').next().unwrap_or_default();
            let name = name.strip_prefix('!').unwrap_or(name);
            if name.contains('=') || name.starts_with(['+', '-']) {
                continue;
            }
            if name.split('/').any(|part| !part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '.' || c == '_')) {
                return Err(a.throw(ErrorKind::Range, "The name of the time zone is not valid"));
            }
        }
        Ok(text.as_bytes())
    }

    /// Two digits at `at` as a number.
    fn pair(s: &[u8], at: usize) -> Option<u8> {
        match s.get(at..at + 2)? {
            [a, b] if a.is_ascii_digit() && b.is_ascii_digit() => Some((a - b'0') * 10 + b - b'0'),
            _ => None,
        }
    }

    /// If `s` is a month and a day, like `12-14` or `1214`.
    fn is_month_day(s: &[u8]) -> bool {
        const DAYS: [u8; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let s = s.strip_prefix(b"--").unwrap_or(s);
        let at = if s.get(2) == Some(&b'-') { 3 } else { 2 };
        let (Some(month), Some(day)) = (Self::pair(s, 0), Self::pair(s, at)) else { return false };
        s.len() == at + 2 && (1..=12).contains(&month) && (1..=DAYS[usize::from(month) - 1]).contains(&day)
    }

    /// If `s` is a year and a month, like `2021-12` or `202112`.
    fn is_year_month(s: &[u8]) -> bool {
        let digits = match s.first() {
            Some(b'+' | b'-') => 7,
            _ => 4,
        };
        let Some(year) = s.get(..digits) else { return false };
        let at = if s.get(digits) == Some(&b'-') { digits + 1 } else { digits };
        let year = if digits == 7 { &year[1..] } else { year };
        s.len() == at + 2 && year.iter().all(u8::is_ascii_digit) && Self::pair(s, at).is_some_and(|month| (1..=12).contains(&month))
    }

    /// The time that `text` spells out. Without a `T` it must not look like a part of a date, and only a text that is one as a whole does.
    pub(super) fn time_text_of(a: &Scope<'_, '_>, text: &str) -> Result<PlainTime, Error> {
        let bytes = Self::checked(a, text)?;
        let refused = match PlainTime::from_utf8(bytes) {
            Ok(time) => return Ok(time),
            Err(e) => e,
        };
        let plain = &bytes[..bytes.iter().position(|b| *b == b'[').unwrap_or(bytes.len())];
        if plain.first().is_some_and(u8::is_ascii_digit) && !Self::is_month_day(plain) && !Self::is_year_month(plain) {
            let marked = alloc::format!("T{text}");
            if let Ok(time) = PlainTime::from_utf8(marked.as_bytes()) {
                return Ok(time);
            }
        }
        Err(Self::error(a, refused))
    }

    /// The duration that `text` spells out, in which each unit comes once and the larger ones first.
    pub(super) fn duration_text_of(text: &str) -> Result<Duration, TemporalError> {
        let duration = Duration::from_utf8(text.as_bytes())?;
        let text = text.to_ascii_uppercase();
        let (date, time) = text.split_once('T').unwrap_or((&text, ""));
        let in_order = |part: &str, units: &str| {
            let mut units = units.chars();
            part.chars().filter(char::is_ascii_alphabetic).all(|letter| units.any(|unit| unit == letter))
        };
        if in_order(date, "PYMWD") && in_order(time, "HMS") { Ok(duration) } else { Err(TemporalError::range().with_message("The units of a duration are out of order")) }
    }
}
