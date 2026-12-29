//! `Temporal`: dates, times, durations and time zones. The arithmetic is the crate `temporal`'s; here is what scripts see of it: which properties are read, in which order, and which errors that gives.
mod date;
mod duration;
mod fields;
mod instant;
mod now;
mod options;
mod texts;
mod time;
mod zoned;

use alloc::boxed::Box;
use alloc::string::String;
use core::any::TypeId;
use core::ptr::NonNull;

use j8framework::{Context, Error, ErrorKind, GcCell, Hint, Host, HostObject, JsObject, Mutation, NativeFn, ObjectKind, Property, Scope, ScopeLocal, Slot, Tracer, Value, ValueKind};
use temporal::{Calendar, Duration, Instant, PlainDate, PlainDateTime, PlainMonthDay, PlainTime, PlainYearMonth, TemporalError, TimeZone, ZonedDateTime};

use crate::intl::DateTimeFormats;
use crate::{Args, Installer};

/// What an object of one of the classes of `Temporal` holds. Each class has its prototype at the same place in `Context::temporal_protos`.
#[derive(Clone)]
pub(crate) enum Held {
    Duration(Duration),
    Instant(Instant),
    PlainDate(PlainDate),
    PlainDateTime(PlainDateTime),
    PlainMonthDay(PlainMonthDay),
    PlainTime(PlainTime),
    PlainYearMonth(PlainYearMonth),
    ZonedDateTime(Box<ZonedDateTime>),
}

/// A class of `Temporal`.
pub(crate) trait Class: Sized + Clone {
    const NAME: &'static str;
    const PLACE: usize;
    fn hold(self) -> Held;
    fn held(held: &Held) -> Option<&Self>;
}

macro_rules! classes {
    ($($name:ident = $place:literal),*) => {$(
        impl Class for $name {
            const NAME: &'static str = stringify!($name);
            const PLACE: usize = $place;

            fn hold(self) -> Held {
                Held::$name(self.into())
            }

            fn held(held: &Held) -> Option<&Self> {
                match held {
                    Held::$name(x) => Some(x),
                    _ => None,
                }
            }
        }
    )*};
}

classes!(Duration = 0, Instant = 1, PlainDate = 2, PlainDateTime = 3, PlainMonthDay = 4, PlainTime = 5, PlainYearMonth = 6, ZonedDateTime = 7);

struct Brand;

struct Cell(Held);

