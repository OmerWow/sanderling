use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::sync::{Mutex, PoisonError};

use icu_calendar::types::RataDie;
use icu_calendar::{AnyCalendarKind, Date, Gregorian, Iso};
use icu_datetime::fieldbag::DateTimeFieldBag;
use icu_datetime::fieldbag::field;
use icu_datetime::fieldsets::builder::{DateFields, FieldSetBuilder, ZoneStyle};
use icu_datetime::fieldsets::enums::CompositeFieldSet;
use icu_datetime::options::{Length, TimePrecision};
use icu_datetime::pattern::{DateTimePattern, FixedCalendarDateTimeNames};
use icu_datetime::preferences::{CalendarAlgorithm, HourCycle};
use icu_datetime::{DateTimeFormatter, DateTimeFormatterPreferences};
use icu_locale_core::Locale;
use icu_locale_core::extensions::unicode::{Key, Value as Keyword};
use icu_time::zone::{UtcOffset, ZoneNameTimestamp};
use icu_time::{Time, ZonedDateTime};
use j8framework::{Error, ErrorKind, JsObject, ObjectKind, Scope, Value, ValueKind};
use writeable::{Part, TryWriteable, Writeable};

use super::locale::{ExtKey, LocaleData, Options, Tags, choices};
use super::number::{Figures, NumberFormat};

use super::cldr::Cldr;
use super::patterns::{Patterns, Skeleton, Span, Unit};
use super::service::{Hosted, LITERAL, Pieces, Service, TARGET_SLOT};
use super::usual::{Recent, Usual};
use super::zone::Zone;
use crate::Args;
use crate::date::Clock;
use crate::temporal::{Held, Temporal};

choices! {
    Width { Narrow = "narrow", Short = "short", Long = "long" }
    Digits2 { Numeric = "numeric", TwoDigit = "2-digit" }
    MonthStyle { Numeric = "numeric", TwoDigit = "2-digit", Narrow = "narrow", Short = "short", Long = "long" }
    ZoneName { Short = "short", Long = "long", ShortOffset = "shortOffset", LongOffset = "longOffset", ShortGeneric = "shortGeneric", LongGeneric = "longGeneric" }
    Style { Full = "full", Long = "long", Medium = "medium", Short = "short" }
    Cycle { H11 = "h11", H12 = "h12", H23 = "h23", H24 = "h24" }
    FormatMatcher { Basic = "basic", BestFit = "best fit" }
}

