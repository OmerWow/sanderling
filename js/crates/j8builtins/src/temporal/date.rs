//! The dates without a time zone: `PlainDate`, `PlainDateTime`, `PlainYearMonth` and `PlainMonthDay`.
use j8framework::{Error, JsObject, Scope, Value};
use temporal::options::{Disambiguation, Overflow};
use temporal::parsers::intermediates::{ParsedDate, ParsedDateTime};
use temporal::partial::{PartialDate, PartialDateTime, PartialYearMonth};
use temporal::{Calendar, PlainDate, PlainDateTime, PlainMonthDay, PlainYearMonth};

use super::fields::{Fields, What};
use super::{Held, Temporal};
use crate::{Args, Installer};

/// The getters that classes of dates share, by groups.
macro_rules! dated {
    ($me:ident, $proto:ident, $class:ty, $($group:ident)*) => {
        $(dated!(@$group $me, $proto, $class);)*
    };
    (@number $me:ident, $proto:ident, $class:ty, $($name:literal $f:ident),*) => {
        $($me.getter($proto, $name, |a, this, _| Ok(f64::from(Temporal::this::<$class>(a, this)?.$f()).into()));)*
    };
    (@perhaps $me:ident, $proto:ident, $class:ty, $($name:literal $f:ident),*) => {
        $($me.getter($proto, $name, |a, this, _| Ok(Temporal::this::<$class>(a, this)?.$f().map_or(Value::Undefined, |x| f64::from(x).into())));)*
    };
    (@calendar $me:ident, $proto:ident, $class:ty) => {
        $me.getter($proto, "calendarId", |a, this, _| {
            let id = Temporal::this::<$class>(a, this)?.calendar().identifier();
            Ok(a.string(id).into())
        });
        $me.getter($proto, "monthCode", |a, this, _| {
            let code = Temporal::this::<$class>(a, this)?.month_code();
            Ok(a.string(code.as_str()).into())
        });
    };
    (@date $me:ident, $proto:ident, $class:ty) => {
        dated!(@number $me, $proto, $class, "day" day);
    };
    (@week $me:ident, $proto:ident, $class:ty) => {
        dated!(@number $me, $proto, $class, "dayOfWeek" day_of_week, "dayOfYear" day_of_year, "daysInWeek" days_in_week);
        dated!(@perhaps $me, $proto, $class, "weekOfYear" week_of_year, "yearOfWeek" year_of_week);
    };
    (@year $me:ident, $proto:ident, $class:ty) => {
        dated!(@number $me, $proto, $class, "year" year, "month" month, "daysInMonth" days_in_month, "daysInYear" days_in_year, "monthsInYear" months_in_year);
        dated!(@perhaps $me, $proto, $class, "eraYear" era_year);
        $me.getter($proto, "era", |a, this, _| {
            let era = Temporal::this::<$class>(a, this)?.era();
            Ok(era.map_or(Value::Undefined, |era| a.string(era.as_str()).into()))
        });
        $me.getter($proto, "inLeapYear", |a, this, _| Ok(Temporal::this::<$class>(a, this)?.in_leap_year().into()));
    };
    (@time $me:ident, $proto:ident, $class:ty) => {
        dated!(@number $me, $proto, $class, "hour" hour, "minute" minute, "second" second, "millisecond" millisecond, "microsecond" microsecond, "nanosecond" nanosecond);
    };
}

pub(super) use dated;

/// The methods `add`, `subtract`, `until` and `since` of the class `$class`, whose argument `$read` reads.
macro_rules! arithmetic {
    ($me:ident, $proto:ident, $class:ty, $read:expr, $overflow:expr) => {
        $me.method(
            $proto,
            "add",
            |a, this, args| {
                let x = Temporal::this::<$class>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                Temporal::answer(a, x.add(&d, $overflow(overflow)))
            },
            1,
        );
        $me.method(
            $proto,
            "subtract",
            |a, this, args| {
                let x = Temporal::this::<$class>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                Temporal::answer(a, x.subtract(&d, $overflow(overflow)))
            },
            1,
        );
        $me.method(
            $proto,
            "until",
            |a, this, args| {
                let x = Temporal::this::<$class>(a, this)?;
                let other = $read(a, args.at(0), Value::Undefined)?;
                Temporal::same_calendar(a, x.calendar(), other.calendar())?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, x.until(&other, settings))
            },
            1,
        );
        $me.method(
            $proto,
            "since",
            |a, this, args| {
                let x = Temporal::this::<$class>(a, this)?;
                let other = $read(a, args.at(0), Value::Undefined)?;
                Temporal::same_calendar(a, x.calendar(), other.calendar())?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, x.since(&other, settings))
            },
            1,
        );
    };
}