// SAFETY: a `Cell` holds no reference into the heap, and `find` answers only to the brand that `Temporal::held` asks with, for a `Cell`.
unsafe impl HostObject<'_> for Cell {
    fn trace(&self, _: &mut Tracer<'_>) {}

    fn relocate(&mut self, _: &mut Tracer<'_>) {}

    fn find(&self, brand: TypeId) -> Option<NonNull<()>> {
        (brand == TypeId::of::<Brand>()).then(|| NonNull::from(self).cast())
    }

    fn find_mut(&mut self, brand: TypeId) -> Option<NonNull<()>> {
        (brand == TypeId::of::<Brand>()).then(|| NonNull::from(self).cast())
    }
}

pub(crate) struct Temporal;

impl Temporal {
    /// What `v` holds, if it is an object of `Temporal`.
    pub(crate) fn held(v: Value<'_>) -> Option<Held> {
        let ValueKind::Object(o) = v.kind() else { return None };
        let ObjectKind::Host(h) = o.borrow().kind else { return None };
        let cell = h.borrow();
        let p = cell.find(TypeId::of::<Brand>())?;
        // SAFETY: only `Cell` answers to this brand, and the borrow lasts until its content is cloned.
        Some(unsafe { p.cast::<Cell>().as_ref() }.0.clone())
    }

    pub(crate) fn get<T: Class>(v: Value<'_>) -> Option<T> {
        Self::held(v).as_ref().and_then(T::held).cloned()
    }

    /// The receiver of a method or getter of the class `T`.
    fn this<T: Class>(a: &Scope<'_, '_>, this: Value<'_>) -> Result<T, Error> {
        Self::get(this).ok_or_else(|| a.throw(ErrorKind::Type, &alloc::format!("The receiver is not a Temporal.{}", T::NAME)))
    }

    fn kind<'scope, T: Class>(a: &Scope<'scope, '_>, value: T) -> ObjectKind<'scope> {
        ObjectKind::Host(a.mc.alloc(GcCell::new(a.mc, Host::new(Cell(value.hold())))))
    }

    /// A new object that holds `value`.
    pub(crate) fn make<'scope, T: Class>(a: &Scope<'scope, '_>, value: T) -> Value<'scope> {
        let kind = Self::kind(a, value);
        j8framework::ObjectData { kind, proto: Some(a.context.temporal_protos[T::PLACE]), ..j8framework::ObjectData::default() }.alloc(a.mc).into()
    }

    /// As [`Self::make`], or the error in its place.
    fn answer<'scope, T: Class>(a: &Scope<'scope, '_>, value: Result<T, TemporalError>) -> Result<Value<'scope>, Error> {
        let value = value.map_err(|e| Self::error(a, e))?;
        Ok(Self::make(a, value))
    }

    /// The end of a constructor: the object with the prototype of `new.target`.
    fn construct<'scope, T: Class>(a: &mut Scope<'scope, '_>, value: Result<T, TemporalError>) -> Result<Value<'scope>, Error> {
        let value = value.map_err(|e| Self::error(a, e))?;
        let kind = Self::kind(a, value);
        let (target, proto) = (a.new_target, a.context.temporal_protos[T::PLACE]);
        Ok(a.create_from_ctor(target, proto, kind)?.into())
    }

    /// The start of a constructor.
    fn only_new<T: Class>(a: &Scope<'_, '_>) -> Result<(), Error> {
        if a.new_target == Value::Undefined {
            return Err(a.throw(ErrorKind::Type, &alloc::format!("Constructor Temporal.{} requires 'new'", T::NAME)));
        }
        Ok(())
    }

    pub(crate) fn error(a: &Scope<'_, '_>, e: TemporalError) -> Error {
        let kind = match e.kind() {
            temporal::error::ErrorKind::Type => ErrorKind::Type,
            _ => ErrorKind::Range,
        };
        let message = e.into_message();
        a.throw(kind, if message.is_empty() { "Invalid value for Temporal" } else { message })
    }

    fn range<T>(a: &Scope<'_, '_>, message: &str) -> Result<T, Error> {
        Err(a.throw(ErrorKind::Range, message))
    }

    fn wrong<T>(a: &Scope<'_, '_>, message: &str) -> Result<T, Error> {
        Err(a.throw(ErrorKind::Type, message))
    }

    /// `ToIntegerWithTruncation`.
    fn whole<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<f64, Error> {
        let x = a.to_number(v)?;
        if !x.is_finite() {
            return Self::range(a, "The number must be finite");
        }
        Ok(libm::trunc(x) + 0.0)
    }

    /// `ToPositiveIntegerWithTruncation`.
    fn positive<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<f64, Error> {
        let x = Self::whole(a, v)?;
        if x <= 0.0 {
            return Self::range(a, "The number must be positive");
        }
        Ok(x)
    }

    /// `ToIntegerIfIntegral`.
    fn integral<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<f64, Error> {
        let x = a.to_number(v)?;
        if !x.is_finite() || libm::trunc(x) != x {
            return Self::range(a, "The number must be an integer");
        }
        Ok(x + 0.0)
    }

    /// The first `N` arguments as whole numbers, where `least` of them must be there and the others are zero without a value.
    fn numbers<'scope, const N: usize>(a: &mut Scope<'scope, '_>, args: &[Value<'scope>], least: usize) -> Result<[f64; N], Error> {
        let mut out = [0.0; N];
        for (i, x) in out.iter_mut().enumerate() {
            let v = args.at(i);
            if i < least || v != Value::Undefined {
                *x = Self::whole(a, v)?;
            }
        }
        Ok(out)
    }

    /// `x` as a field of a date or time that takes a small number.
    fn small<T: TryFrom<i64>>(a: &Scope<'_, '_>, x: f64) -> Result<T, Error> {
        #[expect(clippy::cast_possible_truncation, reason = "what does not fit becomes the largest number, which the smaller type refuses")]
        let whole = x as i64;
        T::try_from(whole).or_else(|_| Self::range(a, "A field of a date or time is out of range"))
    }

    /// `v` made a primitive value, which must be a string: `what` names it in the error.
    fn string<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, what: &str) -> Result<String, Error> {
        let v = match v.kind() {
            ValueKind::Object(_) => a.to_primitive(v, Hint::String)?,
            _ => v,
        };
        Self::text(a, v, what)
    }

    /// `v`, which must be a string.
    fn text(a: &Scope<'_, '_>, v: Value<'_>, what: &str) -> Result<String, Error> {
        match v.kind() {
            ValueKind::String(s) => Ok(String::from(s.as_str())),
            _ => Self::wrong(a, &alloc::format!("{what} must be a string")),
        }
    }

    /// The calendar an object of `Temporal` has.
    pub(crate) fn calendar_of(held: &Held) -> Option<Calendar> {
        Some(match held {
            Held::PlainDate(d) => d.calendar().clone(),
            Held::PlainDateTime(d) => d.calendar().clone(),
            Held::PlainMonthDay(d) => d.calendar().clone(),
            Held::PlainYearMonth(d) => d.calendar().clone(),
            Held::ZonedDateTime(d) => d.calendar().clone(),
            Held::Duration(_) | Held::Instant(_) | Held::PlainTime(_) => return None,
        })
    }

    /// The calendar a method is given: one of an object of `Temporal`, its name, or a date that names it.
    fn calendar<'scope>(a: &Scope<'scope, '_>, v: Value<'scope>) -> Result<Calendar, Error> {
        if let Some(calendar) = Self::held(v).as_ref().and_then(Self::calendar_of) {
            return Ok(calendar);
        }
        let s = Self::text(a, v, "A calendar")?;
        s.parse().map_err(|e| Self::error(a, e))
    }

    /// The calendar a constructor is given: its name, or nothing.
    fn named_calendar<'scope>(a: &Scope<'scope, '_>, v: Value<'scope>) -> Result<Calendar, Error> {
        if v == Value::Undefined {
            return Ok(Calendar::ISO);
        }
        let s = Self::text(a, v, "A calendar")?;
        Calendar::try_from_utf8(s.as_bytes()).map_err(|e| Self::error(a, e))
    }

    /// The calendar of an object with fields.
    fn own_calendar<'scope>(a: &mut Scope<'scope, '_>, item: Value<'scope>) -> Result<Calendar, Error> {
        if let Some(calendar) = Self::held(item).as_ref().and_then(Self::calendar_of) {
            return Ok(calendar);
        }
        let v = a.get_named(item, "calendar")?;
        if v == Value::Undefined {
            return Ok(Calendar::ISO);
        }
        Self::calendar(a, v)
    }

    /// The time zone a method is given: a date's with one, its name, or a time that names it.
    pub(crate) fn time_zone<'scope>(a: &Scope<'scope, '_>, v: Value<'scope>) -> Result<TimeZone, Error> {
        if let Some(zoned) = Self::get::<ZonedDateTime>(v) {
            return Ok(*zoned.time_zone());
        }
        let s = Self::text(a, v, "A time zone")?;
        Self::checked(a, &s)?;
        TimeZone::try_from_str(&s).map_err(|e| Self::error(a, e))
    }

    /// `valueOf` of every class.
    fn value_of<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::wrong(a, "An object of Temporal has no primitive value: use its method equals, or compare of its class")
    }

    /// `toLocaleString` of the dates and times.
    fn locale_text<'scope, T: Class>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::this::<T>(a, this)?;
        DateTimeFormats::temporal_text(a, this, args)
    }

    fn order<'scope>(order: core::cmp::Ordering) -> Value<'scope> {
        f64::from(order as i8).into()
    }

    /// `Date.prototype.toTemporalInstant`.
    fn of_date<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let t = this.as_object().and_then(|o| match o.borrow().kind {
            ObjectKind::Date(t) => Some(t),
            _ => None,
        });
        let Some(t) = t else { return Self::wrong(a, "this is not a Date object.") };
        if t.is_nan() {
            return Self::range(a, "Invalid time value");
        }
        #[expect(clippy::cast_possible_truncation, reason = "time values are within ±8.64e15")]
        let made = Instant::from_epoch_milliseconds(t as i64);
        Self::answer(a, made)
    }
}