const MS_PER_SECOND: f64 = 1000.0;
const NS_PER_MS: u32 = 1_000_000;
const MAX_TIME: f64 = 8.64e15;
const KEY_CALENDAR: usize = 0;
const KEY_CYCLE: usize = 1;
const KEY_NUMBERING: usize = 2;
const FRACTION_MAX: u32 = 3;
const CALENDARS: [&str; 16] =
    ["buddhist", "chinese", "coptic", "dangi", "ethioaa", "ethiopic", "gregory", "hebrew", "indian", "islamic-civil", "islamic-tbla", "islamic-umalqura", "iso8601", "japanese", "persian", "roc"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Required {
    Date,
    Time,
    Any,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Defaults {
    Date,
    Time,
    All,
    /// All, and the name of the time zone.
    Zoned,
}

/// The classes of `Temporal` that can be formatted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Date,
    DateTime,
    Instant,
    MonthDay,
    Time,
    YearMonth,
}

/// What is formatted: milliseconds since 1970, in no time zone if it is of a class without one.
#[derive(Clone, Copy)]
pub(crate) struct Moment {
    class: Option<Class>,
    t: f64,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Components {
    weekday: Option<Width>,
    era: Option<Width>,
    year: Option<Digits2>,
    month: Option<MonthStyle>,
    day: Option<Digits2>,
    day_period: Option<Width>,
    hour: Option<Digits2>,
    minute: Option<Digits2>,
    second: Option<Digits2>,
    fraction: Option<u32>,
    zone_name: Option<ZoneName>,
}

impl Components {
    fn read<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>) -> Result<Self, Error> {
        Ok(Self {
            weekday: options.choice(a, "weekday")?,
            era: options.choice(a, "era")?,
            year: options.choice(a, "year")?,
            month: options.choice(a, "month")?,
            day: options.choice(a, "day")?,
            day_period: options.choice(a, "dayPeriod")?,
            hour: options.choice(a, "hour")?,
            minute: options.choice(a, "minute")?,
            second: options.choice(a, "second")?,
            fraction: options.number(a, "fractionalSecondDigits", 1, FRACTION_MAX)?,
            zone_name: options.choice(a, "timeZoneName")?,
        })
    }

    fn any(&self) -> bool {
        self.has_date() || self.has_time() || self.era.is_some() || self.zone_name.is_some()
    }

    fn has_date(&self) -> bool {
        self.weekday.is_some() || self.year.is_some() || self.month.is_some() || self.day.is_some()
    }

    fn has_time(&self) -> bool {
        self.day_period.is_some() || self.hour.is_some() || self.minute.is_some() || self.second.is_some() || self.fraction.is_some()
    }

    fn defaults(&mut self, required: Required, defaults: Defaults) {
        let need = match required {
            Required::Date => !self.has_date(),
            Required::Time => !self.has_time(),
            Required::Any => !self.has_date() && !self.has_time(),
        };
        if need && defaults == Defaults::Zoned && self.zone_name.is_none() {
            self.zone_name = Some(ZoneName::Short);
        }
        if need && matches!(defaults, Defaults::Date | Defaults::All | Defaults::Zoned) {
            (self.year, self.month, self.day) = (Some(Digits2::Numeric), Some(MonthStyle::Numeric), Some(Digits2::Numeric));
        }
        if need && matches!(defaults, Defaults::Time | Defaults::All | Defaults::Zoned) {
            (self.hour, self.minute, self.second) = (Some(Digits2::Numeric), Some(Digits2::Numeric), Some(Digits2::Numeric));
        }
    }

    /// The components of these that a value of `class` has, or the usual ones if a script asked for none. None if it asked only for others.
    fn of(&self, class: Class) -> Option<Self> {
        let mut out = Self { era: self.era, ..Self::default() };
        let numeric = Some(Digits2::Numeric);
        if matches!(class, Class::Date | Class::DateTime | Class::Instant) {
            out.weekday = self.weekday;
        }
        if matches!(class, Class::Date | Class::DateTime | Class::Instant | Class::YearMonth) {
            out.year = self.year;
        }
        if class != Class::Time {
            out.month = self.month;
        }
        if matches!(class, Class::Date | Class::DateTime | Class::Instant | Class::MonthDay) {
            out.day = self.day;
        }
        if matches!(class, Class::DateTime | Class::Instant | Class::Time) {
            (out.day_period, out.hour, out.minute, out.second, out.fraction) = (self.day_period, self.hour, self.minute, self.second, self.fraction);
        }
        if matches!(class, Class::MonthDay | Class::Time) {
            out.era = None;
        }
        if class == Class::Instant {
            out.zone_name = self.zone_name;
        }
        if out.has_date() || out.has_time() {
            return Some(out);
        }
        if class != Class::Instant && (self.has_date() || self.has_time()) {
            return None;
        }
        match class {
            Class::Date => (out.year, out.month, out.day) = (numeric, Some(MonthStyle::Numeric), numeric),
            Class::YearMonth => (out.year, out.month) = (numeric, Some(MonthStyle::Numeric)),
            Class::MonthDay => (out.month, out.day) = (Some(MonthStyle::Numeric), numeric),
            Class::Time => (out.hour, out.minute, out.second) = (numeric, numeric, numeric),
            Class::DateTime | Class::Instant => out.defaults(Required::Any, Defaults::All),
        }
        Some(out)
    }

    fn bag(&self, clock12: Option<bool>) -> DateTimeFieldBag {
        let width = |w: Width| match w {
            Width::Narrow => (field::Weekday::Narrow, field::Era::Narrow, field::DayPeriod::FlexibleNarrow),
            Width::Short => (field::Weekday::Short, field::Era::Short, field::DayPeriod::FlexibleShort),
            Width::Long => (field::Weekday::Long, field::Era::Long, field::DayPeriod::FlexibleLong),
        };
        let two = |d: Digits2| d == Digits2::TwoDigit;
        let mut b = DateTimeFieldBag::default();
        b.weekday = self.weekday.map(|w| width(w).0);
        b.era = self.era.map(|w| width(w).1);
        b.year = self.year.map(|y| if two(y) { field::Year::TwoDigit } else { field::Year::Numeric });
        b.month = self.month.map(|m| match m {
            MonthStyle::Numeric => field::Month::Numeric,
            MonthStyle::TwoDigit => field::Month::TwoDigit,
            MonthStyle::Narrow => field::Month::Narrow,
            MonthStyle::Short => field::Month::Short,
            MonthStyle::Long => field::Month::Long,
        });
        b.day = self.day.map(|d| if two(d) { field::Day::TwoDigit } else { field::Day::Numeric });
        b.day_period = self.day_period.map(|w| width(w).2);
        b.hour = self.hour.map(|h| if two(h) { field::Hour::TwoDigit } else { field::Hour::Numeric });
        b.hour_kind = clock12.map(|c| if c { field::HourKind::Clock12 } else { field::HourKind::Clock24 });
        b.minute = self.minute.map(|m| if two(m) { field::Minute::TwoDigit } else { field::Minute::Numeric });
        b.second = self.second.map(|s| if two(s) { field::Second::TwoDigit } else { field::Second::Numeric });
        b.fractional_second_digits = self.fraction.map(|f| match f {
            1 => field::FractionalSecondDigits::F1,
            2 => field::FractionalSecondDigits::F2,
            _ => field::FractionalSecondDigits::F3,
        });
        b.time_zone_name = self.zone_name.map(ZoneName::field);
        b
    }

    /// What these ask of [`Patterns`], with `clock` for the hours.
    fn skeleton(&self, clock: char) -> Skeleton {
        let mut s = Skeleton::default();
        let width = |w: Width| match w {
            Width::Narrow => 5,
            Width::Short => 3,
            Width::Long => 4,
        };
        let digits = |d: Digits2| if d == Digits2::TwoDigit { 2 } else { 1 };
        let mut add = |letter: char, count: Option<usize>| count.into_iter().for_each(|count| s.add(letter, count));
        add('G', self.era.map(width));
        add('y', self.year.map(digits));
        add(
            'M',
            self.month.map(|m| match m {
                MonthStyle::Numeric => 1,
                MonthStyle::TwoDigit => 2,
                MonthStyle::Short => 3,
                MonthStyle::Long => 4,
                MonthStyle::Narrow => 5,
            }),
        );
        add('E', self.weekday.map(width));
        add('d', self.day.map(digits));
        add('B', self.day_period.map(width));
        add(clock, self.hour.map(digits));
        add('m', self.minute.map(digits));
        add('s', self.second.map(digits));
        add('S', self.fraction.map(|f| f as usize));
        if let Some(zone) = self.zone_name {
            let (letter, count) = match zone {
                ZoneName::Short => ('z', 1),
                ZoneName::Long => ('z', 4),
                ZoneName::ShortOffset => ('O', 1),
                ZoneName::LongOffset => ('O', 4),
                ZoneName::ShortGeneric => ('v', 1),
                ZoneName::LongGeneric => ('v', 4),
            };
            s.add(letter, count);
        }
        s
    }

    fn from_pattern(pattern: &str) -> Self {
        let mut c = Self::default();
        let chars: Vec<char> = pattern.chars().collect();
        let mut i = 0;
        let mut quoted = false;
        while i < chars.len() {
            let ch = chars[i];
            let mut n = 1;
            while i + n < chars.len() && chars[i + n] == ch {
                n += 1;
            }
            i += n;
            if ch == '\'' {
                quoted ^= n % 2 == 1;
                continue;
            }
            if quoted {
                continue;
            }
            let digits = if n >= 2 { Digits2::TwoDigit } else { Digits2::Numeric };
            let width = match n {
                4 => Width::Long,
                5 => Width::Narrow,
                _ => Width::Short,
            };
            match ch {
                'G' => c.era = Some(width),
                'y' | 'Y' | 'u' | 'r' => c.year = Some(if n == 2 { Digits2::TwoDigit } else { Digits2::Numeric }),
                'M' | 'L' => {
                    c.month = Some(match n {
                        1 => MonthStyle::Numeric,
                        2 => MonthStyle::TwoDigit,
                        3 => MonthStyle::Short,
                        4 => MonthStyle::Long,
                        _ => MonthStyle::Narrow,
                    });
                }
                'd' => c.day = Some(digits),
                'E' | 'c' | 'e' => c.weekday = Some(width),
                'B' => c.day_period = Some(width),
                'h' | 'H' | 'K' | 'k' => c.hour = Some(digits),
                'm' => c.minute = Some(digits),
                's' => c.second = Some(digits),
                'S' => c.fraction = u32::try_from(n).ok(),
                'z' => c.zone_name = Some(if n >= 4 { ZoneName::Long } else { ZoneName::Short }),
                'O' => c.zone_name = Some(if n >= 4 { ZoneName::LongOffset } else { ZoneName::ShortOffset }),
                'v' => c.zone_name = Some(if n >= 4 { ZoneName::LongGeneric } else { ZoneName::ShortGeneric }),
                _ => {}
            }
        }
        c
    }
}

impl ZoneName {
    fn field(self) -> field::TimeZoneName {
        match self {
            Self::Short => field::TimeZoneName::ShortSpecific,
            Self::Long => field::TimeZoneName::LongSpecific,
            Self::ShortOffset => field::TimeZoneName::ShortOffset,
            Self::LongOffset => field::TimeZoneName::LongOffset,
            Self::ShortGeneric => field::TimeZoneName::ShortGeneric,
            Self::LongGeneric => field::TimeZoneName::LongGeneric,
        }
    }
}

impl Style {
    fn length(self) -> Length {
        match self {
            Self::Full | Self::Long => Length::Long,
            Self::Medium => Length::Medium,
            Self::Short => Length::Short,
        }
    }
}

impl From<Cycle> for HourCycle {
    fn from(c: Cycle) -> Self {
        match c {
            Cycle::H11 => Self::H11,
            Cycle::H12 => Self::H12,
            Cycle::H23 | Cycle::H24 => Self::H23,
        }
    }
}

#[derive(Clone)]
struct Settings {
    locale: String,
    calendar: String,
    numbering_system: String,
    time_zone: String,
    cycle: Option<Cycle>,
    components: Components,
    date_style: Option<Style>,
    time_style: Option<Style>,
}

/// All that a formatter depends on.
#[derive(Clone, PartialEq)]
struct Wanted {
    locale: Locale,
    /// The calendar, the clock and the digits.
    values: Vec<Option<String>>,
    hour12: Option<bool>,
    zone: Zone,
    /// What the script asked for, without and with the usual components.
    asked: Components,
    components: Components,
    date_style: Option<Style>,
    time_style: Option<Style>,
}

thread_local! {
    static USUAL: Usual<(Required, Defaults), DateTimeFormat> = const { Usual::new() };
    static RECENT: Recent<Wanted, DateTimeFormat> = const { Recent::new() };
}

type IcuFormatter = DateTimeFormatter<CompositeFieldSet>;

type Input<C> = ZonedDateTime<C, icu_time::TimeZoneInfo<icu_time::zone::models::AtTime>>;

/// A pattern of the Gregorian calendar and the names it needs.
struct Shape {
    names: FixedCalendarDateTimeNames<Gregorian, CompositeFieldSet>,
    pattern: DateTimePattern,
    text: String,
    /// How this pattern writes the parts of the day, if it shows them: "wide", "abbreviated" or "narrow".
    period: Option<&'static str>,
    cldr: Cldr,
}

impl Shape {
    fn new(prefs: DateTimeFormatterPreferences, cldr: Cldr, text: &str) -> Option<Self> {
        let text = text.replace([NARROW_SPACE, THIN_SPACE], " ");
        // icu4x knows neither fractions without their second nor hours from 1 to 24.
        let known = match text.strip_prefix('S') {
            Some(_) => alloc::format!("s.{text}"),
            None => Patterns::clocked_if(&text, 'k', 'H'),
        };
        let pattern = DateTimePattern::try_from_pattern_str(&known).ok()?;
        let mut names = FixedCalendarDateTimeNames::<Gregorian, CompositeFieldSet>::try_new(prefs).ok()?;
        names.include_for_pattern(&pattern).ok()?;
        let width = match text.matches('B').count() {
            0 => None,
            4 => Some("wide"),
            5 => Some("narrow"),
            _ => Some("abbreviated"),
        };
        Some(Self { names, pattern, period: width, cldr, text })
    }

    /// What the part of the day at `time` is called: "in the morning", "noon". icu4x has these names for a few languages only.
    fn day_period(&self, width: &str, time: Time) -> Option<&'static str> {
        let hour = usize::from(time.hour.number());
        let get = |name: &str| self.cldr.get(&alloc::format!("B/{width}/{name}"));
        let is_noon = hour == 12 && (time.minute.number() == 0 || !self.text.contains('m'));
        get("noon").filter(|_| is_noon).or_else(|| get(self.cldr.get("B/hours")?.split(' ').nth(hour)?))
    }

    fn pieces(&self, input: &Input<Gregorian>) -> Pieces {
        let formatted = self.names.with_pattern_unchecked(&self.pattern);
        let formatted = formatted.format(input);
        let mut pieces = Pieces::collect(&Whole(formatted), DateTimeFormat::part);
        if self.text.starts_with('S') {
            pieces.0.retain(|(kind, _)| *kind == "fractionalSecond");
        }
        let period = self.period.and_then(|width| self.day_period(width, input.time));
        for (kind, text) in &mut pieces.0 {
            // Without an offset, its name has no number: "GMT", not "GMT+0".
            if *kind == "timeZoneName" && input.zone.offset().is_some_and(|o| o.to_seconds() == 0) && text.contains(char::is_numeric) {
                *text = String::from(self.cldr.get("zone/zero").unwrap_or("GMT"));
            }
            if *kind == "hour" && self.text.contains('k') && input.time.hour.number() == 0 {
                *text = DateTimeFormat::twenty_four(text);
            }
            if let Some(name) = period.filter(|_| *kind == "dayPeriod") {
                *text = String::from(name);
            }
        }
        pieces
    }
}

