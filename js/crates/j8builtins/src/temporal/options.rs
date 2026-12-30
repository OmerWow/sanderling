//! The options that methods of `Temporal` take, read in the order that scripts can see.
use core::str::FromStr;

use j8framework::{Error, Scope, Value, ValueKind};
use temporal::options::{DifferenceSettings, DisplayCalendar, Overflow, RelativeTo, RoundingIncrement, RoundingMode, RoundingOptions, ToStringRoundingOptions, Unit};
use temporal::parsers::Precision;
use temporal::partial::PartialZonedDateTime;

use super::fields::{Fields, What};
use super::{Held, Temporal};
use crate::Args;
use crate::intl::Options;

const MAX_INCREMENT: f64 = 1e9;
const MAX_DIGITS: f64 = 9.0;

/// The options of `toString` for dates and times.
#[derive(Default)]
pub(super) struct Shown {
    pub(super) rounding: ToStringRoundingOptions,
}

impl Temporal {
    /// An option with one of a few names.
    pub(super) fn choice<'scope, T: FromStr>(a: &mut Scope<'scope, '_>, options: Options<'scope>, name: &str) -> Result<Option<T>, Error> {
        let Some(s) = options.text(a, name)? else { return Ok(None) };
        match s.parse() {
            Ok(x) => Ok(Some(x)),
            Err(_) => Self::range(a, &alloc::format!("Value {s} out of range for options property {name}")),
        }
    }

    /// The option `overflow` of the options `v`.
    pub(super) fn overflow<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<Overflow, Error> {
        let options = Options::object(a, v)?;
        Ok(Self::choice(a, options, "overflow")?.unwrap_or(Overflow::Constrain))
    }

    pub(super) fn display_calendar<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>) -> Result<DisplayCalendar, Error> {
        Ok(Self::choice(a, options, "calendarName")?.unwrap_or(DisplayCalendar::Auto))
    }

    fn increment<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>) -> Result<Option<RoundingIncrement>, Error> {
        let v = options.value(a, "roundingIncrement")?;
        if v == Value::Undefined {
            return Ok(None);
        }
        let x = Self::whole(a, v)?;
        if !(1.0..=MAX_INCREMENT).contains(&x) {
            return Self::range(a, "roundingIncrement is out of range");
        }
        RoundingIncrement::try_from(x).map(Some).map_err(|e| Self::error(a, e))
    }

    /// `smallestUnit` can be left out, but not be "auto".
    fn not_auto(a: &Scope<'_, '_>, unit: Option<Unit>) -> Result<Option<Unit>, Error> {
        if unit == Some(Unit::Auto) {
            return Self::range(a, "The unit cannot be auto");
        }
        Ok(unit)
    }

    /// The options of `until` and `since`.
    pub(super) fn difference<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<DifferenceSettings, Error> {
        let options = Options::object(a, v)?;
        let mut settings = DifferenceSettings::default();
        settings.largest_unit = Self::choice(a, options, "largestUnit")?;
        settings.increment = Self::increment(a, options)?;
        settings.rounding_mode = Self::choice(a, options, "roundingMode")?;
        let smallest = Self::choice(a, options, "smallestUnit")?;
        settings.smallest_unit = Self::not_auto(a, smallest)?;
        Ok(settings)
    }

    /// The options that say how to round: an object, or the name of the option `unit` alone.
    pub(super) fn unit_or_options<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, unit: &str) -> Result<Options<'scope>, Error> {
        match v.kind() {
            ValueKind::Undefined => Self::wrong(a, "The method needs a unit or options"),
            ValueKind::String(_) => {
                let o = j8framework::ObjectData { proto: None, ..j8framework::ObjectData::default() }.alloc(a.mc);
                o.define(a.mc, unit, j8framework::Property::hidden(v));
                Options::object(a, o.into())
            }
            _ => Options::object(a, v),
        }
    }

    /// The argument of `round` of every class but `Duration`.
    pub(super) fn rounding<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<RoundingOptions, Error> {
        let options = Self::unit_or_options(a, v, "smallestUnit")?;
        let mut out = RoundingOptions::default();
        out.increment = Self::increment(a, options)?;
        out.rounding_mode = Some(Self::choice(a, options, "roundingMode")?.unwrap_or(RoundingMode::HalfExpand));
        let smallest = Self::choice(a, options, "smallestUnit")?;
        out.smallest_unit = Self::not_auto(a, smallest)?;
        if out.smallest_unit.is_none() {
            return Self::range(a, "smallestUnit is required");
        }
        Ok(out)
    }

    /// The argument of `round` of `Duration`.
    pub(super) fn duration_rounding<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<(RoundingOptions, Option<RelativeTo>), Error> {
        let options = Self::unit_or_options(a, v, "smallestUnit")?;
        let mut out = RoundingOptions::default();
        out.largest_unit = Self::choice(a, options, "largestUnit")?;
        let relative = Self::relative_to(a, options)?;
        out.increment = Self::increment(a, options)?;
        out.rounding_mode = Some(Self::choice(a, options, "roundingMode")?.unwrap_or(RoundingMode::HalfExpand));
        let smallest = Self::choice(a, options, "smallestUnit")?;
        out.smallest_unit = Self::not_auto(a, smallest)?;
        if out.smallest_unit.is_none() && out.largest_unit.is_none() {
            return Self::range(a, "smallestUnit or largestUnit is required");
        }
        Ok((out, relative))
    }

    /// The option `relativeTo`.
    pub(super) fn relative_to<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>) -> Result<Option<RelativeTo>, Error> {
        let v = options.value(a, "relativeTo")?;
        if v == Value::Undefined {
            return Ok(None);
        }
        if v.as_object().is_none() {
            let s = Self::text(a, v, "relativeTo")?;
            Self::checked(a, &s)?;
            return RelativeTo::try_from_str(&s).map(Some).map_err(|e| Self::error(a, e));
        }
        match Self::held(v) {
            Some(Held::PlainDate(d)) => return Ok(Some(d.into())),
            Some(Held::PlainDateTime(d)) => return Ok(Some(d.to_plain_date().into())),
            Some(Held::ZonedDateTime(z)) => return Ok(Some((*z).into())),
            _ => {}
        }
        let calendar = Self::own_calendar(a, v)?;
        let fields = Fields::read(a, v, &calendar, What::DATE.and(What::TIME).and(What::ZONE))?;
        let date = fields.calendar_fields(a)?;
        let made = if fields.zone.is_some() {
            let partial = PartialZonedDateTime { timezone: fields.zone, fields: fields.zoned(a, Overflow::Constrain)?, calendar };
            temporal::ZonedDateTime::from_partial(partial, None, None, None).map(RelativeTo::from)
        } else {
            temporal::PlainDate::from_partial(temporal::partial::PartialDate { calendar_fields: date, calendar }, None).map(RelativeTo::from)
        };
        made.map(Some).map_err(|e| Self::error(a, e))
    }

    /// The option `fractionalSecondDigits`.
    pub(super) fn digits<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>) -> Result<Precision, Error> {
        let v = options.value(a, "fractionalSecondDigits")?;
        match v.kind() {
            ValueKind::Undefined => Ok(Precision::Auto),
            ValueKind::Number(x) => {
                let digits = libm::floor(x);
                if !(0.0..=MAX_DIGITS).contains(&digits) {
                    return Self::range(a, "fractionalSecondDigits is out of range");
                }
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked to be between 0 and 9")]
                Ok(Precision::Digit(digits as u8))
            }
            _ => match a.to_string(v)?.as_str() {
                "auto" => Ok(Precision::Auto),
                _ => Self::range(a, "fractionalSecondDigits must be auto or a number"),
            },
        }
    }

    /// `smallestUnit` of a `toString`: a unit of time below the hour.
    pub(super) fn shown_unit(a: &Scope<'_, '_>, unit: Option<Unit>) -> Result<Option<Unit>, Error> {
        match unit {
            Some(Unit::Auto | Unit::Year | Unit::Month | Unit::Week | Unit::Day | Unit::Hour) => Self::range(a, "smallestUnit is out of range"),
            _ => Ok(unit),
        }
    }

    /// The options of `toString` of a time.
    pub(super) fn shown<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>) -> Result<Shown, Error> {
        let precision = Self::digits(a, options)?;
        let rounding_mode = Self::choice(a, options, "roundingMode")?;
        let smallest = Self::choice(a, options, "smallestUnit")?;
        let smallest_unit = Self::shown_unit(a, smallest)?;
        Ok(Shown { rounding: ToStringRoundingOptions { precision, smallest_unit, rounding_mode } })
    }

    /// The options of a method that takes them at place `i`.
    pub(super) fn options<'scope>(a: &Scope<'scope, '_>, args: &[Value<'scope>], i: usize) -> Result<Options<'scope>, Error> {
        Options::object(a, args.at(i))
    }
}
