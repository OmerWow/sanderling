use j8framework::{Error, JsObject, Scope, Value};
use num_bigint::BigInt;
use temporal::options::{Disambiguation, DisplayOffset, DisplayTimeZone, OffsetDisambiguation, Overflow};
use temporal::parsers::intermediates::ParsedZonedDateTime;
use temporal::partial::PartialZonedDateTime;
use temporal::provider::TransitionDirection;
use temporal::{Calendar, TimeZone, ZonedDateTime};

use super::date::dated;
use super::fields::{Fields, What};
use super::Temporal;
use crate::intl::Options;
use crate::{Args, Installer};

/// The options of `from` and `with`.
struct Doubts {
    disambiguation: Disambiguation,
    offset: OffsetDisambiguation,
    overflow: Overflow,
}

impl Doubts {
    fn read<'scope>(a: &mut Scope<'scope, '_>, options: Value<'scope>, offset: OffsetDisambiguation) -> Result<Self, Error> {
        let options = Options::object(a, options)?;
        Ok(Self {
            disambiguation: Temporal::choice(a, options, "disambiguation")?.unwrap_or(Disambiguation::Compatible),
            offset: Temporal::choice(a, options, "offset")?.unwrap_or(offset),
            overflow: Temporal::choice(a, options, "overflow")?.unwrap_or(Overflow::Constrain),
        })
    }
}

impl Temporal {
    /// The date with a time zone that a method is given, with its options where it takes some.
    fn zoned<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, options: Value<'scope>) -> Result<ZonedDateTime, Error> {
        if v.as_object().is_none() {
            let s = Self::text(a, v, "A date with a time zone")?;
            let parsed = ParsedZonedDateTime::from_utf8(Self::checked(a, &s)?).map_err(|e| Self::error(a, e))?;
            let doubts = Doubts::read(a, options, OffsetDisambiguation::Reject)?;
            return ZonedDateTime::from_parsed(parsed, doubts.disambiguation, doubts.offset).map_err(|e| Self::error(a, e));
        }
        if let Some(z) = Self::get(v) {
            Doubts::read(a, options, OffsetDisambiguation::Reject)?;
            return Ok(z);
        }
        let calendar = Self::own_calendar(a, v)?;
        let fields = Fields::read(a, v, &calendar, What::DATE.and(What::TIME).and(What::ZONE))?;
        if fields.zone.is_none() {
            return Self::wrong(a, "The object has no time zone");
        }
        let doubts = Doubts::read(a, options, OffsetDisambiguation::Reject)?;
        fields.require(a, What::DATE)?;
        let partial = PartialZonedDateTime { timezone: fields.zone, fields: fields.zoned(a, doubts.overflow)?, calendar };
        ZonedDateTime::from_partial(partial, Some(doubts.overflow), Some(doubts.disambiguation), Some(doubts.offset)).map_err(|e| Self::error(a, e))
    }

    fn new_zoned<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::only_new::<ZonedDateTime>(a)?;
        let ns = Self::nanoseconds(a, args.at(0))?;
        if let Err(e) = temporal::Instant::try_new(ns) {
            return Err(Self::error(a, e));
        }
        let zone = Self::text(a, args.at(1), "A time zone")?;
        let zone = TimeZone::try_from_identifier_str(&zone).map_err(|e| Self::error(a, e))?;
        let calendar: Calendar = Self::named_calendar(a, args.at(2))?;
        Self::construct(a, ZonedDateTime::try_new(ns, zone, calendar))
    }

    fn zoned_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let z = Self::this::<ZonedDateTime>(a, this)?;
        let options = Self::options(a, args, 0)?;
        let calendar = Self::display_calendar(a, options)?;
        let precision = Self::digits(a, options)?;
        let offset = Self::choice(a, options, "offset")?.unwrap_or(DisplayOffset::Auto);
        let rounding_mode = Self::choice(a, options, "roundingMode")?;
        let smallest = Self::choice(a, options, "smallestUnit")?;
        let zone = Self::choice(a, options, "timeZoneName")?.unwrap_or(DisplayTimeZone::Auto);
        let smallest_unit = Self::shown_unit(a, smallest)?;
        let rounding = temporal::options::ToStringRoundingOptions { precision, smallest_unit, rounding_mode };
        let text = z.to_ixdtf_string(offset, zone, calendar, rounding).map_err(|e| Self::error(a, e))?;
        Ok(a.string(&text).into())
    }

    fn transition<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let z = Self::this::<ZonedDateTime>(a, this)?;
        let options = Self::unit_or_options(a, args.at(0), "direction")?;
        let Some(direction) = Self::choice::<TransitionDirection>(a, options, "direction")? else {
            return Self::range(a, "The option direction is required");
        };
        match z.get_time_zone_transition(direction).map_err(|e| Self::error(a, e))? {
            Some(z) => Ok(Self::make(a, z)),
            None => Ok(Value::Null),
        }
    }

    fn zoned_with<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let z = Self::this::<ZonedDateTime>(a, this)?;
        let fields = Fields::replacing(a, args.at(0), z.calendar(), What::DATE.and(What::TIME).and(What::OFFSET))?;
        let doubts = Doubts::read(a, args.at(1), OffsetDisambiguation::Prefer)?;
        let made = z.with(fields.zoned(a, doubts.overflow)?, Some(doubts.disambiguation), Some(doubts.offset), Some(doubts.overflow));
        Self::answer(a, made)
    }
}