/// `from`, `equals`, and the methods that make text of the class `$class`.
macro_rules! common {
    ($me:ident, $ctor:ident, $proto:ident, $class:ty, $read:expr, $text:expr) => {
        $me.method(
            $ctor,
            "from",
            |a, _, args| {
                let x = $read(a, args.at(0), args.at(1))?;
                Ok(Temporal::make(a, x))
            },
            1,
        );
        $me.method(
            $proto,
            "equals",
            |a, this, args| {
                let x = Temporal::this::<$class>(a, this)?;
                Ok((x == $read(a, args.at(0), Value::Undefined)?).into())
            },
            1,
        );
        $me.method($proto, "toString", $text, 0);
        $me.method($proto, "toJSON", |a, this, _| $text(a, this, &[]), 0);
        $me.method($proto, "toLocaleString", Temporal::locale_text::<$class>, 0);
    };
}

impl Temporal {
    fn same_calendar(a: &Scope<'_, '_>, one: &Calendar, two: &Calendar) -> Result<(), Error> {
        if one.identifier() != two.identifier() {
            return Self::range(a, "The calendars are different");
        }
        Ok(())
    }

    /// The date that a method is given, with its options where it takes some.
    fn date<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, options: Value<'scope>) -> Result<PlainDate, Error> {
        if v.as_object().is_none() {
            let s = Self::text(a, v, "A date")?;
            let parsed = ParsedDate::from_utf8(Self::checked(a, &s)?).map_err(|e| Self::error(a, e))?;
            Self::overflow(a, options)?;
            return PlainDate::from_parsed(parsed).map_err(|e| Self::error(a, e));
        }
        let date = match Self::held(v) {
            Some(Held::PlainDate(d)) => Some(d),
            Some(Held::PlainDateTime(d)) => Some(d.to_plain_date()),
            Some(Held::ZonedDateTime(z)) => Some(z.to_plain_date()),
            _ => None,
        };
        if let Some(date) = date {
            Self::overflow(a, options)?;
            return Ok(date);
        }
        let calendar = Self::own_calendar(a, v)?;
        let fields = Fields::read(a, v, &calendar, What::DATE)?;
        let overflow = Self::overflow(a, options)?;
        fields.require(a, What::DATE)?;
        PlainDate::from_partial(PartialDate { calendar_fields: fields.calendar_fields(a)?, calendar }, Some(overflow)).map_err(|e| Self::error(a, e))
    }

    fn date_time<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, options: Value<'scope>) -> Result<PlainDateTime, Error> {
        if v.as_object().is_none() {
            let s = Self::text(a, v, "A date and time")?;
            let parsed = ParsedDateTime::from_utf8(Self::checked(a, &s)?).map_err(|e| Self::error(a, e))?;
            Self::overflow(a, options)?;
            return PlainDateTime::from_parsed(parsed).map_err(|e| Self::error(a, e));
        }
        let made = match Self::held(v) {
            Some(Held::PlainDateTime(d)) => Some(Ok(d)),
            Some(Held::PlainDate(d)) => Some(d.to_plain_date_time(None)),
            Some(Held::ZonedDateTime(z)) => Some(Ok(z.to_plain_date_time())),
            _ => None,
        };
        if let Some(made) = made {
            Self::overflow(a, options)?;
            return made.map_err(|e| Self::error(a, e));
        }
        let calendar = Self::own_calendar(a, v)?;
        let fields = Fields::read(a, v, &calendar, What::DATE.and(What::TIME))?;
        let overflow = Self::overflow(a, options)?;
        fields.require(a, What::DATE)?;
        PlainDateTime::from_partial(PartialDateTime { fields: fields.date_time(a, overflow)?, calendar }, Some(overflow)).map_err(|e| Self::error(a, e))
    }

    fn year_month<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, options: Value<'scope>) -> Result<PlainYearMonth, Error> {
        if v.as_object().is_none() {
            let s = Self::text(a, v, "A year and month")?;
            let parsed = ParsedDate::year_month_from_utf8(Self::checked(a, &s)?).map_err(|e| Self::error(a, e))?;
            Self::overflow(a, options)?;
            return PlainYearMonth::from_parsed(parsed).map_err(|e| Self::error(a, e));
        }
        if let Some(x) = Self::get(v) {
            Self::overflow(a, options)?;
            return Ok(x);
        }
        let calendar = Self::own_calendar(a, v)?;
        let fields = Fields::read(a, v, &calendar, What::YEAR.and(What::MONTH))?;
        let overflow = Self::overflow(a, options)?;
        fields.require(a, What::YEAR.and(What::MONTH))?;
        PlainYearMonth::from_partial(PartialYearMonth { calendar_fields: fields.calendar_fields(a)?.into(), calendar }, Some(overflow)).map_err(|e| Self::error(a, e))
    }

    fn month_day<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, options: Value<'scope>) -> Result<PlainMonthDay, Error> {
        if v.as_object().is_none() {
            let s = Self::text(a, v, "A month and day")?;
            let parsed = ParsedDate::month_day_from_utf8(Self::checked(a, &s)?).map_err(|e| Self::error(a, e))?;
            Self::overflow(a, options)?;
            return PlainMonthDay::from_parsed(parsed).map_err(|e| Self::error(a, e));
        }
        if let Some(x) = Self::get(v) {
            Self::overflow(a, options)?;
            return Ok(x);
        }
        let calendar = Self::own_calendar(a, v)?;
        let mut fields = Fields::read(a, v, &calendar, What::DATE)?;
        let overflow = Self::overflow(a, options)?;
        fields.require(a, What::DAY)?;
        if calendar.is_iso() {
            fields.simple_year();
        }
        PlainMonthDay::from_partial(PartialDate { calendar_fields: fields.calendar_fields(a)?, calendar }, Some(overflow)).map_err(|e| Self::error(a, e))
    }

    #[expect(clippy::cast_possible_truncation, reason = "a year too large becomes the largest one, which no date has")]
    fn year(x: f64) -> i32 {
        x as i32
    }

    fn new_date<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::only_new::<PlainDate>(a)?;
        let [year, month, day] = Self::numbers(a, args, 3)?;
        let calendar = Self::named_calendar(a, args.at(3))?;
        let made = PlainDate::try_new(Self::year(year), Self::small(a, month)?, Self::small(a, day)?, calendar);
        Self::construct(a, made)
    }

    fn new_date_time<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::only_new::<PlainDateTime>(a)?;
        let parts: [f64; 9] = Self::numbers(a, args, 3)?;
        let calendar = Self::named_calendar(a, args.at(9))?;
        let time = Self::time_of(a, &parts[3..])?;
        let made = PlainDateTime::try_new(
            Self::year(parts[0]),
            Self::small(a, parts[1])?,
            Self::small(a, parts[2])?,
            time.hour(),
            time.minute(),
            time.second(),
            time.millisecond(),
            time.microsecond(),
            time.nanosecond(),
            calendar,
        );
        Self::construct(a, made)
    }

    fn new_year_month<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::only_new::<PlainYearMonth>(a)?;
        let [year, month] = Self::numbers(a, args, 2)?;
        let calendar = Self::named_calendar(a, args.at(2))?;
        let day = match args.at(3) {
            v if v == Value::Undefined => 1.0,
            v => Self::whole(a, v)?,
        };
        let made = PlainYearMonth::try_new(Self::year(year), Self::small(a, month)?, Some(Self::small(a, day)?), calendar);
        Self::construct(a, made)
    }

    fn new_month_day<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        const LEAP_YEAR: f64 = 1972.0;
        Self::only_new::<PlainMonthDay>(a)?;
        let [month, day] = Self::numbers(a, args, 2)?;
        let calendar = Self::named_calendar(a, args.at(2))?;
        let year = match args.at(3) {
            v if v == Value::Undefined => LEAP_YEAR,
            v => Self::whole(a, v)?,
        };
        let made = PlainMonthDay::new_with_overflow(Self::small(a, month)?, Self::small(a, day)?, calendar, Overflow::Reject, Some(Self::year(year)));
        Self::construct(a, made)
    }

    fn date_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let x = Self::this::<PlainDate>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let calendar = Self::display_calendar(a, options)?;
        Ok(a.string(&x.to_ixdtf_string(calendar)).into())
    }

    fn year_month_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let x = Self::this::<PlainYearMonth>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let calendar = Self::display_calendar(a, options)?;
        Ok(a.string(&x.to_ixdtf_string(calendar)).into())
    }

    fn month_day_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let x = Self::this::<PlainMonthDay>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let calendar = Self::display_calendar(a, options)?;
        Ok(a.string(&x.to_ixdtf_string(calendar)).into())
    }

    fn date_time_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let x = Self::this::<PlainDateTime>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let calendar = Self::display_calendar(a, options)?;
        let shown = Self::shown(a, options)?;
        let text = x.to_ixdtf_string(shown.rounding, calendar).map_err(|e| Self::error(a, e))?;
        Ok(a.string(&text).into())
    }

    /// `PlainDate.prototype.toZonedDateTime`.
    fn date_to_zoned<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let x = Self::this::<PlainDate>(a, this)?;
        let item = args.at(0);
        let (mut zone, mut time) = (item, Value::Undefined);
        if item.as_object().is_some() && Self::get::<temporal::ZonedDateTime>(item).is_none() {
            let given = a.get_named(item, "timeZone")?;
            if given != Value::Undefined {
                zone = given;
                Self::time_zone(a, zone)?;
                time = a.get_named(item, "plainTime")?;
            }
        }
        let zone = Self::time_zone(a, zone)?;
        let time = Self::optional_time(a, time)?;
        Self::answer(a, x.to_zoned_date_time(zone, time))
    }

    /// The fields `what` of the object at the first place, to make a whole date.
    fn completing<'scope>(a: &mut Scope<'scope, '_>, args: &[Value<'scope>], calendar: &Calendar, what: What) -> Result<temporal::fields::CalendarFields, Error> {
        if args.at(0).as_object().is_none() {
            return Self::wrong(a, "The argument must be an object");
        }
        let fields = Fields::read(a, args.at(0), calendar, what)?;
        fields.calendar_fields(a)
    }
}

