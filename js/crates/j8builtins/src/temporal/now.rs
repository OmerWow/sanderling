use j8framework::{Error, JsObject, Scope, Value};
use temporal::{Instant, TimeZone, ZonedDateTime};

use super::Temporal;
use crate::intl::Zone;
use crate::{Args, Installer};

impl Temporal {
    /// The current time, as exact as `Date.now()`.
    fn now(a: &Scope<'_, '_>) -> Result<Instant, Error> {
        let ms = i64::try_from(a.platform.wall_clock().as_millis()).unwrap_or(i64::MAX);
        Instant::from_epoch_milliseconds(ms).map_err(|e| Self::error(a, e))
    }

    /// The time zone of the host.
    pub(crate) fn host_zone(a: &Scope<'_, '_>) -> TimeZone {
        TimeZone::try_from_identifier_str(&Zone::host(a.platform.time_zone()).identifier()).unwrap_or_else(|_| TimeZone::utc())
    }

    /// The current time in the time zone of the first argument, or the host's.
    fn now_in<'scope>(a: &Scope<'scope, '_>, args: &[Value<'scope>]) -> Result<ZonedDateTime, Error> {
        let zone = match args.at(0) {
            v if v == Value::Undefined => Self::host_zone(a),
            v => Self::time_zone(a, v)?,
        };
        Self::now(a)?.to_zoned_date_time_iso(zone).map_err(|e| Self::error(a, e))
    }
}

impl<'scope> Installer<'_, 'scope> {
    pub(super) fn temporal_now(&self, namespace: JsObject<'scope>) {
        let now = self.plain();
        self.set(namespace, "Now", now.into());
        self.tag(now, "Temporal.Now");
        self.method(
            now,
            "timeZoneId",
            |a, _, _| {
                let id = Temporal::host_zone(a).identifier().map_err(|e| Temporal::error(a, e))?;
                Ok(a.string(&id).into())
            },
            0,
        );
        self.method(
            now,
            "instant",
            |a, _, _| {
                let i = Temporal::now(a)?;
                Ok(Temporal::make(a, i))
            },
            0,
        );
        self.method(
            now,
            "zonedDateTimeISO",
            |a, _, args| {
                let z = Temporal::now_in(a, args)?;
                Ok(Temporal::make(a, z))
            },
            0,
        );
        self.method(
            now,
            "plainDateTimeISO",
            |a, _, args| {
                let z = Temporal::now_in(a, args)?;
                Ok(Temporal::make(a, z.to_plain_date_time()))
            },
            0,
        );
        self.method(
            now,
            "plainDateISO",
            |a, _, args| {
                let z = Temporal::now_in(a, args)?;
                Ok(Temporal::make(a, z.to_plain_date()))
            },
            0,
        );
        self.method(
            now,
            "plainTimeISO",
            |a, _, args| {
                let z = Temporal::now_in(a, args)?;
                Ok(Temporal::make(a, z.to_plain_time()))
            },
            0,
        );
    }
}
