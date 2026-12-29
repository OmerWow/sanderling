use j8framework::{Error, JsObject, Scope, Value};
use temporal::options::{ToStringRoundingOptions, Unit};
use temporal::{Duration, Sign};

use super::Temporal;
use crate::intl::DurationFormats;
use crate::{Args, Installer};

const PARTS: usize = 10;
/// The parts of a duration in the order of the alphabet, each with its place from years to nanoseconds.
const ORDER: [(&str, usize); PARTS] = [
    ("days", 3),
    ("hours", 4),
    ("microseconds", 8),
    ("milliseconds", 7),
    ("minutes", 5),
    ("months", 1),
    ("nanoseconds", 9),
    ("seconds", 6),
    ("weeks", 2),
    ("years", 0),
];

impl Temporal {
    #[expect(clippy::cast_possible_truncation, reason = "a part too large becomes the largest number, which no duration has")]
    fn duration_of(a: &Scope<'_, '_>, parts: [f64; PARTS]) -> Result<Duration, Error> {
        let [years, months, weeks, days, hours, minutes, seconds, milliseconds, microseconds, nanoseconds] = parts;
        let whole = |x: f64| x as i64;
        Duration::new(whole(years), whole(months), whole(weeks), whole(days), whole(hours), whole(minutes), whole(seconds), whole(milliseconds), microseconds as i128, nanoseconds as i128)
            .map_err(|e| Self::error(a, e))
    }

    #[expect(clippy::cast_precision_loss, reason = "a duration holds only what numbers of scripts can")]
    pub(crate) fn parts(d: &Duration) -> [f64; PARTS] {
        [
            d.years() as f64,
            d.months() as f64,
            d.weeks() as f64,
            d.days() as f64,
            d.hours() as f64,
            d.minutes() as f64,
            d.seconds() as f64,
            d.milliseconds() as f64,
            d.microseconds() as f64,
            d.nanoseconds() as f64,
        ]
    }

    /// Replaces the parts that the object `from` has.
    fn replace_parts<'scope>(a: &mut Scope<'scope, '_>, from: Value<'scope>, parts: &mut [f64; PARTS]) -> Result<(), Error> {
        if from.as_object().is_none() {
            return Self::wrong(a, "A duration must be an object or a string");
        }
        let mut any = false;
        for (name, place) in ORDER {
            let v = a.get_named(from, name)?;
            if v != Value::Undefined {
                any = true;
                parts[place] = Self::integral(a, v)?;
            }
        }
        if !any {
            return Self::wrong(a, "The object has no part of a duration");
        }
        Ok(())
    }

    /// The duration that a method is given.
    pub(crate) fn duration<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<Duration, Error> {
        if let Some(d) = Self::get(v) {
            return Ok(d);
        }
        if v.as_object().is_none() {
            let s = Self::text(a, v, "A duration")?;
            return Self::duration_text_of(&s).map_err(|e| Self::error(a, e));
        }
        let mut parts = [0.0; PARTS];
        Self::replace_parts(a, v, &mut parts)?;
        Self::duration_of(a, parts)
    }

    fn new_duration<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::only_new::<Duration>(a)?;
        let mut parts = [0.0; PARTS];
        for (i, part) in parts.iter_mut().enumerate() {
            let v = args.at(i);
            if v != Value::Undefined {
                *part = Self::integral(a, v)?;
            }
        }
        let made = Self::duration_of(a, parts)?;
        Self::construct(a, Ok(made))
    }

    fn duration_with<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let d = Self::this::<Duration>(a, this)?;
        let mut parts = Self::parts(&d);
        Self::replace_parts(a, args.at(0), &mut parts)?;
        let made = Self::duration_of(a, parts)?;
        Ok(Self::make(a, made))
    }

    fn duration_compare<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let one = Self::duration(a, args.at(0))?;
        let two = Self::duration(a, args.at(1))?;
        let options = Self::options(a, args, 2)?;
        let relative = Self::relative_to(a, options)?;
        one.compare(&two, relative).map(Self::order).map_err(|e| Self::error(a, e))
    }

    fn duration_total<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let d = Self::this::<Duration>(a, this)?;
        let options = Self::unit_or_options(a, args.at(0), "unit")?;
        let relative = Self::relative_to(a, options)?;
        let unit = match Self::choice(a, options, "unit")? {
            None | Some(Unit::Auto) => return Self::range(a, "The option unit is required"),
            Some(unit) => unit,
        };
        d.total(unit, relative).map(|x| x.as_inner().into()).map_err(|e| Self::error(a, e))
    }

    fn duration_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let d = Self::this::<Duration>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let precision = Self::digits(a, options)?;
        let rounding_mode = Self::choice(a, options, "roundingMode")?;
        let smallest = Self::choice(a, options, "smallestUnit")?;
        let smallest_unit = Self::shown_unit(a, smallest)?;
        if smallest_unit == Some(Unit::Minute) {
            return Self::range(a, "smallestUnit is out of range");
        }
        let text = d.as_temporal_string(ToStringRoundingOptions { precision, smallest_unit, rounding_mode }).map_err(|e| Self::error(a, e))?;
        Ok(a.string(&text).into())
    }

    fn duration_plain_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::duration_text(a, this, &[])
    }

    /// The parts from years to nanoseconds.
    pub(crate) fn duration_parts(v: Value<'_>) -> Option<[f64; PARTS]> {
        Self::get::<Duration>(v).as_ref().map(Self::parts)
    }

    fn duration_part<'scope, const PLACE: usize>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let d = Self::this::<Duration>(a, this)?;
        Ok(Self::parts(&d)[PLACE].into())
    }
}