impl<'scope> Installer<'_, 'scope> {
    pub(super) fn temporal_dates(&self, namespace: JsObject<'scope>) {
        self.temporal_date(namespace);
        self.temporal_date_time(namespace);
        self.temporal_year_month(namespace);
        self.temporal_month_day(namespace);
    }

    fn temporal_date(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<PlainDate>(namespace, Temporal::new_date, 3);
        common!(self, ctor, proto, PlainDate, Temporal::date, Temporal::date_text);
        dated!(self, proto, PlainDate, calendar date week year);
        arithmetic!(self, proto, PlainDate, Temporal::date, Some);
        self.method(
            ctor,
            "compare",
            |a, _, args| {
                let one = Temporal::date(a, args.at(0), Value::Undefined)?;
                let two = Temporal::date(a, args.at(1), Value::Undefined)?;
                Ok(Temporal::order(one.compare_iso(&two)))
            },
            2,
        );
        self.method(
            proto,
            "with",
            |a, this, args| {
                let x = Temporal::this::<PlainDate>(a, this)?;
                let fields = Fields::replacing(a, args.at(0), x.calendar(), What::DATE)?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                let made = x.with(fields.calendar_fields(a)?, Some(overflow));
                Temporal::answer(a, made)
            },
            1,
        );
        self.method(
            proto,
            "withCalendar",
            |a, this, args| {
                let x = Temporal::this::<PlainDate>(a, this)?;
                let calendar = Temporal::calendar(a, args.at(0))?;
                Ok(Temporal::make(a, x.with_calendar(calendar)))
            },
            1,
        );
        self.method(
            proto,
            "toPlainDateTime",
            |a, this, args| {
                let x = Temporal::this::<PlainDate>(a, this)?;
                let time = Temporal::optional_time(a, args.at(0))?;
                Temporal::answer(a, x.to_plain_date_time(time))
            },
            0,
        );
        self.method(proto, "toZonedDateTime", Temporal::date_to_zoned, 1);
        self.method(
            proto,
            "toPlainYearMonth",
            |a, this, _| {
                let made = Temporal::this::<PlainDate>(a, this)?.to_plain_year_month();
                Temporal::answer(a, made)
            },
            0,
        );
        self.method(
            proto,
            "toPlainMonthDay",
            |a, this, _| {
                let made = Temporal::this::<PlainDate>(a, this)?.to_plain_month_day();
                Temporal::answer(a, made)
            },
            0,
        );
    }

    fn temporal_date_time(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<PlainDateTime>(namespace, Temporal::new_date_time, 3);
        common!(self, ctor, proto, PlainDateTime, Temporal::date_time, Temporal::date_time_text);
        dated!(self, proto, PlainDateTime, calendar date week year time);
        arithmetic!(self, proto, PlainDateTime, Temporal::date_time, Some);
        self.method(
            ctor,
            "compare",
            |a, _, args| {
                let one = Temporal::date_time(a, args.at(0), Value::Undefined)?;
                let two = Temporal::date_time(a, args.at(1), Value::Undefined)?;
                Ok(Temporal::order(one.compare_iso(&two)))
            },
            2,
        );
        self.method(
            proto,
            "with",
            |a, this, args| {
                let x = Temporal::this::<PlainDateTime>(a, this)?;
                let fields = Fields::replacing(a, args.at(0), x.calendar(), What::DATE.and(What::TIME))?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                let made = x.with(fields.date_time(a, overflow)?, Some(overflow));
                Temporal::answer(a, made)
            },
            1,
        );
        self.method(
            proto,
            "withPlainTime",
            |a, this, args| {
                let x = Temporal::this::<PlainDateTime>(a, this)?;
                let time = Temporal::optional_time(a, args.at(0))?;
                Temporal::answer(a, x.with_time(time))
            },
            0,
        );
        self.method(
            proto,
            "withCalendar",
            |a, this, args| {
                let x = Temporal::this::<PlainDateTime>(a, this)?;
                let calendar = Temporal::calendar(a, args.at(0))?;
                Ok(Temporal::make(a, x.with_calendar(calendar)))
            },
            1,
        );
        self.method(
            proto,
            "round",
            |a, this, args| {
                let x = Temporal::this::<PlainDateTime>(a, this)?;
                let options = Temporal::rounding(a, args.at(0))?;
                Temporal::answer(a, x.round(options))
            },
            1,
        );
        self.method(
            proto,
            "toZonedDateTime",
            |a, this, args| {
                let x = Temporal::this::<PlainDateTime>(a, this)?;
                let zone = Temporal::time_zone(a, args.at(0))?;
                let options = Temporal::options(a, args, 1)?;
                let disambiguation = Temporal::choice(a, options, "disambiguation")?.unwrap_or(Disambiguation::Compatible);
                Temporal::answer(a, x.to_zoned_date_time(zone, disambiguation))
            },
            1,
        );
        self.method(
            proto,
            "toPlainDate",
            |a, this, _| {
                let x = Temporal::this::<PlainDateTime>(a, this)?;
                Ok(Temporal::make(a, x.to_plain_date()))
            },
            0,
        );
        self.method(
            proto,
            "toPlainTime",
            |a, this, _| {
                let x = Temporal::this::<PlainDateTime>(a, this)?;
                Ok(Temporal::make(a, x.to_plain_time()))
            },
            0,
        );
    }

    fn temporal_year_month(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<PlainYearMonth>(namespace, Temporal::new_year_month, 2);
        common!(self, ctor, proto, PlainYearMonth, Temporal::year_month, Temporal::year_month_text);
        dated!(self, proto, PlainYearMonth, calendar year);
        arithmetic!(self, proto, PlainYearMonth, Temporal::year_month, core::convert::identity);
        self.method(
            ctor,
            "compare",
            |a, _, args| {
                let one = Temporal::year_month(a, args.at(0), Value::Undefined)?;
                let two = Temporal::year_month(a, args.at(1), Value::Undefined)?;
                Ok(Temporal::order(one.compare_iso(&two)))
            },
            2,
        );
        self.method(
            proto,
            "with",
            |a, this, args| {
                let x = Temporal::this::<PlainYearMonth>(a, this)?;
                let fields = Fields::replacing(a, args.at(0), x.calendar(), What::YEAR.and(What::MONTH))?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                let made = x.with(fields.calendar_fields(a)?.into(), Some(overflow));
                Temporal::answer(a, made)
            },
            1,
        );
        self.method(
            proto,
            "toPlainDate",
            |a, this, args| {
                let x = Temporal::this::<PlainYearMonth>(a, this)?;
                let fields = Temporal::completing(a, args, x.calendar(), What::DAY)?;
                Temporal::answer(a, x.to_plain_date(Some(fields)))
            },
            1,
        );
    }

    fn temporal_month_day(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<PlainMonthDay>(namespace, Temporal::new_month_day, 2);
        common!(self, ctor, proto, PlainMonthDay, Temporal::month_day, Temporal::month_day_text);
        dated!(self, proto, PlainMonthDay, calendar date);
        self.method(
            proto,
            "with",
            |a, this, args| {
                let x = Temporal::this::<PlainMonthDay>(a, this)?;
                let mut fields = Fields::replacing(a, args.at(0), x.calendar(), What::DATE)?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                if x.calendar().is_iso() {
                    fields.simple_year();
                }
                let made = x.with(fields.calendar_fields(a)?, Some(overflow));
                Temporal::answer(a, made)
            },
            1,
        );
        self.method(
            proto,
            "toPlainDate",
            |a, this, args| {
                let x = Temporal::this::<PlainMonthDay>(a, this)?;
                let fields = Temporal::completing(a, args, x.calendar(), What::YEAR)?;
                Temporal::answer(a, x.to_plain_date(Some(fields)))
            },
            1,
        );
    }
}
