//! The fields of dates and times that objects of scripts carry.
use j8framework::{Error, Scope, Value};
use temporal::fields::{CalendarFields, DateTimeFields, ZonedDateTimeFields};
use temporal::options::Overflow;
use temporal::partial::PartialTime;
use temporal::{Calendar, MonthCode, TimeZone, TinyAsciiStr, UtcOffset};

use super::{Held, Temporal};

/// Which fields to read.
#[derive(Clone, Copy)]
pub(super) struct What(u8);

impl What {
    pub(super) const YEAR: Self = Self(1);
    pub(super) const MONTH: Self = Self(2);
    pub(super) const DAY: Self = Self(4);
    pub(super) const TIME: Self = Self(8);
    pub(super) const OFFSET: Self = Self(16);
    const ZONE_ONLY: Self = Self(32);
    /// The offset and the time zone.
    pub(super) const ZONE: Self = Self::OFFSET.and(Self::ZONE_ONLY);
    pub(super) const DATE: Self = Self::YEAR.and(Self::MONTH).and(Self::DAY);

    pub(super) const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

/// The fields read, as numbers of the script: whether they fit is known only with the option `overflow`, which is read later.
#[derive(Default)]
pub(super) struct Fields {
    era: Option<TinyAsciiStr<19>>,
    era_year: Option<f64>,
    year: Option<f64>,
    month: Option<f64>,
    month_code: Option<MonthCode>,
    pub(super) day: Option<f64>,
    /// Hour, minute, second, millisecond, microsecond, nanosecond.
    time: [Option<f64>; 6],
    offset: Option<UtcOffset>,
    pub(super) zone: Option<TimeZone>,
}

const HOUR: usize = 0;
const MINUTE: usize = 1;
const SECOND: usize = 2;
const MILLISECOND: usize = 3;
const MICROSECOND: usize = 4;
const NANOSECOND: usize = 5;
/// The largest value of each part of a time.
const LIMITS: [f64; 6] = [23.0, 59.0, 59.0, 999.0, 999.0, 999.0];

impl Fields {
    fn value<'scope>(a: &mut Scope<'scope, '_>, from: Value<'scope>, name: &str) -> Result<Option<Value<'scope>>, Error> {
        let v = a.get_named(from, name)?;
        Ok((v != Value::Undefined).then_some(v))
    }

    fn whole<'scope>(a: &mut Scope<'scope, '_>, from: Value<'scope>, name: &str) -> Result<Option<f64>, Error> {
        match Self::value(a, from, name)? {
            Some(v) => Temporal::whole(a, v).map(Some),
            None => Ok(None),
        }
    }

    fn positive<'scope>(a: &mut Scope<'scope, '_>, from: Value<'scope>, name: &str) -> Result<Option<f64>, Error> {
        match Self::value(a, from, name)? {
            Some(v) => Temporal::positive(a, v).map(Some),
            None => Ok(None),
        }
    }

    fn has_eras(calendar: &Calendar) -> bool {
        !matches!(calendar.identifier(), "iso8601" | "chinese" | "dangi")
    }

    /// Reads the fields of `from` in the order of the alphabet.
    pub(super) fn read<'scope>(a: &mut Scope<'scope, '_>, from: Value<'scope>, calendar: &Calendar, what: What) -> Result<Self, Error> {
        let mut out = Self::default();
        let time = what.has(What::TIME);
        if what.has(What::DAY) {
            out.day = Self::positive(a, from, "day")?;
        }
        if what.has(What::YEAR) && Self::has_eras(calendar) {
            if let Some(v) = Self::value(a, from, "era")? {
                let era = Temporal::string(a, v, "era")?;
                match TinyAsciiStr::try_from_str(&era) {
                    Ok(era) => out.era = Some(era),
                    Err(_) => return Temporal::range(a, "The calendar does not have this era"),
                }
            }
            out.era_year = Self::whole(a, from, "eraYear")?;
        }
        if time {
            out.time[HOUR] = Self::whole(a, from, "hour")?;
            out.time[MICROSECOND] = Self::whole(a, from, "microsecond")?;
            out.time[MILLISECOND] = Self::whole(a, from, "millisecond")?;
            out.time[MINUTE] = Self::whole(a, from, "minute")?;
        }
        if what.has(What::MONTH) {
            out.month = Self::positive(a, from, "month")?;
            if let Some(v) = Self::value(a, from, "monthCode")? {
                let code = Temporal::string(a, v, "monthCode")?;
                out.month_code = Some(MonthCode::try_from_utf8(code.as_bytes()).map_err(|e| Temporal::error(a, e))?);
            }
        }
        if time {
            out.time[NANOSECOND] = Self::whole(a, from, "nanosecond")?;
        }
        if what.has(What::OFFSET)
            && let Some(v) = Self::value(a, from, "offset")?
        {
            let offset = Temporal::string(a, v, "offset")?;
            out.offset = Some(UtcOffset::from_utf8(offset.as_bytes()).map_err(|e| Temporal::error(a, e))?);
        }
        if time {
            out.time[SECOND] = Self::whole(a, from, "second")?;
        }
        if what.has(What::ZONE_ONLY)
            && let Some(v) = Self::value(a, from, "timeZone")?
        {
            out.zone = Some(Temporal::time_zone(a, v)?);
        }
        if what.has(What::YEAR) {
            out.year = Self::whole(a, from, "year")?;
        }
        Ok(out)
    }

    fn is_empty(&self) -> bool {
        self.era.is_none() && self.month_code.is_none() && self.offset.is_none() && self.zone.is_none() && [self.era_year, self.year, self.month, self.day].iter().chain(&self.time).all(Option::is_none)
    }

    /// Refuses an object without all the fields `what` before any of them is looked at closely.
    pub(super) fn require(&self, a: &Scope<'_, '_>, what: What) -> Result<(), Error> {
        let year = self.year.is_some() || (self.era.is_some() && self.era_year.is_some());
        let month = self.month.is_some() || self.month_code.is_some();
        for (part, there, name) in [(What::YEAR, year, "year"), (What::MONTH, month, "month"), (What::DAY, self.day.is_some(), "day")] {
            if what.has(part) && !there {
                return Temporal::wrong(a, &alloc::format!("The object has no {name}"));
            }
        }
        Ok(())
    }

    /// Makes the year of the ISO calendar one that every date can have, with as many days: the year of a month and day is only asked for that.
    pub(super) fn simple_year(&mut self) {
        const YEARS: (f64, f64) = (1972.0, 1971.0);
        if let Some(year) = &mut self.year {
            let divides = |by: f64| libm::fmod(*year, by) == 0.0;
            *year = if divides(4.0) && (!divides(100.0) || divides(400.0)) { YEARS.0 } else { YEARS.1 };
        }
    }

    /// Reads the fields that the method `with` replaces.
    pub(super) fn replacing<'scope>(a: &mut Scope<'scope, '_>, from: Value<'scope>, calendar: &Calendar, what: What) -> Result<Self, Error> {
        if from.as_object().is_none() {
            return Temporal::wrong(a, "The argument must be an object");
        }
        if !matches!(Temporal::held(from), None | Some(Held::Duration(_) | Held::Instant(_))) {
            return Temporal::wrong(a, "The argument cannot be a date or time of Temporal");
        }
        for name in ["calendar", "timeZone"] {
            if a.get_named(from, name)? != Value::Undefined {
                return Temporal::wrong(a, &alloc::format!("The argument cannot have the property {name}"));
            }
        }
        let out = Self::read(a, from, calendar, what)?;
        if out.is_empty() {
            return Temporal::wrong(a, "The argument has none of the fields to replace");
        }
        Ok(out)
    }

    /// The fields of the date. The calendar limits a month or a day that is too large.
    pub(super) fn calendar_fields(&self, a: &Scope<'_, '_>) -> Result<CalendarFields, Error> {
        if self.month.is_some_and(|m| m < 1.0) || self.day.is_some_and(|d| d < 1.0) {
            return Temporal::range(a, "A field of a date is out of range");
        }
        #[expect(clippy::cast_possible_truncation, reason = "a year too large becomes the largest one, which no calendar has")]
        let year = |x: f64| x as i32;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a month or day too large becomes the largest number, which no calendar has")]
        let small = |x: f64| x as u8;
        Ok(CalendarFields { year: self.year.map(year), month: self.month.map(small), month_code: self.month_code, day: self.day.map(small), era: self.era, era_year: self.era_year.map(year) })
    }

    /// The fields of the time, within their limits.
    pub(super) fn time(&self, a: &Scope<'_, '_>, overflow: Overflow) -> Result<PartialTime, Error> {
        let mut parts = self.time;
        for (part, limit) in parts.iter_mut().zip(LIMITS) {
            if let Some(x) = part {
                if overflow == Overflow::Reject && !(0.0..=limit).contains(x) {
                    return Temporal::range(a, "A field of a time is out of range");
                }
                *x = x.clamp(0.0, limit);
            }
        }
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "within the limits above")]
        let (small, large) = (|x: f64| x as u8, |x: f64| x as u16);
        let [hour, minute, second, millisecond, microsecond, nanosecond] = parts;
        Ok(PartialTime {
            hour: hour.map(small),
            minute: minute.map(small),
            second: second.map(small),
            millisecond: millisecond.map(large),
            microsecond: microsecond.map(large),
            nanosecond: nanosecond.map(large),
        })
    }

    pub(super) fn date_time(&self, a: &Scope<'_, '_>, overflow: Overflow) -> Result<DateTimeFields, Error> {
        Ok(DateTimeFields { calendar_fields: self.calendar_fields(a)?, time: self.time(a, overflow)? })
    }

    pub(super) fn zoned(&self, a: &Scope<'_, '_>, overflow: Overflow) -> Result<ZonedDateTimeFields, Error> {
        Ok(ZonedDateTimeFields { calendar_fields: self.calendar_fields(a)?, time: self.time(a, overflow)?, offset: self.offset })
    }
}