/// A date that is formatted with all the names it needs.
struct Whole<W>(W);

impl<W: TryWriteable> Writeable for Whole<W> {
    fn write_to_parts<S: writeable::PartsWrite + ?Sized>(&self, sink: &mut S) -> core::fmt::Result {
        self.0.try_write_to_parts(sink).map(|_| ())
    }
}

/// What the patterns of the language were chosen for.
struct Own {
    shape: Shape,
    skeleton: Skeleton,
}

enum Formatter {
    /// In the Gregorian calendar, or for times alone.
    Own(Box<Own>),
    Icu(Box<IcuFormatter>),
}

impl Formatter {
    fn pattern(&self, input: Option<&Input<Iso>>) -> String {
        match self {
            Self::Own(own) => own.shape.text.clone(),
            Self::Icu(f) => input.map_or_default(|i| f.format(i).pattern().write_to_string().into_owned()),
        }
    }
}

pub(crate) struct DateTimeFormat {
    formatter: Formatter,
    digits: Figures,
    /// The clock for hours: "h", "H", "K" or "k".
    clock: char,
    zone: Zone,
    settings: Settings,
    /// What the script asked for, without the usual components.
    asked: Components,
    clock12: Option<bool>,
    prefs: DateTimeFormatterPreferences,
    cldr: Cldr,
    /// The patterns that ranges needed.
    spans: Mutex<Vec<(String, Option<Arc<Shape>>)>>,
    /// The formatters for classes of `Temporal`, made when the first value of one is formatted. None for a class without any of the components asked for.
    classes: Mutex<Vec<(Class, Option<Arc<Formatter>>)>>,
}

struct DateTimeData;

impl LocaleData for DateTimeData {
    const KEYS: &'static [ExtKey] = &[ExtKey::Calendar, ExtKey::HourCycle, ExtKey::Numbering];

    fn default_value(key: ExtKey, locale: &Locale) -> Option<String> {
        match key {
            ExtKey::Numbering => Some(NumberFormat::default_numbering(locale)),
            _ => None,
        }
    }

    fn supports(key: ExtKey, value: &str, _: &Locale) -> bool {
        match key {
            ExtKey::Calendar => CALENDARS.contains(&value),
            ExtKey::HourCycle => Cycle::try_from(value).is_ok(),
            ExtKey::Numbering => NumberFormat::has_numbering(value),
            _ => false,
        }
    }
}

