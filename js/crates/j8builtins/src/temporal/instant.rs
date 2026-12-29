use j8framework::{Error, JsObject, Scope, Value, ValueKind};
use num_bigint::BigInt;
use num_traits::ToPrimitive;
use temporal::{Instant, TimeZone};

use super::{Held, Temporal};
use crate::{Args, Installer};

impl Temporal {
    /// Nanoseconds since 1970 as an instant can have them. A number too large for the type becomes one that no instant has.
    pub(super) fn nanoseconds<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<i128, Error> {
        Ok(a.to_bigint(v)?.to_i128().unwrap_or(i128::MAX))
    }

    /// The instant that a method is given.
    fn instant<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<Instant, Error> {
        match Self::held(v) {
            Some(Held::Instant(i)) => return Ok(i),
            Some(Held::ZonedDateTime(z)) => return Ok(z.to_instant()),
            _ => {}
        }
        let s = Self::string(a, v, "An instant")?;
        Instant::from_utf8(Self::checked(a, &s)?).map_err(|e| Self::error(a, e))
    }

    fn new_instant<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::only_new::<Instant>(a)?;
        let ns = Self::nanoseconds(a, args.at(0))?;
        Self::construct(a, Instant::try_new(ns))
    }

    fn from_milliseconds<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let ms = Self::integral(a, args.at(0))?;
        #[expect(clippy::cast_possible_truncation, reason = "a number too large becomes the largest, which no instant has")]
        let made = Instant::from_epoch_milliseconds(ms as i64);
        Self::answer(a, made)
    }

    pub(super) fn milliseconds<'scope>(ms: i64) -> Value<'scope> {
        #[expect(clippy::cast_precision_loss, reason = "instants are within ±8.64e15 milliseconds")]
        let ms = ms as f64;
        ms.into()
    }

    fn instant_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let i = Self::this::<Instant>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let precision = Self::digits(a, options)?;
        let rounding_mode = Self::choice(a, options, "roundingMode")?;
        let smallest = Self::choice(a, options, "smallestUnit")?;
        let zone = options.value(a, "timeZone")?;
        let smallest_unit = Self::shown_unit(a, smallest)?;
        let zone: Option<TimeZone> = match zone.kind() {
            ValueKind::Undefined => None,
            _ => Some(Self::time_zone(a, zone)?),
        };
        let text = i.to_ixdtf_string(zone, temporal::options::ToStringRoundingOptions { precision, smallest_unit, rounding_mode }).map_err(|e| Self::error(a, e))?;
        Ok(a.string(&text).into())
    }
}

impl<'scope> Installer<'_, 'scope> {
    pub(super) fn temporal_instant(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<Instant>(namespace, Temporal::new_instant, 1);
        self.method(
            ctor,
            "from",
            |a, _, args| {
                let i = Temporal::instant(a, args.at(0))?;
                Ok(Temporal::make(a, i))
            },
            1,
        );
        self.method(ctor, "fromEpochMilliseconds", Temporal::from_milliseconds, 1);
        self.method(
            ctor,
            "fromEpochNanoseconds",
            |a, _, args| {
                let ns = Temporal::nanoseconds(a, args.at(0))?;
                Temporal::answer(a, Instant::try_new(ns))
            },
            1,
        );
        self.method(
            ctor,
            "compare",
            |a, _, args| {
                let one = Temporal::instant(a, args.at(0))?;
                let two = Temporal::instant(a, args.at(1))?;
                Ok(Temporal::order(one.cmp(&two)))
            },
            2,
        );
        self.getter(proto, "epochMilliseconds", |a, this, _| Ok(Temporal::milliseconds(Temporal::this::<Instant>(a, this)?.epoch_milliseconds())));
        self.getter(proto, "epochNanoseconds", |a, this, _| {
            let i = Temporal::this::<Instant>(a, this)?;
            Ok(a.bigint(BigInt::from(i.as_i128())))
        });
        self.method(
            proto,
            "add",
            |a, this, args| {
                let i = Temporal::this::<Instant>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                Temporal::answer(a, i.add(&d))
            },
            1,
        );
        self.method(
            proto,
            "subtract",
            |a, this, args| {
                let i = Temporal::this::<Instant>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                Temporal::answer(a, i.subtract(&d))
            },
            1,
        );
        self.method(
            proto,
            "until",
            |a, this, args| {
                let i = Temporal::this::<Instant>(a, this)?;
                let other = Temporal::instant(a, args.at(0))?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, i.until(&other, settings))
            },
            1,
        );
        self.method(
            proto,
            "since",
            |a, this, args| {
                let i = Temporal::this::<Instant>(a, this)?;
                let other = Temporal::instant(a, args.at(0))?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, i.since(&other, settings))
            },
            1,
        );
        self.method(
            proto,
            "round",
            |a, this, args| {
                let i = Temporal::this::<Instant>(a, this)?;
                let options = Temporal::rounding(a, args.at(0))?;
                Temporal::answer(a, i.round(options))
            },
            1,
        );
        self.method(
            proto,
            "equals",
            |a, this, args| {
                let i = Temporal::this::<Instant>(a, this)?;
                Ok((i == Temporal::instant(a, args.at(0))?).into())
            },
            1,
        );
        self.method(proto, "toString", Temporal::instant_text, 0);
        self.method(proto, "toJSON", |a, this, _| Temporal::instant_text(a, this, &[]), 0);
        self.method(proto, "toLocaleString", Temporal::locale_text::<Instant>, 0);
        self.method(
            proto,
            "toZonedDateTimeISO",
            |a, this, args| {
                let i = Temporal::this::<Instant>(a, this)?;
                let zone = Temporal::time_zone(a, args.at(0))?;
                Temporal::answer(a, i.to_zoned_date_time_iso(zone))
            },
            1,
        );
    }
}