impl<'scope> Installer<'_, 'scope> {
    pub(super) fn temporal_duration(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<Duration>(namespace, Temporal::new_duration, 0);
        self.method(
            ctor,
            "from",
            |a, _, args| {
                let d = Temporal::duration(a, args.at(0))?;
                Ok(Temporal::make(a, d))
            },
            1,
        );
        self.method(ctor, "compare", Temporal::duration_compare, 2);
        self.getter(proto, "years", Temporal::duration_part::<0>);
        self.getter(proto, "months", Temporal::duration_part::<1>);
        self.getter(proto, "weeks", Temporal::duration_part::<2>);
        self.getter(proto, "days", Temporal::duration_part::<3>);
        self.getter(proto, "hours", Temporal::duration_part::<4>);
        self.getter(proto, "minutes", Temporal::duration_part::<5>);
        self.getter(proto, "seconds", Temporal::duration_part::<6>);
        self.getter(proto, "milliseconds", Temporal::duration_part::<7>);
        self.getter(proto, "microseconds", Temporal::duration_part::<8>);
        self.getter(proto, "nanoseconds", Temporal::duration_part::<9>);
        self.getter(proto, "sign", |a, this, _| {
            Ok(match Temporal::this::<Duration>(a, this)?.sign() {
                Sign::Positive => 1.0,
                Sign::Zero => 0.0,
                Sign::Negative => -1.0,
            }
            .into())
        });
        self.getter(proto, "blank", |a, this, _| Ok(Temporal::this::<Duration>(a, this)?.is_zero().into()));
        self.method(proto, "with", Temporal::duration_with, 1);
        self.method(
            proto,
            "negated",
            |a, this, _| {
                let d = Temporal::this::<Duration>(a, this)?;
                Ok(Temporal::make(a, d.negated()))
            },
            0,
        );
        self.method(
            proto,
            "abs",
            |a, this, _| {
                let d = Temporal::this::<Duration>(a, this)?;
                Ok(Temporal::make(a, d.abs()))
            },
            0,
        );
        self.method(
            proto,
            "add",
            |a, this, args| {
                let d = Temporal::this::<Duration>(a, this)?;
                let other = Temporal::duration(a, args.at(0))?;
                Temporal::answer(a, d.add(&other))
            },
            1,
        );
        self.method(
            proto,
            "subtract",
            |a, this, args| {
                let d = Temporal::this::<Duration>(a, this)?;
                let other = Temporal::duration(a, args.at(0))?;
                Temporal::answer(a, d.subtract(&other))
            },
            1,
        );
        self.method(
            proto,
            "round",
            |a, this, args| {
                let d = Temporal::this::<Duration>(a, this)?;
                let (options, relative) = Temporal::duration_rounding(a, args.at(0))?;
                Temporal::answer(a, d.round(options, relative))
            },
            1,
        );
        self.method(proto, "total", Temporal::duration_total, 1);
        self.method(proto, "toString", Temporal::duration_text, 0);
        self.method(proto, "toJSON", Temporal::duration_plain_text, 0);
        self.method(
            proto,
            "toLocaleString",
            |a, this, args| {
                Temporal::this::<Duration>(a, this)?;
                DurationFormats::temporal_text(a, this, args)
            },
            0,
        );
    }
}