impl DateTimeFormat {
    pub(crate) fn calendars() -> &'static [&'static str] {
        &CALENDARS
    }

    fn calendar_name(kind: AnyCalendarKind) -> &'static str {
        match kind {
            AnyCalendarKind::Buddhist => "buddhist",
            AnyCalendarKind::Chinese => "chinese",
            AnyCalendarKind::Coptic => "coptic",
            AnyCalendarKind::Dangi => "dangi",
            AnyCalendarKind::Ethiopian => "ethiopic",
            AnyCalendarKind::EthiopianAmeteAlem => "ethioaa",
            AnyCalendarKind::Hebrew => "hebrew",
            AnyCalendarKind::Indian => "indian",
            AnyCalendarKind::HijriTabularTypeIIFriday => "islamic-civil",
            AnyCalendarKind::HijriTabularTypeIIThursday => "islamic-tbla",
            AnyCalendarKind::HijriUmmAlQura => "islamic-umalqura",
            AnyCalendarKind::Iso => "iso8601",
            AnyCalendarKind::Japanese => "japanese",
            AnyCalendarKind::Persian => "persian",
            AnyCalendarKind::Roc => "roc",
            _ => "gregory",
        }
    }

    pub(crate) fn new<'scope>(a: &mut Scope<'scope, '_>, locales: Value<'scope>, options: Value<'scope>, required: Required, defaults: Defaults, fixed_zone: Option<Zone>) -> Result<Arc<Self>, Error> {
        let requested = Tags::list(a, locales)?;
        let options = Options::coerce(a, options)?;
        options.matcher(a)?;
        let calendar = options.text(a, "calendar")?;
        let numbering = options.text(a, "numberingSystem")?;
        if calendar.iter().chain(numbering.iter()).any(|s| !NumberFormat::valid_numbering(s)) {
            return Err(a.throw(ErrorKind::Range, "Invalid calendar or numberingSystem"));
        }
        let hour12 = options.boolean(a, "hour12")?;
        let cycle_option: Option<Cycle> = options.choice(a, "hourCycle")?;
        let cycle_option = if hour12.is_some() { None } else { cycle_option.map(|c| String::from(c.name())) };
        let mut resolved = Tags::resolve::<DateTimeData>(a, &requested, &[calendar, cycle_option, numbering]);
        if hour12.is_some() {
            resolved.locale.extensions.unicode.keywords.remove(Key::from(ExtKey::HourCycle));
        }
        let zone_value = options.value(a, "timeZone")?;
        let zone = match (zone_value.kind(), fixed_zone) {
            (ValueKind::Undefined, Some(zone)) => zone,
            (_, Some(_)) => return Err(a.throw(ErrorKind::Type, "The option timeZone is not allowed: the date has a time zone")),
            (ValueKind::Undefined, None) => Zone::host(a.platform.time_zone()),
            _ => {
                let name = a.to_string(zone_value)?;
                Zone::parse(name.as_str()).ok_or_else(|| a.throw(ErrorKind::Range, &alloc::format!("Invalid time zone specified: {}", name.as_str())))?
            }
        };
        let mut components = Components::read(a, options)?;
        let asked = components;
        options.choice::<FormatMatcher>(a, "formatMatcher")?;
        let date_style: Option<Style> = options.choice(a, "dateStyle")?;
        let time_style: Option<Style> = options.choice(a, "timeStyle")?;
        let styled = date_style.is_some() || time_style.is_some();
        if styled {
            if components.any() {
                return Err(a.throw(ErrorKind::Type, "Can't set option with dateStyle or timeStyle"));
            }
            if (required == Required::Date && time_style.is_some()) || (required == Required::Time && date_style.is_some()) {
                return Err(a.throw(ErrorKind::Type, "Invalid option for this method"));
            }
        } else {
            components.defaults(required, defaults);
        }
        let wanted = Wanted { locale: resolved.locale.clone(), values: resolved.values.clone(), hour12, zone: zone.clone(), asked, components, date_style, time_style };
        if let Some(found) = RECENT.with(|recent| recent.find(&wanted)) {
            return Ok(found);
        }
        let cycle = if hour12.is_some() { None } else { resolved.value(KEY_CYCLE).and_then(|c| Cycle::try_from(c).ok()) };
        let clock12 = hour12.or_else(|| cycle.map(|c| matches!(c, Cycle::H11 | Cycle::H12)));
        let clocks = super::ilocale::Locales::clocks(&resolved.locale);
        // Where people count hours from 0 to 11, twelve hours are those, and 24 are from 0 to 23 everywhere.
        let twelve = || if clocks.chars().find(|c| matches!(c, 'h' | 'K')) == Some('K') { 'K' } else { 'h' };
        let clock = match (hour12, cycle) {
            (Some(true), _) => twelve(),
            (Some(false), _) => 'H',
            (None, Some(Cycle::H11)) => 'K',
            (None, Some(Cycle::H12)) => 'h',
            (None, Some(Cycle::H23)) => 'H',
            (None, Some(Cycle::H24)) => 'k',
            (None, None) => clocks.chars().next().unwrap_or('H'),
        };
        let mut prefs = DateTimeFormatterPreferences::from(&Locale::from(resolved.locale.id.clone()));
        let cldr = Cldr::new(&resolved.locale);
        let (system, digits) = NumberFormat::numbering(resolved.value(KEY_NUMBERING).unwrap_or("latn"), cldr);
        prefs.numbering_system = system;
        prefs.calendar_algorithm = resolved.value(KEY_CALENDAR).and_then(|c| Keyword::try_from_str(c).ok()).and_then(|k| CalendarAlgorithm::try_from(&k).ok());
        prefs.hour_cycle = match hour12 {
            Some(true) => Some(HourCycle::Clock12),
            Some(false) => Some(HourCycle::Clock24),
            None => cycle.map(HourCycle::from),
        };
        let calendar = match resolved.value(KEY_CALENDAR) {
            Some(calendar) => String::from(calendar),
            None => String::from(Self::calendar_name(AnyCalendarKind::try_new((&Locale::from(resolved.locale.id.clone())).into()).unwrap_or(AnyCalendarKind::Gregorian))),
        };
        let numbering_system = String::from(resolved.value(KEY_NUMBERING).unwrap_or("latn"));
        let settings = Settings { locale: resolved.tag(), calendar, numbering_system, time_zone: zone.identifier(), cycle: None, components: Components::default(), date_style, time_style };
        let formatter = Self::formatter(prefs, cldr, &settings, Some(&components), clock, clock12, None);
        let formatter = formatter.ok_or_else(|| a.throw(ErrorKind::Range, "Unsupported date-time format options"))?;
        let mut dtf = Self { formatter, digits, clock, cldr, spans: Mutex::new(Vec::new()), zone, settings, asked, clock12, prefs, classes: Mutex::new(Vec::new()) };
        let pattern = dtf.formatter.pattern(Self::input(&dtf.zone, 0.0).as_ref());
        let mut shown = Components::from_pattern(&pattern);
        if shown.hour.is_some() && shown.day_period.is_none() {
            shown.day_period = components.day_period;
        }
        dtf.settings.cycle = shown.hour.and_then(|_| Self::cycle_of(&pattern, cycle));
        dtf.settings.components = if styled { Components::default() } else { shown };
        let dtf = Arc::new(dtf);
        RECENT.with(|recent| recent.keep(wanted, Arc::clone(&dtf)));
        Ok(dtf)
    }

    fn styled(date: Option<Style>, time: Option<Style>) -> FieldSetBuilder {
        let mut b = FieldSetBuilder::default();
        b.length = date.or(time).map(Style::length);
        b.date_fields = date.map(|d| if d == Style::Full { DateFields::YMDE } else { DateFields::YMD });
        b.time_precision = time.map(|t| if t == Style::Short { TimePrecision::Minute } else { TimePrecision::Second });
        b.zone_style = time.and_then(|t| match t {
            Style::Full => Some(ZoneStyle::SpecificLong),
            Style::Long => Some(ZoneStyle::SpecificShort),
            _ => None,
        });
        b
    }

    /// The formatter for what a script asked for, `components` or the styles in `settings`, for all or for values of `class`.
    /// None if it has nothing to show of it.
    fn formatter(prefs: DateTimeFormatterPreferences, cldr: Cldr, settings: &Settings, components: Option<&Components>, clock: char, clock12: Option<bool>, class: Option<Class>) -> Option<Formatter> {
        let (date, time) = (settings.date_style, settings.time_style);
        let styled = date.is_some() || time.is_some();
        let has_date = if styled { date.is_some() } else { components.is_some_and(|c| c.has_date() || c.era.is_some()) };
        if settings.calendar == "gregory" || !has_date {
            let patterns = Patterns::of(cldr);
            let text = match (styled, components) {
                (false, Some(components)) => patterns.best(components.skeleton(clock)),
                _ => Self::styled_text(&patterns, date, time, clock, class)?,
            };
            let text = Patterns::clocked(&text, clock);
            let mut skeleton = Skeleton::of(&text);
            if let (false, Some(components)) = (styled, components) {
                skeleton = components.skeleton(clock);
            }
            return Shape::new(prefs, cldr, &text).map(|shape| Formatter::Own(Box::new(Own { shape, skeleton })));
        }
        let fields = match (styled, components) {
            (false, Some(components)) => components.bag(clock12).to_field_set_builder(),
            _ => Self::styled_fields(date, time, class)?,
        };
        DateTimeFormatter::try_new(prefs, fields.build_composite().ok()?).ok().map(|f| Formatter::Icu(Box::new(f)))
    }

    /// The styles that hold for values of `class`.
    fn styles_of(mut date: Option<Style>, mut time: Option<Style>, class: Option<Class>) -> Option<(Option<Style>, Option<Style>)> {
        match class {
            Some(Class::Date | Class::MonthDay | Class::YearMonth) => time = None,
            Some(Class::Time) => date = None,
            Some(Class::DateTime | Class::Instant) | None => {}
        }
        (date.is_some() || time.is_some()).then_some((date, time))
    }

    /// The pattern of the styles: for values of `class`, with nothing that they don't have.
    fn styled_text(patterns: &Patterns, date: Option<Style>, time: Option<Style>, clock: char, class: Option<Class>) -> Option<String> {
        let (date, time) = Self::styles_of(date, time, class)?;
        let part = |date: Option<Style>, time: Option<Style>| patterns.styled(date.map(Style::name), time.map(Style::name), Some(clock));
        let kept = match class {
            None | Some(Class::Date | Class::Instant) => return Some(part(date, time)),
            Some(Class::MonthDay) => "Md",
            Some(Class::YearMonth) => "GyM",
            Some(Class::Time) => "Hahms",
            Some(Class::DateTime) => "GyMdEHms",
        };
        let whole = part(date, time);
        let skeleton = Skeleton::of(&whole);
        let less = skeleton.keep(kept);
        if less == skeleton {
            return Some(whole);
        }
        Some(match (class, date, time) {
            (Some(Class::DateTime), Some(_), Some(_)) => {
                let time = patterns.best(less.time());
                patterns.joined(&part(date, None), &time, date.map_or("medium", Style::name))
            }
            _ => patterns.best(less),
        })
    }

    fn styled_fields(date: Option<Style>, time: Option<Style>, class: Option<Class>) -> Option<FieldSetBuilder> {
        let (date, time) = Self::styles_of(date, time, class)?;
        let mut fields = Self::styled(date, time);
        match class {
            Some(Class::MonthDay) => fields.date_fields = Some(DateFields::MD),
            Some(Class::YearMonth) => fields.date_fields = Some(DateFields::YM),
            _ => {}
        }
        if class.is_some_and(|class| class != Class::Instant) {
            fields.zone_style = None;
        }
        Some(fields)
    }

    /// The formatter for values of `class`.
    fn of_class(&self, class: Class) -> Option<Arc<Formatter>> {
        let mut classes = self.classes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, made)) = classes.iter().find(|(of, _)| *of == class) {
            return made.clone();
        }
        let is_styled = self.settings.date_style.is_some() || self.settings.time_style.is_some();
        let components = if is_styled { Some(Components::default()) } else { self.asked.of(class) };
        let made = components.and_then(|c| Self::formatter(self.prefs, self.cldr, &self.settings, Some(&c), self.clock, self.clock12, Some(class))).map(Arc::new);
        classes.push((class, made.clone()));
        made
    }

    fn cycle_of(pattern: &str, requested: Option<Cycle>) -> Option<Cycle> {
        let mut quoted = false;
        for ch in pattern.chars() {
            match ch {
                '\'' => quoted = !quoted,
                _ if quoted => {}
                'h' => return Some(Cycle::H12),
                'K' => return Some(Cycle::H11),
                'k' => return Some(Cycle::H24),
                'H' => return Some(if requested == Some(Cycle::H24) { Cycle::H24 } else { Cycle::H23 }),
                _ => {}
            }
        }
        None
    }

    fn input(zone: &Zone, t: f64) -> Option<Input<Iso>> {
        /// The day 1970-01-01, counted from the first day of the year 1.
        const EPOCH: i64 = 719_163;
        const MS_PER_DAY: f64 = 86_400_000.0;
        let offset = zone.offset_seconds(t);
        let local = t + f64::from(offset) * MS_PER_SECOND;
        let c = Clock::from(local);
        #[expect(clippy::cast_possible_truncation, reason = "time values are within ±8.65e15")]
        let day = libm::floor(local / MS_PER_DAY) as i64;
        let date = Date::from_rata_die(RataDie::new(EPOCH + day), Iso);
        let time = Time::try_new(c.hour, c.minute, c.second, u32::from(c.millisecond) * NS_PER_MS).ok()?;
        #[expect(clippy::cast_possible_truncation, reason = "time values are within ±8.65e15")]
        let seconds = libm::floor(t / MS_PER_SECOND) as i64;
        let zone = zone.id().with_offset(UtcOffset::try_from_seconds(offset).ok()).with_zone_name_timestamp(ZoneNameTimestamp::from_epoch_seconds(seconds));
        Some(ZonedDateTime { date, time, zone })
    }

    /// Midnight as the hour 24, in the digits of `text`.
    fn twenty_four(text: &str) -> String {
        let zero = text.chars().next().unwrap_or('0');
        [2, 4].iter().map(|n| if zero == '〇' { ['二', '四'][n / 4] } else { char::from_u32(u32::from(zero) + *n as u32).unwrap_or(zero) }).collect()
    }

    fn part(parts: &[&Part]) -> &'static str {
        let Some(inner) = parts.iter().rev().find(|p| p.category == "datetime") else { return LITERAL };
        if inner.value == "second" {
            match parts.last() {
                Some(p) if p.category == "decimal" && p.value == "fraction" => return "fractionalSecond",
                Some(p) if p.category == "decimal" && p.value == "decimal" => return LITERAL,
                _ => {}
            }
        }
        inner.value
    }

    pub(crate) fn pieces(&self, t: f64) -> Pieces {
        self.pieces_with(&self.formatter, &self.zone, t)
    }

    /// The pieces of `m`, or none if this format shows nothing of its class.
    fn pieces_of(&self, m: Moment) -> Option<Pieces> {
        Some(match m.class {
            None => self.pieces(m.t),
            Some(class) => self.pieces_with(&*self.of_class(class)?, self.zone_of(class), m.t),
        })
    }

    /// The time zone that values of `class` are shown in.
    fn zone_of(&self, class: Class) -> &Zone {
        if class == Class::Instant { &self.zone } else { &Zone::Utc }
    }

    fn gregorian(zone: &Zone, t: f64) -> Option<Input<Gregorian>> {
        Self::input(zone, t).map(|ZonedDateTime { date, time, zone }| ZonedDateTime { date: date.to_calendar(Gregorian), time, zone })
    }

    fn pieces_with(&self, formatter: &Formatter, zone: &Zone, t: f64) -> Pieces {
        let mut pieces = match formatter {
            Formatter::Own(own) => Self::gregorian(zone, t).map_or_default(|i| own.shape.pieces(&i)),
            Formatter::Icu(f) => Self::input(zone, t).map_or_default(|i| Pieces::collect(&f.format(&i), Self::part)),
        };
        self.finish(&mut pieces);
        pieces
    }

    fn finish(&self, pieces: &mut Pieces) {
        // Pages take times like "3:04 PM" apart at the space, so it is a plain one here, as in Chromium.
        for (_, text) in &mut pieces.0 {
            if text.contains([NARROW_SPACE, THIN_SPACE]) {
                *text = text.replace([NARROW_SPACE, THIN_SPACE], " ");
            }
        }
        self.digits.apply(pieces);
    }

    /// The largest unit in which two times differ. Fractions of a second count as far as `digits` shows them.
    fn difference(from: &Input<Gregorian>, to: &Input<Gregorian>, digits: usize) -> Option<Unit> {
        let step = 10_u32.pow(9 - u32::try_from(digits.min(9)).unwrap_or(0));
        let year = |i: &Input<Gregorian>| i.date.era_year();
        let time = |i: &Input<Gregorian>| (i.time.hour.number(), i.time.minute.number(), i.time.second.number(), i.time.subsecond.number() / step);
        let ((h, m, s, f), (h2, m2, s2, f2)) = (time(from), time(to));
        [
            (Unit::Era, year(from).era != year(to).era),
            (Unit::Year, year(from).year != year(to).year),
            (Unit::Month, from.date.month() != to.date.month()),
            (Unit::Day, from.date.day_of_month() != to.date.day_of_month()),
            (Unit::Half, h / 12 != h2 / 12),
            (Unit::Hour, h != h2),
            (Unit::Minute, m != m2),
            (Unit::Second, s != s2),
            (Unit::Fraction, f != f2),
        ]
        .into_iter()
        .find_map(|(unit, differs)| differs.then_some(unit))
    }

    /// The pieces of the range from `from` to `to`, two values of one class, with where they come from.
    fn range(&self, from: Moment, to: Moment) -> Option<Vec<(&'static str, Pieces)>> {
        let of_class = from.class.map(|class| self.of_class(class));
        let (formatter, zone) = match (&of_class, from.class) {
            (Some(made), Some(class)) => (&**made.as_ref()?, self.zone_of(class)),
            _ => (&self.formatter, &self.zone),
        };
        let Formatter::Own(own) = formatter else {
            return Some(Pieces::range(self.pieces_with(formatter, zone, from.t), self.pieces_with(formatter, zone, to.t), "", " – "));
        };
        let (start, end) = (Self::gregorian(zone, from.t)?, Self::gregorian(zone, to.t)?);
        let digits = own.skeleton.fraction();
        let patterns = Patterns::of(self.cldr);
        let span = match Self::difference(&start, &end, digits) {
            Some(unit) => patterns.span(&own.shape.text, own.skeleton, unit),
            None => Span::One(own.shape.text.clone()),
        };
        let show = |text: &str, input: &Input<Gregorian>| {
            let mut pieces = self.shape(text).map_or_default(|shape| shape.pieces(input));
            self.finish(&mut pieces);
            pieces
        };
        let literal = |text: &str| {
            let mut pieces = Pieces::default();
            pieces.push(LITERAL, &text.replace([NARROW_SPACE, THIN_SPACE], " "));
            pieces
        };
        let both = |start: Pieces, end: Pieces, between: &str| {
            let (before, rest) = between.split_once("{0}").unwrap_or(("", " – "));
            let (middle, after) = rest.split_once("{1}").unwrap_or((rest, ""));
            alloc::vec![("shared", literal(before)), ("startRange", start), ("shared", literal(middle)), ("endRange", end), ("shared", literal(after))]
        };
        let parts = match span {
            Span::One(text) => alloc::vec![("shared", show(&text, &start))],
            Span::Both(text, between) => both(show(&text, &start), show(&text, &end), between),
            Span::Times(date, time, glue, between) => {
                let (first, second) = glue.split_once("{0}").unwrap_or((glue, ""));
                let around = |text: &str| -> Vec<(&'static str, Pieces)> {
                    match text.split_once("{1}") {
                        Some((before, after)) => alloc::vec![("shared", literal(&before.replace('\'', ""))), ("shared", show(&date, &start)), ("shared", literal(&after.replace('\'', "")))],
                        None => alloc::vec![("shared", literal(&text.replace('\'', "")))],
                    }
                };
                let mut out = around(first);
                out.extend(both(show(&time, &start), show(&time, &end), between));
                out.extend(around(second));
                out
            }
            Span::Halves(first, second) => {
                let (first, second) = (show(&first, &start), show(&second, &end));
                let has = |pieces: &Pieces, kind: &str| kind != LITERAL && pieces.0.iter().any(|(k, _)| *k == kind);
                let mut out: Vec<(&'static str, Pieces)> = Vec::new();
                for (source, half, other) in [("startRange", &first, &second), ("endRange", &second, &first)] {
                    let ranged = |(kind, _): &(&'static str, String)| has(other, kind);
                    let from = half.0.iter().position(ranged).unwrap_or(0);
                    let to = half.0.iter().rposition(ranged).unwrap_or(0);
                    for (i, (kind, text)) in half.0.iter().enumerate() {
                        let source = if (from..=to).contains(&i) { source } else { "shared" };
                        out.push((source, Pieces(alloc::vec![(kind, text.clone())])));
                    }
                }
                out
            }
        };
        // Text from the same source goes together.
        let mut out: Vec<(&'static str, Pieces)> = Vec::new();
        for (source, pieces) in parts {
            if out.last().is_none_or(|(last, _)| *last != source) {
                out.push((source, Pieces::default()));
            }
            if let Some((_, last)) = out.last_mut() {
                pieces.0.iter().for_each(|(kind, text)| last.push(kind, text));
            }
        }
        Some(out)
    }

    /// The shape for a pattern of a range.
    fn shape(&self, text: &str) -> Option<Arc<Shape>> {
        let mut spans = self.spans.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, made)) = spans.iter().find(|(of, _)| of == text) {
            return made.clone();
        }
        let made = Shape::new(self.prefs, self.cldr, &Patterns::clocked(text, self.clock)).map(Arc::new);
        spans.push((String::from(text), made.clone()));
        made
    }

    pub(crate) fn format(&self, t: f64) -> String {
        self.pieces(t).text()
    }
}

