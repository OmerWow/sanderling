use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use icu_datetime::fieldsets::zone::SpecificLong;
use icu_datetime::{DateTimeFormatterPreferences, NoCalendarFormatter};
use icu_time::TimeZone as ZoneId;
use icu_time::zone::{UtcOffset, ZoneNameTimestamp};
use j8framework::Scope;
use writeable::Writeable;

use super::locale::Tags;

const UTC: &str = "UTC";
const SECONDS_PER_MINUTE: i32 = 60;
const MINUTES_PER_HOUR: i32 = 60;
const HOURS_MAX: i32 = 23;

/// How many names of zones are kept: winter and summer of a few.
const NAMES_KEPT: usize = 4;

/// What the name of a zone depends on.
#[derive(PartialEq)]
struct Named {
    host: Option<String>,
    zone: String,
    short: String,
    offset: i32,
}

// To look a name up takes far longer than to write the rest of a date.
thread_local!(static NAMES: RefCell<Vec<(Named, String)>> = const { RefCell::new(Vec::new()) });

/// The host's zone as it was last asked for, and the spans of time looked at in it, the latest first.
struct Host {
    name: Option<String>,
    zone: Zone,
    spans: Vec<Span>,
}

/// From `from` until before `to`, in milliseconds, local time is `offset` seconds ahead.
#[derive(Clone, Copy)]
struct Span {
    from: i64,
    to: i64,
    offset: i32,
}

/// The dates of a page are of a few years mostly, each with two spans.
const SPANS_KEPT: usize = 16;

thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });

#[derive(Clone, PartialEq)]
pub(crate) enum Zone {
    Utc,
    Offset(i32),
    Named(String, jiff::tz::TimeZone),
}

impl Zone {
    fn offset_minutes(s: &str) -> Option<i32> {
        let (sign, rest) = match s.as_bytes().first()? {
            b'+' => (1, &s[1..]),
            b'-' => (-1, &s[1..]),
            _ => return None,
        };
        let digits: String = match rest.len() {
            2 | 4 => String::from(rest),
            5 if rest.as_bytes()[2] == b':' => format!("{}{}", &rest[..2], &rest[3..]),
            _ => return None,
        };
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let hours: i32 = digits[..2].parse().ok()?;
        let minutes: i32 = digits.get(2..).filter(|m| !m.is_empty()).map_or(Some(0), |m| m.parse().ok())?;
        (hours <= HOURS_MAX && minutes < MINUTES_PER_HOUR).then_some(sign * (hours * MINUTES_PER_HOUR + minutes))
    }