impl<'scope> Installer<'_, 'scope> {
    pub(super) fn temporal_zoned(&self, namespace: JsObject<'scope>) {
        let (ctor, proto) = self.class::<ZonedDateTime>(namespace, Temporal::new_zoned, 2);
        self.method(
            ctor,
            "from",
            |a, _, args| {
                let z = Temporal::zoned(a, args.at(0), args.at(1))?;
                Ok(Temporal::make(a, z))
            },
            1,
        );
        self.method(
            ctor,
            "compare",
            |a, _, args| {
                let one = Temporal::zoned(a, args.at(0), Value::Undefined)?;
                let two = Temporal::zoned(a, args.at(1), Value::Undefined)?;
                Ok(Temporal::order(one.compare_instant(&two)))
            },
            2,
        );
        dated!(self, proto, ZonedDateTime, calendar date week year time);
        self.getter(proto, "timeZoneId", |a, this, _| {
            let id = Temporal::this::<ZonedDateTime>(a, this)?.time_zone().identifier().map_err(|e| Temporal::error(a, e))?;
            Ok(a.string(&id).into())
        });
        self.getter(proto, "epochMilliseconds", |a, this, _| Ok(Temporal::milliseconds(Temporal::this::<ZonedDateTime>(a, this)?.epoch_milliseconds())));
        self.getter(proto, "epochNanoseconds", |a, this, _| {
            let z = Temporal::this::<ZonedDateTime>(a, this)?;
            Ok(a.bigint(BigInt::from(z.to_instant().as_i128())))
        });
        self.getter(proto, "hoursInDay", |a, this, _| Temporal::this::<ZonedDateTime>(a, this)?.hours_in_day().map(Value::from).map_err(|e| Temporal::error(a, e)));
        self.getter(proto, "offsetNanoseconds", |a, this, _| {
            #[expect(clippy::cast_precision_loss, reason = "offsets are less than a day")]
            let ns = Temporal::this::<ZonedDateTime>(a, this)?.offset_nanoseconds() as f64;
            Ok(ns.into())
        });
        self.getter(proto, "offset", |a, this, _| {
            let z = Temporal::this::<ZonedDateTime>(a, this)?;
            Ok(a.string(&z.offset()).into())
        });
        self.method(proto, "with", Temporal::zoned_with, 1);
        self.method(
            proto,
            "withPlainTime",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let time = Temporal::optional_time(a, args.at(0))?;
                Temporal::answer(a, z.with_plain_time(time))
            },
            0,
        );
        self.method(
            proto,
            "withTimeZone",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let zone = Temporal::time_zone(a, args.at(0))?;
                Temporal::answer(a, z.with_timezone(zone))
            },
            1,
        );
        self.method(
            proto,
            "withCalendar",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let calendar = Temporal::calendar(a, args.at(0))?;
                Ok(Temporal::make(a, z.with_calendar(calendar)))
            },
            1,
        );
        self.method(
            proto,
            "add",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                Temporal::answer(a, z.add(&d, Some(overflow)))
            },
            1,
        );
        self.method(
            proto,
            "subtract",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let d = Temporal::duration(a, args.at(0))?;
                let overflow = Temporal::overflow(a, args.at(1))?;
                Temporal::answer(a, z.subtract(&d, Some(overflow)))
            },
            1,
        );
        self.method(
            proto,
            "until",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let other = Temporal::zoned(a, args.at(0), Value::Undefined)?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, z.until(&other, settings))
            },
            1,
        );
        self.method(
            proto,
            "since",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let other = Temporal::zoned(a, args.at(0), Value::Undefined)?;
                let settings = Temporal::difference(a, args.at(1))?;
                Temporal::answer(a, z.since(&other, settings))
            },
            1,
        );
        self.method(
            proto,
            "round",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let options = Temporal::rounding(a, args.at(0))?;
                Temporal::answer(a, z.round(options))
            },
            1,
        );
        self.method(
            proto,
            "equals",
            |a, this, args| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                let other = Temporal::zoned(a, args.at(0), Value::Undefined)?;
                z.equals(&other).map(Value::from).map_err(|e| Temporal::error(a, e))
            },
            1,
        );
        self.method(proto, "toString", Temporal::zoned_text, 0);
        self.method(proto, "toJSON", |a, this, _| Temporal::zoned_text(a, this, &[]), 0);
        self.method(proto, "toLocaleString", Temporal::locale_text::<ZonedDateTime>, 0);
        self.method(proto, "startOfDay", |a, this, _| {
            let made = Temporal::this::<ZonedDateTime>(a, this)?.start_of_day();
            Temporal::answer(a, made)
        }, 0);
        self.method(proto, "getTimeZoneTransition", Temporal::transition, 1);
        self.method(
            proto,
            "toInstant",
            |a, this, _| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                Ok(Temporal::make(a, z.to_instant()))
            },
            0,
        );
        self.method(
            proto,
            "toPlainDate",
            |a, this, _| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                Ok(Temporal::make(a, z.to_plain_date()))
            },
            0,
        );
        self.method(
            proto,
            "toPlainTime",
            |a, this, _| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                Ok(Temporal::make(a, z.to_plain_time()))
            },
            0,
        );
        self.method(
            proto,
            "toPlainDateTime",
            |a, this, _| {
                let z = Temporal::this::<ZonedDateTime>(a, this)?;
                Ok(Temporal::make(a, z.to_plain_date_time()))
            },
            0,
        );
    }
}