impl Settings {
    fn resolved<'scope>(&self, a: &mut Scope<'scope, '_>) -> Result<Value<'scope>, Error> {
        let o = a.object();
        let text = |a: &mut Scope<'scope, '_>, s: &str| -> Value<'scope> { a.string(s).into() };
        let mut fields: Vec<(&str, Value<'scope>)> =
            alloc::vec![("locale", text(a, &self.locale)), ("calendar", text(a, &self.calendar)), ("numberingSystem", text(a, &self.numbering_system)), ("timeZone", text(a, &self.time_zone)),];
        if let Some(c) = self.cycle {
            fields.push(("hourCycle", text(a, c.name())));
            fields.push(("hour12", matches!(c, Cycle::H11 | Cycle::H12).into()));
        }
        let c = &self.components;
        let named: [(&str, Option<&str>); 9] = [
            ("weekday", c.weekday.map(Width::name)),
            ("era", c.era.map(Width::name)),
            ("year", c.year.map(Digits2::name)),
            ("month", c.month.map(MonthStyle::name)),
            ("day", c.day.map(Digits2::name)),
            ("dayPeriod", c.day_period.map(Width::name)),
            ("hour", c.hour.map(Digits2::name)),
            ("minute", c.minute.map(Digits2::name)),
            ("second", c.second.map(Digits2::name)),
        ];
        for (k, v) in named {
            if let Some(v) = v {
                fields.push((k, text(a, v)));
            }
        }
        if let Some(f) = c.fraction {
            fields.push(("fractionalSecondDigits", f64::from(f).into()));
        }
        if let Some(z) = c.zone_name {
            fields.push(("timeZoneName", text(a, z.name())));
        }
        if let Some(d) = self.date_style {
            fields.push(("dateStyle", text(a, d.name())));
        }
        if let Some(t) = self.time_style {
            fields.push(("timeStyle", text(a, t.name())));
        }
        for (k, v) in fields {
            Tags::put(a, o, k, v)?;
        }
        Ok(o.into())
    }
}

pub(crate) struct DateTimeFormats;

impl DateTimeFormats {
    fn usual<'scope>(a: &mut Scope<'scope, '_>, args: &[Value<'scope>], required: Required, defaults: Defaults) -> Result<Arc<DateTimeFormat>, Error> {
        USUAL.with(|usual| usual.get(a, (required, defaults), args, |a| DateTimeFormat::new(a, args.at(0), args.at(1), required, defaults, None)))
    }

    pub(crate) fn construct<'scope>(a: &mut Scope<'scope, '_>, ctor: JsObject<'scope>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let proto = Hosted::proto(a, ctor, this);
        let dtf = Self::usual(a, args, Required::Any, Defaults::Date)?;
        let made = Hosted::alloc(a, Service::DateTime(dtf), proto);
        Hosted::chained(a, ctor, this, made)
    }

    fn own<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>) -> Result<Value<'scope>, Error> {
        let proto = a.context.intl_protos[2];
        Hosted::unchained(a, this, proto, |service| matches!(service, Service::DateTime(_)))
    }

    fn with<'scope, R>(a: &Scope<'scope, '_>, this: Value<'scope>, method: &str, f: impl FnOnce(&DateTimeFormat) -> R) -> Result<R, Error> {
        Hosted::with(a, this, |h| match &h.service {
            Service::DateTime(d) => Some(f(d)),
            _ => None,
        })
        .ok_or_else(|| Hosted::incompatible(a, method))
    }

    /// `ToDateTimeFormattable`: an object of `Temporal` stays, all else becomes a number.
    fn formattable<'scope>(a: &mut Scope<'scope, '_>, date: Value<'scope>) -> Result<Value<'scope>, Error> {
        if Temporal::held(date).is_some() {
            return Ok(date);
        }
        a.to_number(date).map(Value::from)
    }

    /// What there is to format of `v`, which [`Self::formattable`] gave.
    fn moment<'scope>(a: &Scope<'scope, '_>, dtf: &DateTimeFormat, v: Value<'scope>) -> Result<Moment, Error> {
        let calendar = |own: &temporal::Calendar, iso: bool| {
            if own.identifier() == dtf.settings.calendar || (iso && own.is_iso()) { Ok(()) } else { Err(a.throw(ErrorKind::Range, "The calendars of the date and of the format are different")) }
        };
        let (class, ns) = match Temporal::held(v) {
            None => {
                let t = v.as_number().unwrap_or(f64::NAN);
                if !t.is_finite() || t.abs() > MAX_TIME {
                    return Err(a.throw(ErrorKind::Range, "Invalid time value"));
                }
                return Ok(Moment { class: None, t: libm::trunc(t) + 0.0 });
            }
            Some(Held::PlainDate(d)) => {
                calendar(d.calendar(), true)?;
                (Class::Date, d.epoch_ns_for_utc())
            }
            Some(Held::PlainDateTime(d)) => {
                calendar(d.calendar(), true)?;
                (Class::DateTime, d.epoch_ns_for_utc())
            }
            Some(Held::PlainYearMonth(d)) => {
                calendar(d.calendar(), false)?;
                (Class::YearMonth, d.epoch_ns_for_utc())
            }
            Some(Held::PlainMonthDay(d)) => {
                calendar(d.calendar(), false)?;
                (Class::MonthDay, d.epoch_ns_for_utc())
            }
            Some(Held::PlainTime(t)) => (Class::Time, t.epoch_ns_for_utc()),
            Some(Held::Instant(i)) => (Class::Instant, *i.epoch_nanoseconds()),
            Some(Held::ZonedDateTime(_) | Held::Duration(_)) => return Err(a.throw(ErrorKind::Type, "Intl.DateTimeFormat does not format this class of Temporal: use its method toLocaleString")),
        };
        #[expect(clippy::cast_precision_loss, reason = "dates are within ±8.65e15 milliseconds")]
        let t = ns.as_i128().div_euclid(i128::from(NS_PER_MS)) as f64;
        Ok(Moment { class: Some(class), t })
    }

    fn pieces<'scope>(a: &Scope<'scope, '_>, dtf: &DateTimeFormat, v: Value<'scope>) -> Result<Pieces, Error> {
        let m = Self::moment(a, dtf, v)?;
        dtf.pieces_of(m).ok_or_else(|| a.throw(ErrorKind::Type, "The format shows nothing that the value has"))
    }

    /// The pieces of the first argument, or of the current time without one.
    fn pieces_here<'scope>(a: &mut Scope<'scope, '_>, target: Value<'scope>, date: Value<'scope>) -> Result<Pieces, Error> {
        let v = if date == Value::Undefined {
            #[expect(clippy::cast_precision_loss, reason = "millisecond count is far below 2^53")]
            let now = a.platform.wall_clock().as_millis() as f64;
            now.into()
        } else {
            Self::formattable(a, date)?
        };
        Self::with(a, target, "format", |d| Self::pieces(a, d, v))?
    }

    fn format_bound<'scope>(a: &mut Scope<'scope, '_>, f: JsObject<'scope>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let target = Hosted::slot(f, TARGET_SLOT).unwrap_or_default();
        let s = Self::pieces_here(a, target, args.at(0))?.text();
        Ok(a.string_from(&s, s.is_ascii()).into())
    }

    pub(crate) fn format<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let this = Self::own(a, this)?;
        Self::with(a, this, "get Intl.DateTimeFormat.prototype.format", |_| ())?;
        Hosted::bound(a, this, Self::format_bound, 1).map(Value::from).ok_or_else(|| Hosted::incompatible(a, "format"))
    }

    pub(crate) fn format_to_parts<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::with(a, this, "Intl.DateTimeFormat.prototype.formatToParts", |_| ())?;
        let pieces = Self::pieces_here(a, this, args.at(0))?;
        pieces.array(a)
    }

    /// Both ends of a range, formatted.
    fn range<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>], method: &str) -> Result<Vec<(&'static str, Pieces)>, Error> {
        Self::with(a, this, method, |_| ())?;
        if args.at(0) == Value::Undefined || args.at(1) == Value::Undefined {
            return Err(a.throw(ErrorKind::Type, "A range needs a start and an end"));
        }
        let from = Self::formattable(a, args.at(0))?;
        let to = Self::formattable(a, args.at(1))?;
        let class = |v| Temporal::held(v).as_ref().map(core::mem::discriminant);
        if class(from) != class(to) {
            return Err(a.throw(ErrorKind::Type, "Both ends of a range must be of the same class"));
        }
        let calendar = |v| Temporal::held(v).as_ref().and_then(Temporal::calendar_of).map(|c| c.identifier());
        if calendar(from) != calendar(to) {
            return Err(a.throw(ErrorKind::Range, "Both ends of a range must have the same calendar"));
        }
        Self::with(a, this, method, |d| {
            let (from, to) = (Self::moment(a, d, from)?, Self::moment(a, d, to)?);
            d.range(from, to).ok_or_else(|| a.throw(ErrorKind::Type, "The format shows nothing that the values have"))
        })?
    }

    /// `toLocaleString` of the classes of `Temporal`.
    pub(crate) fn temporal_text<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let (v, required, defaults, zone) = match Temporal::held(v) {
            Some(Held::PlainDate(_) | Held::PlainYearMonth(_) | Held::PlainMonthDay(_)) => (v, Required::Date, Defaults::Date, None),
            Some(Held::PlainTime(_)) => (v, Required::Time, Defaults::Time, None),
            Some(Held::ZonedDateTime(z)) => {
                let zone = z.time_zone().identifier().map_err(|e| Temporal::error(a, e))?;
                (v, Required::Any, Defaults::Zoned, Some(Zone::parse(&zone).unwrap_or(Zone::Utc)))
            }
            _ => (v, Required::Any, Defaults::All, None),
        };
        let dtf = DateTimeFormat::new(a, args.at(0), args.at(1), required, defaults, zone)?;
        let pieces = match Temporal::held(v) {
            Some(Held::ZonedDateTime(z)) => {
                if !z.calendar().is_iso() && z.calendar().identifier() != dtf.settings.calendar {
                    return Err(a.throw(ErrorKind::Range, "The calendars of the date and of the format are different"));
                }
                #[expect(clippy::cast_precision_loss, reason = "dates are within ±8.65e15 milliseconds")]
                dtf.pieces(z.epoch_milliseconds() as f64)
            }
            _ => Self::pieces(a, &dtf, v)?,
        };
        Ok(a.string(&pieces.text()).into())
    }

    pub(crate) fn format_range<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let range = Self::range(a, this, args, "Intl.DateTimeFormat.prototype.formatRange")?;
        let text: String = range.iter().map(|(_, pieces)| pieces.text()).collect();
        Ok(a.string(&text).into())
    }

    pub(crate) fn format_range_to_parts<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let range = Self::range(a, this, args, "Intl.DateTimeFormat.prototype.formatRangeToParts")?;
        Pieces::range_array(a, &range)
    }

    pub(crate) fn resolved_options<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let this = Self::own(a, this)?;
        let settings = Self::with(a, this, "Intl.DateTimeFormat.prototype.resolvedOptions", |d| d.settings.clone())?;
        settings.resolved(a)
    }

    fn this_time<'scope>(a: &Scope<'scope, '_>, this: Value<'scope>) -> Result<f64, Error> {
        match this.as_object().map(|o| match o.borrow().kind {
            ObjectKind::Date(t) => Some(t),
            _ => None,
        }) {
            Some(Some(t)) => Ok(t),
            _ => Err(a.throw(ErrorKind::Type, "this is not a Date object.")),
        }
    }

    fn date_text<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>], required: Required, defaults: Defaults) -> Result<Value<'scope>, Error> {
        let t = Self::this_time(a, this)?;
        if t.is_nan() {
            return Ok(a.string("Invalid Date").into());
        }
        let dtf = Self::usual(a, args, required, defaults)?;
        let s = dtf.format(t);
        Ok(a.string_from(&s, s.is_ascii()).into())
    }

    pub(crate) fn to_locale_string<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::date_text(a, this, args, Required::Any, Defaults::All)
    }

    pub(crate) fn to_locale_date_string<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::date_text(a, this, args, Required::Date, Defaults::Date)
    }

    pub(crate) fn to_locale_time_string<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::date_text(a, this, args, Required::Time, Defaults::Time)
    }
}

const NARROW_SPACE: char = '\u{202f}';
const THIN_SPACE: char = '\u{2009}';
