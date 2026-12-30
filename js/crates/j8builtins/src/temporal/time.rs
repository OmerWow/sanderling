use j8framework::{Error, JsObject, Scope, Value};
use temporal::PlainTime;
use temporal::options::Overflow;

use super::fields::{Fields, What};
use super::{Held, Temporal};
use crate::{Args, Installer};

impl Temporal {
    /// The time that a method is given, with its options where it takes some.
    pub(super) fn plain_time<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, options: Value<'scope>) -> Result<PlainTime, Error> {
        if v.as_object().is_none() {
            let s = Self::text(a, v, "A time")?;
            let time = Self::time_text_of(a, &s)?;
            Self::overflow(a, options)?;
            return Ok(time);
        }
        let time = match Self::held(v) {
            Some(Held::PlainTime(t)) => Some(t),
            Some(Held::PlainDateTime(d)) => Some(d.to_plain_time()),
            Some(Held::ZonedDateTime(z)) => Some(z.to_plain_time()),
            _ => None,
        };
        if let Some(time) = time {
            Self::overflow(a, options)?;
            return Ok(time);
        }
        let fields = Fields::read(a, v, &temporal::Calendar::ISO, What::TIME)?;
        if fields.time(a, Overflow::Constrain)?.is_empty() {
            return Self::wrong(a, "The object has no field of a time");
        }
        let overflow = Self::overflow(a, options)?;
        PlainTime::from_partial(fields.time(a, overflow)?, Some(overflow)).map_err(|e| Self::error(a, e))
    }

    /// The time that a method is given, or nothing.
    pub(super) fn optional_time<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<Option<PlainTime>, Error> {
        if v == Value::Undefined {
            return Ok(None);
        }
        Self::plain_time(a, v, Value::Undefined).map(Some)
    }

    /// Six arguments, from `from` on, as the parts of a time.
    pub(super) fn time_of(a: &Scope<'_, '_>, parts: &[f64]) -> Result<PlainTime, Error> {
        let (hour, minute, second) = (Self::small(a, parts[0])?, Self::small(a, parts[1])?, Self::small(a, parts[2])?);
        PlainTime::try_new(hour, minute, second, Self::small(a, parts[3])?, Self::small(a, parts[4])?, Self::small(a, parts[5])?).map_err(|e| Self::error(a, e))
    }

    fn new_time<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::only_new::<PlainTime>(a)?;
        let parts: [f64; 6] = Self::numbers(a, args, 0)?;
        let time = Self::time_of(a, &parts)?;
        Self::construct(a, Ok(time))
    }

    fn time_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let t = Self::this::<PlainTime>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let shown = Self::shown(a, options)?;
        let text = t.to_ixdtf_string(shown.rounding).map_err(|e| Self::error(a, e))?;
        Ok(a.string(&text).into())
    }
}

impl<'scope> Installer<'_, 'scope> {
    pub(super) fn temporal_time(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<PlainTime>(namespace, Temporal::new_time, 0);
        self.method(
            ctor,
            "from",
            |a, _, args| {
                let t = Temporal::plain_time(a, args.at(0), args.at(1))?;
                Ok(Temporal::make(a, t))
            },
            1,
        );
        self.method(
            ctor,
            "compare",
            |a, _, args| {
                let one = Temporal::plain_time(a, args.at(0), Value::Undefined)?;
                let two = Temporal::plain_time(a, args.at(1), Value::Undefined)?;
                Ok(Temporal::order(one.cmp(&two)))
            },
            2,
        );
        self.getter(proto, "hour", |a, this, _| Ok(f64::from(Temporal::this::<PlainTime>(a, this)?.hour()).into()));
        self.getter(proto, "minute", |a, this, _| Ok(f64::from(Temporal::this::<PlainTime>(a, this)?.minute()).into()));
        self.getter(proto, "second", |a, this, _| Ok(f64::from(Temporal::this::<PlainTime>(a, this)?.second()).into()));
        self.getter(proto, "millisecond", |a, this, _| Ok(f64::from(Temporal::this::<PlainTime>(a, this)?.millisecond()).into()));
        self.getter(proto, "microsecond", |a, this, _| Ok(f64::from(Temporal::this::<PlainTime>(a, this)?.microsecond()).into()));
        self.getter(proto, "nanosecond", |a, this, _| Ok(f64::from(Temporal::this::<PlainTime>(a, this)?.nanosecond()).into()));
        self.method(
            proto,
            "add",
            |a, this, args| {
                let t = Temporal::this::<PlainTime>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                Temporal::answer(a, t.add(&d))
            },
            1,
        );
        self.method(
            proto,
            "subtract",
            |a, this, args| {
                let t = Temporal::this::<PlainTime>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                Temporal::answer(a, t.subtract(&d))
            },
            1,
        );
        self.method(
            proto,
            "with",
            |a, this, args| {
                let t = Temporal::this::<PlainTime>(a, this)?;
                let fields = Fields::replacing(a, args.at(0), &temporal::Calendar::ISO, What::TIME)?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                let made = t.with(fields.time(a, overflow)?, Some(overflow));
                Temporal::answer(a, made)
            },
            1,
        );
        self.method(
            proto,
            "until",
            |a, this, args| {
                let t = Temporal::this::<PlainTime>(a, this)?;
                let other = Temporal::plain_time(a, args.at(0), Value::Undefined)?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, t.until(&other, settings))
            },
            1,
        );
        self.method(
            proto,
            "since",
            |a, this, args| {
                let t = Temporal::this::<PlainTime>(a, this)?;
                let other = Temporal::plain_time(a, args.at(0), Value::Undefined)?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, t.since(&other, settings))
            },
            1,
        );
        self.method(
            proto,
            "round",
            |a, this, args| {
                let t = Temporal::this::<PlainTime>(a, this)?;
                let options = Temporal::rounding(a, args.at(0))?;
                Temporal::answer(a, t.round(options))
            },
            1,
        );
        self.method(
            proto,
            "equals",
            |a, this, args| {
                let t = Temporal::this::<PlainTime>(a, this)?;
                Ok((t == Temporal::plain_time(a, args.at(0), Value::Undefined)?).into())
            },
            1,
        );
        self.method(proto, "toString", Temporal::time_text, 0);
        self.method(proto, "toJSON", |a, this, _| Temporal::time_text(a, this, &[]), 0);
        self.method(proto, "toLocaleString", Temporal::locale_text::<PlainTime>, 0);
    }
}