impl<'scope> Installer<'_, 'scope> {
    fn tag(&self, o: JsObject<'scope>, tag: &str) {
        let t = self.text(tag);
        o.borrow_mut(self.mc).define_symbol(self.context.symbols.to_string_tag, Property { slot: Slot::Data(t), enumerable: false, writable: false, configurable: true });
    }

    /// A class of `Temporal` with the methods that all have.
    fn class<T: Class>(&self, namespace: JsObject<'scope>, construct: NativeFn, length: u32) -> (JsObject<'scope>, JsObject<'scope>) {
        let proto = self.context.temporal_protos[T::PLACE];
        let ctor = self.context.named_native(self.mc, construct, T::NAME, length);
        if let ObjectKind::Native(native) = &mut ctor.borrow_mut(self.mc).kind {
            native.constructor = true;
        }
        ctor.define(self.mc, "prototype", Property { slot: Slot::Data(proto.into()), enumerable: false, writable: false, configurable: false });
        self.set(proto, "constructor", ctor.into());
        self.set(namespace, T::NAME, ctor.into());
        self.tag(proto, &alloc::format!("Temporal.{}", T::NAME));
        self.method(proto, "valueOf", Temporal::value_of, 0);
        (ctor, proto)
    }

    /// Few pages use `Temporal`, so its objects get their methods when a script first asks one of them for a property.
    pub(crate) fn temporal(&mut self) {
        let context = self.context;
        self.set(context.global, "Temporal", context.temporal.into());
        for o in core::iter::once(context.temporal).chain(context.temporal_protos) {
            o.borrow_mut(self.mc).kind = ObjectKind::Unmade { realm: self.realm, make: temporal_classes };
        }
        self.method(self.context.date_proto, "toTemporalInstant", Temporal::of_date, 0);
    }
}

fn temporal_classes<'scope>(mc: &Mutation<'scope>, realm: ScopeLocal<'scope, Context<'scope>>) {
    let context = realm.get();
    let namespace = context.temporal;
    for o in core::iter::once(namespace).chain(context.temporal_protos) {
        o.borrow_mut(mc).kind = ObjectKind::Ordinary;
    }
    let b = Installer { mc, context, realm };
    b.tag(namespace, "Temporal");
    b.temporal_now(namespace);
    b.temporal_duration(namespace);
    b.temporal_instant(namespace);
    b.temporal_dates(namespace);
    b.temporal_time(namespace);
    b.temporal_zoned(namespace);
}