    pub(crate) fn parse(name: &str) -> Option<Self> {
        if let Some(m) = Self::offset_minutes(name) {
            return Some(Self::Offset(m));
        }
        if name.eq_ignore_ascii_case(UTC) {
            return Some(Self::Utc);
        }
        if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-+".contains(&b)) {
            return None;
        }
        let tz = jiff::tz::db().get(name).ok()?;
        let canonical = tz.iana_name().map_or_else(|| String::from(name), String::from);
        Some(Self::Named(canonical, tz))
    }

    pub(crate) fn names() -> alloc::vec::Vec<String> {
        let mut names: alloc::vec::Vec<String> = jiff::tz::db().available().map(|n| String::from(n.as_str())).filter(|n| n != "Factory").collect();
        names.push(String::from(UTC));
        // Of the names of one zone, only the first is listed.
        names.retain(|name| {
            let zone = temporal::TimeZone::try_from_identifier_str(name);
            zone.is_ok_and(|zone| zone.primary_identifier().is_ok_and(|first| first == zone))
        });
        names.sort();
        names.dedup();
        names
    }

    pub(crate) fn host(platform_zone: Option<String>) -> Self {
        platform_zone.and_then(|z| Self::parse(&z)).unwrap_or(Self::Utc)
    }

    /// [`Self::offset_seconds`] of the zone that [`Self::host`] gives for `platform_zone`. Dates ask for it with each of their parts, so that
    /// `is_same` tells whether a zone is still that one.
    pub(crate) fn host_offset(is_same: impl Fn(Option<&str>) -> bool, platform_zone: impl FnOnce() -> Option<String>, ms: f64) -> i32 {
        #[expect(clippy::cast_possible_truncation, reason = "time values are within ±8.64e15")]
        let at = ms as i64;
        HOST.with_borrow_mut(|host| {
            let kept = match host {
                Some(kept) if is_same(kept.name.as_deref()) => kept,
                _ => {
                    let name = platform_zone();
                    host.insert(Host { zone: Self::host(name.clone()), name, spans: Vec::new() })
                }
            };
            if let Some(i) = kept.spans.iter().position(|span| (span.from..span.to).contains(&at)) {
                kept.spans[..=i].rotate_right(1);
                return kept.spans[0].offset;
            }
            let span = kept.zone.span(at);
            kept.spans.truncate(SPANS_KEPT - 1);
            kept.spans.insert(0, span);
            span.offset
        })
    }

    /// The time around `ms` with the same offset, or a part of it.
    fn span(&self, ms: i64) -> Span {
        let Self::Named(_, tz) = self else {
            #[expect(clippy::cast_precision_loss, reason = "time values are within ±8.64e15")]
            let offset = self.offset_seconds(ms as f64);
            return Span { from: i64::MIN, to: i64::MAX, offset };
        };
        // All transitions are at whole seconds.
        let second = ms.div_euclid(1000);
        let (Ok(at), Ok(next)) = (jiff::Timestamp::from_second(second), jiff::Timestamp::from_second(second + 1)) else {
            #[expect(clippy::cast_precision_loss, reason = "time values are within ±8.64e15")]
            let offset = self.offset_seconds(ms as f64);
            return Span { from: ms, to: ms.saturating_add(1), offset };
        };
        let from = tz.preceding(next).next();
        let to = tz.following(at).next();
        Span {
            from: from.map_or(jiff::Timestamp::MIN.as_millisecond(), |t| t.timestamp().as_millisecond()),
            to: to.map_or(jiff::Timestamp::MAX.as_millisecond(), |t| t.timestamp().as_millisecond()),
            offset: tz.to_offset(at).seconds(),
        }
    }

    pub(crate) fn identifier(&self) -> String {
        match self {
            Self::Utc => String::from(UTC),
            Self::Offset(m) => {
                let sign = if *m < 0 { '-' } else { '+' };
                format!("{sign}{:02}:{:02}", m.abs() / MINUTES_PER_HOUR, m.abs() % MINUTES_PER_HOUR)
            }
            Self::Named(name, _) => name.clone(),
        }
    }

    pub(crate) fn offset_seconds(&self, ms: f64) -> i32 {
        match self {
            Self::Utc => 0,
            Self::Offset(m) => m * SECONDS_PER_MINUTE,
            Self::Named(_, tz) => {
                #[expect(clippy::cast_possible_truncation, reason = "time values are within ±8.64e15")]
                let ms = ms as i64;
                jiff::Timestamp::from_millisecond(ms).map_or(0, |t| tz.to_offset(t).seconds())
            }
        }
    }

    /// The name of the zone at `t` in the host's language, like "Central Standard Time", as other browsers write it after a date. None for UTC.
    pub(crate) fn long_name(&self, a: &Scope<'_, '_>, t: f64) -> Option<String> {
        let (name, tz) = match self {
            Self::Utc => return None,
            Self::Offset(_) => return Some(self.identifier()),
            Self::Named(name, tz) => (name, tz),
        };
        #[expect(clippy::cast_possible_truncation, reason = "time values are within ±8.64e15")]
        let at = jiff::Timestamp::from_millisecond(t as i64).ok()?;
        let info = tz.to_offset_info(at);
        let asked = Named { host: a.platform.locale(), zone: name.clone(), short: String::from(info.abbreviation()), offset: info.offset().seconds() };
        let kept = NAMES.with_borrow(|names| names.iter().find(|(of, _)| *of == asked).map(|(_, long)| long.clone()));
        if kept.is_some() {
            return kept;
        }
        let zone = self.id().with_offset(UtcOffset::try_from_seconds(asked.offset).ok()).with_zone_name_timestamp(ZoneNameTimestamp::from_epoch_seconds(at.as_second()));
        let formatter = NoCalendarFormatter::try_new(DateTimeFormatterPreferences::from(&Tags::default_locale(a)), SpecificLong);
        let long = formatter.map_or_else(|_| asked.short.clone(), |f| f.format(&zone).write_to_string().into_owned());
        NAMES.with_borrow_mut(|names| {
            if names.len() == NAMES_KEPT {
                names.remove(0);
            }
            names.push((asked, long.clone()));
        });
        Some(long)
    }

    pub(crate) fn id(&self) -> ZoneId {
        match self {
            Self::Utc => ZoneId::from_iana_id("Etc/UTC"),
            Self::Offset(_) => ZoneId::UNKNOWN,
            Self::Named(name, _) => ZoneId::from_iana_id(name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Zone;
    use alloc::string::String;

    /// The spans kept give the offset that the zone does, at any time and in any order.
    #[test]
    fn spans() {
        let mut seed = 0x1234_5678_9abc_def1_u64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let offset = |name: Option<&str>, ms: f64| Zone::host_offset(|known| known == name, || name.map(String::from), ms);
        for name in Zone::names() {
            let zone = Zone::host(Some(name.clone()));
            for _ in 0..200 {
                // Up to 10, 100, and all the years that dates have, around 1970.
                let years = [10, 100, 20_000, 270_000][usize::try_from(random() % 4).unwrap()];
                let ms = (random() % (years * 2 * 31_556_952_000)) as i64 - (years * 31_556_952_000) as i64;
                assert_eq!(offset(Some(&name), ms as f64), zone.offset_seconds(ms as f64), "{name} at {ms}");
                let span = zone.span(ms);
                assert!((span.from..span.to).contains(&ms) || zone.offset_seconds(ms as f64) == 0, "{name} at {ms}");
                for at in [span.from - 1, span.from, span.to - 1, span.to] {
                    assert_eq!(offset(Some(&name), at as f64), zone.offset_seconds(at as f64), "{name} at {at}");
                }
            }
        }
        assert_eq!(offset(None, 0.0), 0);
        assert_eq!(offset(Some("+01:00"), 0.0), 3600);
    }
}
