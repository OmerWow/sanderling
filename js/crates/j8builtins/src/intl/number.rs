use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;

use fixed_decimal::{Decimal, FloatPrecision, RoundingIncrement, Sign, SignDisplay as FixedSign, SignedRoundingMode, UnsignedRoundingMode};
use icu_decimal::options::{CompactDecimalFormatterOptions, DecimalFormatterOptions, GroupingStrategy};
use icu_decimal::preferences::CompactDecimalFormatterPreferences;
use icu_decimal::{CompactDecimalFormatter, DecimalFormatter, DecimalFormatterPreferences};
use icu_experimental::dimension::provider::currency::{essentials::CurrencyEssentialsV1, extended::CurrencyExtendedDataV1, patterns::CurrencyPatternsDataV1, symbols::CurrencySymbolsV1};
use icu_experimental::dimension::provider::percent::DecimalPercentV1;
use icu_locale_core::Locale;
use icu_locale_core::extensions::unicode::Value as Keyword;
use icu_locale_core::preferences::extensions::unicode::keywords::NumberingSystem;
use icu_provider::prelude::*;
use j8framework::{Error, ErrorKind, Hint, JsObject, Scope, Value, ValueKind};
use icu_plurals::{PluralCategory, PluralRules, PluralRulesWithRanges};
use writeable::Part;

use super::locale::{ExtKey, LocaleData, Options, Tag, Tags, choices};

use super::cldr::Cldr;
use super::service::{Hosted, LITERAL, Pieces, Service, TARGET_SLOT};
use super::usual::{Recent, Usual};
use crate::Args;

choices! {
    Style { Decimal = "decimal", Percent = "percent", Currency = "currency", Unit = "unit" }
    CurrencyDisplay { Code = "code", Symbol = "symbol", NarrowSymbol = "narrowSymbol", Name = "name" }
    CurrencySign { Standard = "standard", Accounting = "accounting" }
    UnitDisplay { Short = "short", Narrow = "narrow", Long = "long" }
    Notation { Standard = "standard", Scientific = "scientific", Engineering = "engineering", Compact = "compact" }
    CompactDisplay { Short = "short", Long = "long" }
    RoundingMode {
        Ceil = "ceil", Floor = "floor", Expand = "expand", Trunc = "trunc",
        HalfCeil = "halfCeil", HalfFloor = "halfFloor", HalfExpand = "halfExpand", HalfTrunc = "halfTrunc", HalfEven = "halfEven",
    }
    RoundingPriority { Auto = "auto", MorePrecision = "morePrecision", LessPrecision = "lessPrecision" }
    TrailingZeroDisplay { Auto = "auto", StripIfInteger = "stripIfInteger" }
    SignDisplay { Auto = "auto", Never = "never", Always = "always", ExceptZero = "exceptZero", Negative = "negative" }
    Grouping { Min2 = "min2", Auto = "auto", Always = "always", True = "true", False = "false" }
}

const NAN: &str = "NaN";
const INFINITY: &str = "∞";
const EXPONENT: &str = "E";
const PERCENT: &str = "%";
/// What stands for the number, for the currency and for the sign in a [`Template`]'s texts.
const NUMBER_MARK: &str = "\u{0}";
const CURRENCY_MARK: &str = "\u{1}";
const SIGN_MARK: &str = "\u{2}";
const PERCENT_SHIFT: i16 = 2;
const ENGINEERING_STEP: i16 = 3;

const INTEGER_DIGITS_MAX: u32 = 21;
const FRACTION_DIGITS_MAX: u32 = 100;
const SIGNIFICANT_DIGITS_MAX: u32 = 21;
const INCREMENT_MAX: u32 = 5000;
const INCREMENTS: [u32; 15] = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000];
const CURRENCY_DIGITS: u32 = 2;
const CURRENCY_EXCEPTIONS: [(&str, u32); 26] = [
    ("BHD", 3),
    ("BIF", 0),
    ("CLF", 4),
    ("CLP", 0),
    ("DJF", 0),
    ("GNF", 0),
    ("IQD", 3),
    ("ISK", 0),
    ("JOD", 3),
    ("JPY", 0),
    ("KMF", 0),
    ("KRW", 0),
    ("KWD", 3),
    ("LYD", 3),
    ("OMR", 3),
    ("PYG", 0),
    ("RWF", 0),
    ("TND", 3),
    ("UGX", 0),
    ("UYI", 0),
    ("UYW", 4),
    ("VND", 0),
    ("VUV", 0),
    ("XAF", 0),
    ("XOF", 0),
    ("XPF", 0),
];
const SANCTIONED_UNITS: [&str; 45] = [
    "acre",
    "bit",
    "byte",
    "celsius",
    "centimeter",
    "day",
    "degree",
    "fahrenheit",
    "fluid-ounce",
    "foot",
    "gallon",
    "gigabit",
    "gigabyte",
    "gram",
    "hectare",
    "hour",
    "inch",
    "kilobit",
    "kilobyte",
    "kilogram",
    "kilometer",
    "liter",
    "megabit",
    "megabyte",
    "meter",
    "microsecond",
    "mile",
    "mile-scandinavian",
    "milliliter",
    "millimeter",
    "millisecond",
    "minute",
    "month",
    "nanosecond",
    "ounce",
    "percent",
    "petabyte",
    "pound",
    "second",
    "stone",
    "terabit",
    "terabyte",
    "week",
    "yard",
    "year",
];
const DECIMAL_MAX_FRACTION: u32 = 3;
const COMPACT_MAX_SIGNIFICANT: u32 = 2;

/// Numbering systems with ten digits, sorted. A digit stands for those that icu4x has no data for: their zero, which the other nine follow.
const NUMBERING_SYSTEMS: [(&str, Option<char>); 78] = [
    ("adlm", None),
    ("ahom", Some('\u{11730}')),
    ("arab", None),
    ("arabext", None),
    ("bali", Some('\u{1b50}')),
    ("beng", None),
    ("bhks", Some('\u{11c50}')),
    ("brah", Some('\u{11066}')),
    ("cakm", None),
    ("cham", Some('\u{aa50}')),
    ("deva", None),
    ("diak", Some('\u{11950}')),
    ("fullwide", Some('\u{ff10}')),
    ("gara", Some('\u{10d40}')),
    ("gong", Some('\u{11da0}')),
    ("gonm", Some('\u{11d50}')),
    ("gujr", None),
    ("gukh", Some('\u{16130}')),
    ("guru", None),
    ("hanidec", None),
    ("hmng", Some('\u{16b50}')),
    ("hmnp", Some('\u{1e140}')),
    ("java", Some('\u{a9d0}')),
    ("kali", Some('\u{a900}')),
    ("kawi", Some('\u{11f50}')),
    ("khmr", None),
    ("knda", None),
    ("krai", Some('\u{16d70}')),
    ("lana", Some('\u{1a80}')),
    ("lanatham", Some('\u{1a90}')),
    ("laoo", None),
    ("latn", None),
    ("lepc", Some('\u{1c40}')),
    ("limb", Some('\u{1946}')),
    ("mathbold", Some('\u{1d7ce}')),
    ("mathdbl", Some('\u{1d7d8}')),
    ("mathmono", Some('\u{1d7f6}')),
    ("mathsanb", Some('\u{1d7ec}')),
    ("mathsans", Some('\u{1d7e2}')),
    ("mlym", None),
    ("modi", Some('\u{11650}')),
    ("mong", Some('\u{1810}')),
    ("mroo", Some('\u{16a60}')),
    ("mtei", Some('\u{abf0}')),
    ("mymr", None),
    ("mymrepka", Some('\u{116da}')),
    ("mymrpao", Some('\u{116d0}')),
    ("mymrshan", Some('\u{1090}')),
    ("mymrtlng", Some('\u{a9f0}')),
    ("nagm", Some('\u{1e4f0}')),
    ("newa", Some('\u{11450}')),
    ("nkoo", None),
    ("olck", None),
    ("onao", Some('\u{1e5f1}')),
    ("orya", None),
    ("osma", Some('\u{104a0}')),
    ("outlined", Some('\u{1ccf0}')),
    ("rohg", Some('\u{10d30}')),
    ("saur", Some('\u{a8d0}')),
    ("segment", Some('\u{1fbf0}')),
    ("shrd", Some('\u{111d0}')),
    ("sind", Some('\u{112f0}')),
    ("sinh", Some('\u{de6}')),
    ("sora", Some('\u{110f0}')),
    ("sund", Some('\u{1bb0}')),
    ("sunu", Some('\u{11bf0}')),
    ("takr", Some('\u{116c0}')),
    ("talu", Some('\u{19d0}')),
    ("tamldec", None),
    ("telu", None),
    ("thai", None),
    ("tibt", None),
    ("tirh", Some('\u{114d0}')),
    ("tnsa", Some('\u{16ac0}')),
    ("tols", Some('\u{11de0}')),
    ("vaii", None),
    ("wara", Some('\u{118e0}')),
    ("wcho", Some('\u{1e2f0}')),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum RoundingType {
    Fraction,
    Significant,
    More,
    Less,
}

impl From<RoundingMode> for SignedRoundingMode {
    fn from(m: RoundingMode) -> Self {
        match m {
            RoundingMode::Ceil => Self::Ceil,
            RoundingMode::Floor => Self::Floor,
            RoundingMode::Expand => Self::Unsigned(UnsignedRoundingMode::Expand),
            RoundingMode::Trunc => Self::Unsigned(UnsignedRoundingMode::Trunc),
            RoundingMode::HalfCeil => Self::HalfCeil,
            RoundingMode::HalfFloor => Self::HalfFloor,
            RoundingMode::HalfExpand => Self::Unsigned(UnsignedRoundingMode::HalfExpand),
            RoundingMode::HalfTrunc => Self::Unsigned(UnsignedRoundingMode::HalfTrunc),
            RoundingMode::HalfEven => Self::Unsigned(UnsignedRoundingMode::HalfEven),
        }
    }
}

impl From<SignDisplay> for FixedSign {
    fn from(s: SignDisplay) -> Self {
        match s {
            SignDisplay::Auto => Self::Auto,
            SignDisplay::Never => Self::Never,
            SignDisplay::Always => Self::Always,
            SignDisplay::ExceptZero => Self::ExceptZero,
            SignDisplay::Negative => Self::Negative,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Digits {
    min_integer: u32,
    min_fraction: u32,
    max_fraction: u32,
    min_significant: u32,
    max_significant: u32,
    rounding: RoundingType,
    priority: RoundingPriority,
    increment: u32,
    mode: RoundingMode,
    trailing_zeros: TrailingZeroDisplay,
}

struct Rounded {
    value: Decimal,
    magnitude: i16,
}

impl Digits {
    pub(crate) fn read<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>, min_default: u32, max_default: u32, notation: Notation) -> Result<Self, Error> {
        let min_integer = options.number(a, "minimumIntegerDigits", 1, INTEGER_DIGITS_MAX)?.unwrap_or(1);
        let mnfd = options.value(a, "minimumFractionDigits")?;
        let mxfd = options.value(a, "maximumFractionDigits")?;
        let mnsd = options.value(a, "minimumSignificantDigits")?;
        let mxsd = options.value(a, "maximumSignificantDigits")?;
        let increment = options.number(a, "roundingIncrement", 1, INCREMENT_MAX)?.unwrap_or(1);
        if !INCREMENTS.contains(&increment) {
            return Err(a.throw(ErrorKind::Range, "roundingIncrement value is out of range."));
        }
        let mode = options.choice(a, "roundingMode")?.unwrap_or(RoundingMode::HalfExpand);
        let priority = options.choice(a, "roundingPriority")?.unwrap_or(RoundingPriority::Auto);
        let trailing_zeros = options.choice(a, "trailingZeroDisplay")?.unwrap_or(TrailingZeroDisplay::Auto);
        let max_default = if increment == 1 { max_default } else { min_default };
        let undefined = |v: Value<'_>| matches!(v.kind(), ValueKind::Undefined);
        let has_sd = !undefined(mnsd) || !undefined(mxsd);
        let has_fd = !undefined(mnfd) || !undefined(mxfd);
        let (mut need_sd, mut need_fd) = (true, true);
        if priority == RoundingPriority::Auto {
            need_sd = has_sd;
            if need_sd || (!has_fd && notation == Notation::Compact) {
                need_fd = false;
            }
        }
        let (min_fraction, max_fraction, min_significant, max_significant) = (0, 0, 1, SIGNIFICANT_DIGITS_MAX);
        let mut d = Self { min_integer, min_fraction, max_fraction, min_significant, max_significant, rounding: RoundingType::Fraction, priority, increment, mode, trailing_zeros };
        if need_sd && has_sd {
            d.min_significant = Options::range(a, mnsd, "minimumSignificantDigits", 1, SIGNIFICANT_DIGITS_MAX)?.unwrap_or(1);
            d.max_significant = Options::range(a, mxsd, "maximumSignificantDigits", d.min_significant, SIGNIFICANT_DIGITS_MAX)?.unwrap_or(SIGNIFICANT_DIGITS_MAX);
        }
        if need_fd {
            if has_fd {
                let min = Options::range(a, mnfd, "minimumFractionDigits", 0, FRACTION_DIGITS_MAX)?;
                let max = Options::range(a, mxfd, "maximumFractionDigits", 0, FRACTION_DIGITS_MAX)?;
                (d.min_fraction, d.max_fraction) = match (min, max) {
                    (None, Some(max)) => (min_default.min(max), max),
                    (Some(min), None) => (min, max_default.max(min)),
                    (Some(min), Some(max)) if min > max => return Err(a.throw(ErrorKind::Range, "maximumFractionDigits value is out of range.")),
                    (min, max) => (min.unwrap_or(min_default), max.unwrap_or(max_default)),
                };
            } else {
                (d.min_fraction, d.max_fraction) = (min_default, max_default);
            }
        }
        d.rounding = match (need_sd, need_fd, priority) {
            (false, false, _) => {
                (d.min_fraction, d.max_fraction, d.min_significant, d.max_significant) = (0, 0, 1, COMPACT_MAX_SIGNIFICANT);
                d.priority = RoundingPriority::MorePrecision;
                RoundingType::More
            }
            (true, _, RoundingPriority::Auto) => RoundingType::Significant,
            (false, _, RoundingPriority::Auto) => RoundingType::Fraction,
            (_, _, RoundingPriority::MorePrecision) => RoundingType::More,
            (_, _, RoundingPriority::LessPrecision) => RoundingType::Less,
        };
        if increment != 1 {
            if d.rounding != RoundingType::Fraction {
                return Err(a.throw(ErrorKind::Type, "roundingIncrement requires fraction digit rounding"));
            }
            if d.max_fraction != d.min_fraction {
                return Err(a.throw(ErrorKind::Range, "roundingIncrement requires equal minimum and maximum fraction digits"));
            }
        }
        Ok(d)
    }

    pub(crate) fn precision_fields(&self, fields: &mut alloc::vec::Vec<(&str, Value<'_>)>) {
        fields.push(("minimumIntegerDigits", f64::from(self.min_integer).into()));
        if matches!(self.rounding, RoundingType::Fraction | RoundingType::More | RoundingType::Less) {
            fields.push(("minimumFractionDigits", f64::from(self.min_fraction).into()));
            fields.push(("maximumFractionDigits", f64::from(self.max_fraction).into()));
        }
        if matches!(self.rounding, RoundingType::Significant | RoundingType::More | RoundingType::Less) {
            fields.push(("minimumSignificantDigits", f64::from(self.min_significant).into()));
            fields.push(("maximumSignificantDigits", f64::from(self.max_significant).into()));
        }
    }

    pub(crate) fn rounding_fields<'scope>(&self, a: &Scope<'scope, '_>, fields: &mut alloc::vec::Vec<(&str, Value<'scope>)>) {
        fields.push(("roundingIncrement", f64::from(self.increment).into()));
        fields.push(("roundingMode", a.string(self.mode.name()).into()));
        fields.push(("roundingPriority", a.string(self.priority.name()).into()));
        fields.push(("trailingZeroDisplay", a.string(self.trailing_zeros.name()).into()));
    }

    fn position(n: u32) -> i16 {
        i16::try_from(n).unwrap_or(i16::MAX)
    }

    fn increment(&self) -> (i16, RoundingIncrement) {
        let (mut n, mut shift) = (self.increment, 0);
        while n.is_multiple_of(10) {
            n /= 10;
            shift += 1;
        }
        let step = match n {
            2 => RoundingIncrement::MultiplesOf2,
            5 => RoundingIncrement::MultiplesOf5,
            25 => RoundingIncrement::MultiplesOf25,
            _ => RoundingIncrement::MultiplesOf1,
        };
        (shift, step)
    }

    fn precision(&self, x: &Decimal) -> Rounded {
        let start = x.absolute.nonzero_magnitude_start();
        let mut value = x.clone();
        let position = start - Self::position(self.max_significant) + 1;
        value.round_with_mode(position, self.mode.into());
        let after = value.absolute.nonzero_magnitude_start();
        let magnitude = if value.absolute.is_zero() { position } else { after - Self::position(self.max_significant) + 1 };
        value.absolute.pad_end((after - Self::position(self.min_significant) + 1).min(0));
        Rounded { value, magnitude }
    }

    fn fixed(&self, x: &Decimal) -> Rounded {
        let mut value = x.clone();
        let position = -Self::position(self.max_fraction);
        if self.increment == 1 {
            value.round_with_mode(position, self.mode.into());
        } else {
            let (shift, step) = self.increment();
            value.round_with_mode_and_increment(position + shift, self.mode.into(), step);
        }
        value.absolute.pad_end(-Self::position(self.min_fraction));
        Rounded { value, magnitude: position }
    }

    fn round(&self, x: &Decimal) -> Decimal {
        let mut r = match self.rounding {
            RoundingType::Significant => self.precision(x).value,
            RoundingType::Fraction => self.fixed(x).value,
            RoundingType::More | RoundingType::Less => {
                let (s, f) = (self.precision(x), self.fixed(x));
                let significant_wins = (s.magnitude <= f.magnitude) == (self.rounding == RoundingType::More);
                if significant_wins { s.value } else { f.value }
            }
        };
        if self.trailing_zeros == TrailingZeroDisplay::StripIfInteger && r.absolute.nonzero_magnitude_end() >= 0 {
            r.absolute.trim_end();
        }
        r.absolute.pad_start(Self::position(self.min_integer));
        r
    }
}

/// What to change in numbers that icu4x wrote.
#[derive(Clone, Copy)]
pub(crate) struct Figures {
    /// The first of ten digits that icu4x does not have.
    zero: Option<char>,
    /// Whether to write the decimal mark and the one between thousands that go with Arabic digits.
    has_arabic_marks: bool,
}

impl Figures {
    pub(crate) fn apply(self, pieces: &mut Pieces) {
        if let Some(zero) = self.zero {
            for (_, text) in &mut pieces.0 {
                if text.contains(|c: char| c.is_ascii_digit()) {
                    *text = text.chars().map(|c| c.to_digit(10).and_then(|n| char::from_u32(u32::from(zero) + n)).unwrap_or(c)).collect();
                }
            }
        }
        if self.has_arabic_marks {
            for i in 0..pieces.0.len() {
                let mark = match pieces.0[i].0 {
                    "decimal" => "٫",
                    "group" => "٬",
                    LITERAL if pieces.0.get(i + 1).is_some_and(|(kind, _)| *kind == "fractionalSecond") => "٫",
                    _ => continue,
                };
                pieces.0[i].1 = String::from(mark);
            }
        }
    }
}

pub(crate) enum Numeric {
    Finite(Decimal),
    NotANumber,
    Infinite(bool),
}

impl From<f64> for Numeric {
    fn from(x: f64) -> Self {
        if x.is_nan() {
            Self::NotANumber
        } else if x.is_infinite() {
            Self::Infinite(x < 0.0)
        } else {
            Decimal::try_from_f64(x, FloatPrecision::RoundTrip).map_or(Self::NotANumber, Self::Finite)
        }
    }
}

impl Numeric {
    pub(crate) fn read<'scope>(a: &mut Scope<'scope, '_>, v: Value<'scope>) -> Result<Self, Error> {
        let p = a.to_primitive(v, Hint::Number)?;
        match p.kind() {
            ValueKind::BigInt(b) => Ok(Decimal::try_from_str(&a.bigint_text(&b.0, 10)?).map_or(Self::NotANumber, Self::Finite)),
            ValueKind::String(s) => {
                let t = s.trim();
                // What is beyond all numbers, or too small for one, is so for texts too.
                let x = a.to_number(p)?;
                if x.is_infinite() || x == 0.0 || x.is_nan() {
                    return Ok(Self::from(x));
                }
                let exact = if t.is_empty() { Some(Decimal::from(0u8)) } else { Decimal::try_from_str(t).ok() };
                match exact {
                    Some(d) => Ok(Self::Finite(d)),
                    None => Ok(Self::from(x)),
                }
            }
            _ => Ok(Self::from(a.to_number(p)?)),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Settings {
    locale: String,
    numbering_system: String,
    style: Style,
    currency: Option<(String, CurrencyDisplay, CurrencySign)>,
    unit: Option<(String, UnitDisplay)>,
    notation: Notation,
    compact_display: Option<CompactDisplay>,
    digits: Digits,
    grouping: Option<Grouping>,
    sign_display: SignDisplay,
}

/// How a language writes percentages, or amounts in one currency: where the number, the currency and the sign go.
struct Template {
    plain: String,
    minus: String,
    plus: String,
    currency: String,
    /// What other text is, spaces aside.
    other: &'static str,
}

impl Template {
    /// Puts `number`, which starts or ends with its sign, into its place.
    fn fill(&self, number: Pieces) -> Pieces {
        let (sign, number): (alloc::vec::Vec<_>, alloc::vec::Vec<_>) = number.0.into_iter().partition(|(k, _)| matches!(*k, "minusSign" | "plusSign"));
        let text = match sign.first() {
            None => &self.plain,
            Some(("minusSign", _)) => &self.minus,
            Some(_) => &self.plus,
        };
        let mut out = Pieces::default();
        for piece in text.split_inclusive([NUMBER_MARK, CURRENCY_MARK, SIGN_MARK].map(|m| m.chars().next().unwrap_or_default())) {
            let (before, mark) = match [NUMBER_MARK, CURRENCY_MARK, SIGN_MARK].iter().find_map(|m| piece.strip_suffix(m).map(|before| (before, *m))) {
                Some(found) => found,
                None => (piece, ""),
            };
            NumberFormat::affix(&mut out, before, self.other);
            match mark {
                NUMBER_MARK => number.iter().for_each(|(k, t)| out.push(k, t)),
                CURRENCY_MARK => out.push("currency", &self.currency),
                SIGN_MARK => sign.iter().for_each(|(k, t)| out.push(k, t)),
                _ => {}
            }
        }
        out
    }

    fn percent(locale: &Locale) -> Option<Self> {
        let data_locale = DataLocale::from(&locale.id);
        let request = DataRequest { id: DataIdentifierBorrowed::for_locale(&data_locale), ..DataRequest::default() };
        let loaded = DataProvider::<DecimalPercentV1>::load(&icu_experimental::provider::Baked, request).ok()?;
        let patterns = loaded.payload.get();
        let signed = patterns.signed_pattern.interpolate_to_string((NUMBER_MARK, SIGN_MARK));
        let plain = patterns.unsigned_pattern.interpolate_to_string([NUMBER_MARK]);
        Some(Self { plain, minus: signed.clone(), plus: signed, currency: String::new(), other: "percentSign" })
    }

    fn currency(locale: &Locale, code: &str, display: CurrencyDisplay, usage: CurrencySign) -> Option<Self> {
        let data_locale = DataLocale::from(&locale.id);
        let baked = &icu_experimental::provider::Baked;
        let symbol = |attribute: &str| {
            let mut metadata = DataRequestMetadata::default();
            metadata.silent = true;
            let id = DataIdentifierBorrowed::for_marker_attributes_and_locale(DataMarkerAttributes::try_from_str(attribute).ok()?, &data_locale);
            let loaded = DataProvider::<CurrencySymbolsV1>::load(baked, DataRequest { id, metadata }).ok()?;
            Some(String::from(loaded.payload.get().as_str())).filter(|s| !s.is_empty())
        };
        let currency = match display {
            CurrencyDisplay::NarrowSymbol => symbol(&format!("{code}n")).or_else(|| symbol(code)),
            CurrencyDisplay::Symbol => symbol(code),
            CurrencyDisplay::Code | CurrencyDisplay::Name => None,
        }
        .unwrap_or_else(|| String::from(code));
        let request = DataRequest { id: DataIdentifierBorrowed::for_locale(&data_locale), ..DataRequest::default() };
        let loaded = DataProvider::<CurrencyEssentialsV1>::load(baked, request).ok()?;
        let patterns = loaded.payload.get();
        // A currency that is written with letters, like CHF, stands apart from the number.
        let starts = currency.chars().next().is_some_and(char::is_alphabetic);
        let ends = currency.chars().next_back().is_some_and(char::is_alphabetic);
        let (plain, minus) = match usage {
            CurrencySign::Standard => (patterns.get_positive(starts, ends), patterns.get_negative(starts, ends)),
            CurrencySign::Accounting => (patterns.get_positive_accounting(starts, ends), patterns.get_negative_accounting(starts, ends)),
        };
        let plain = plain.interpolate_to_string((NUMBER_MARK, CURRENCY_MARK));
        let signed = format!("{SIGN_MARK}{plain}");
        let minus = minus.map_or_else(|| signed.clone(), |p| p.interpolate_to_string((NUMBER_MARK, CURRENCY_MARK)).replace('-', SIGN_MARK));
        let plus = if minus.contains(SIGN_MARK) { minus.clone() } else { signed };
        Some(Self { plain, minus, plus, currency, other: LITERAL })
    }
}

thread_local! {
    static USUAL: Usual<(), NumberFormat> = const { Usual::new() };
    static RECENT: Recent<Settings, NumberFormat> = const { Recent::new() };
}

pub(crate) struct NumberFormat {
    template: Option<Template>,
    decimal: DecimalFormatter,
    exponent: DecimalFormatter,
    compact: Option<CompactDecimalFormatter>,
    digits: Figures,
    cldr: Cldr,
    settings: Settings,
}

struct NumberData;

impl LocaleData for NumberData {
    const KEYS: &'static [ExtKey] = &[ExtKey::Numbering];

    fn default_value(_: ExtKey, locale: &Locale) -> Option<String> {
        Some(NumberFormat::default_numbering(locale))
    }

    fn supports(_: ExtKey, value: &str, _: &Locale) -> bool {
        NumberFormat::has_numbering(value)
    }
}

impl NumberFormat {
    pub(crate) fn numbering_systems() -> impl Iterator<Item = &'static str> {
        NUMBERING_SYSTEMS.iter().map(|(name, _)| *name)
    }

    pub(crate) fn has_numbering(name: &str) -> bool {
        Self::numbering_systems().any(|known| known == name)
    }

    /// The numbering system to ask icu4x for, and what to change in what it writes.
    pub(crate) fn numbering(name: &str, cldr: Cldr) -> (Option<NumberingSystem>, Figures) {
        let zero = NUMBERING_SYSTEMS.iter().find(|(known, _)| *known == name).and_then(|(_, zero)| *zero);
        let known = if zero.is_some() { "latn" } else { name };
        // icu4x writes Arabic digits with the marks of the language, unless they are usual there.
        let has_arabic_marks = matches!(name, "arab" | "arabext") && cldr.get("n/native") != Some(name);
        let digits = Figures { zero, has_arabic_marks };
        (Keyword::try_from_str(known).ok().and_then(|k| NumberingSystem::try_from(&k).ok()), digits)
    }

    pub(crate) fn units() -> &'static [&'static str] {
        &SANCTIONED_UNITS
    }

    pub(crate) fn default_numbering(locale: &Locale) -> String {
        let data_locale = DataLocale::from(&locale.id);
        let req = DataRequest { id: DataIdentifierBorrowed::for_locale(&data_locale), ..DataRequest::default() };
        DataProvider::<icu_decimal::provider::DecimalSymbolsV1>::load(&icu_decimal::provider::Baked, req).map_or_else(|_| String::from("latn"), |r| String::from(r.payload.get().numsys()))
    }

    pub(crate) fn valid_numbering(s: &str) -> bool {
        super::collator::Collation::valid_type(s)
    }

    fn well_formed_currency(c: &str) -> bool {
        c.len() == 3 && c.bytes().all(|b| b.is_ascii_alphabetic())
    }

    fn well_formed_unit(u: &str) -> bool {
        let sanctioned = |s: &str| SANCTIONED_UNITS.contains(&s);
        match u.split_once("-per-") {
            Some((n, d)) => sanctioned(n) && sanctioned(d),
            None => sanctioned(u),
        }
    }

    fn currency_digits(code: &str) -> u32 {
        CURRENCY_EXCEPTIONS.iter().find(|(c, _)| *c == code).map_or(CURRENCY_DIGITS, |&(_, d)| d)
    }

    pub(crate) fn new<'scope>(a: &mut Scope<'scope, '_>, locales: Value<'scope>, options: Value<'scope>) -> Result<Arc<Self>, Error> {
        let requested = Tags::list(a, locales)?;
        let options = Options::coerce(a, options)?;
        Self::with_options(a, &requested, options)
    }

    fn with_options<'scope>(a: &mut Scope<'scope, '_>, requested: &[Tag], options: Options<'scope>) -> Result<Arc<Self>, Error> {
        options.matcher(a)?;
        let nu = options.text(a, "numberingSystem")?;
        if nu.as_deref().is_some_and(|n| !Self::valid_numbering(n)) {
            return Err(a.throw(ErrorKind::Range, "Invalid numberingSystem"));
        }
        let resolved = Tags::resolve::<NumberData>(a, requested, &[nu]);
        let style = options.choice(a, "style")?.unwrap_or(Style::Decimal);
        let currency = options.text(a, "currency")?;
        match &currency {
            None if style == Style::Currency => return Err(a.throw(ErrorKind::Type, "Currency code is required with currency style.")),
            Some(c) if !Self::well_formed_currency(c) => return Err(a.throw(ErrorKind::Range, &format!("Invalid currency code : {c}"))),
            _ => {}
        }
        let currency_display = options.choice(a, "currencyDisplay")?.unwrap_or(CurrencyDisplay::Symbol);
        let currency_sign = options.choice(a, "currencySign")?.unwrap_or(CurrencySign::Standard);
        let unit = options.text(a, "unit")?;
        match &unit {
            None if style == Style::Unit => return Err(a.throw(ErrorKind::Type, "Unit is required with unit style.")),
            Some(u) if !Self::well_formed_unit(u) => return Err(a.throw(ErrorKind::Range, &format!("Invalid unit argument '{u}'"))),
            _ => {}
        }
        let unit_display = options.choice(a, "unitDisplay")?.unwrap_or(UnitDisplay::Short);
        let currency = currency.filter(|_| style == Style::Currency).map(|c| (c.to_ascii_uppercase(), currency_display, currency_sign));
        let unit = unit.filter(|_| style == Style::Unit).map(|u| (u, unit_display));
        let notation = options.choice(a, "notation")?.unwrap_or(Notation::Standard);
        let (min_default, max_default) = match (style, &currency) {
            (Style::Currency, Some((code, ..))) if notation == Notation::Standard => {
                let d = Self::currency_digits(code);
                (d, d)
            }
            (Style::Percent, _) => (0, 0),
            _ => (0, DECIMAL_MAX_FRACTION),
        };
        let digits = Digits::read(a, options, min_default, max_default, notation)?;
        let compact_display: CompactDisplay = options.choice(a, "compactDisplay")?.unwrap_or(CompactDisplay::Short);
        let default_grouping = if notation == Notation::Compact { Grouping::Min2 } else { Grouping::Auto };
        let grouping = Self::grouping(a, options, default_grouping)?;
        let sign_display = options.choice(a, "signDisplay")?.unwrap_or(SignDisplay::Auto);
        let numbering_system = String::from(resolved.value(0).unwrap_or("latn"));
        let compact_display = (notation == Notation::Compact).then_some(compact_display);
        let settings = Settings { locale: resolved.tag(), numbering_system, style, currency, unit, notation, compact_display, digits, grouping, sign_display };
        Self::build(a, &resolved.locale, settings)
    }

    pub(crate) fn rounding(a: &Scope<'_, '_>, locale: &Locale, digits: Digits, notation: Notation, compact_display: CompactDisplay) -> Result<Arc<Self>, Error> {
        let settings = Settings {
            locale: locale.to_string(),
            numbering_system: Self::default_numbering(locale),
            style: Style::Decimal,
            currency: None,
            unit: None,
            notation,
            compact_display: (notation == Notation::Compact).then_some(compact_display),
            digits,
            grouping: Some(Grouping::Auto),
            sign_display: SignDisplay::Auto,
        };
        Self::build(a, locale, settings)
    }

    pub(crate) fn rounded(&self, x: &Decimal) -> (Decimal, i16) {
        self.scaled(x)
    }

    fn grouping<'scope>(a: &mut Scope<'scope, '_>, options: Options<'scope>, fallback: Grouping) -> Result<Option<Grouping>, Error> {
        let v = options.value(a, "useGrouping")?;
        match v.kind() {
            ValueKind::Undefined => return Ok(Some(fallback)),
            ValueKind::Bool(true) => return Ok(Some(Grouping::Always)),
            _ if !a.to_boolean(v) => return Ok(None),
            _ => {}
        }
        let s = a.to_string(v)?;
        match Grouping::try_from(s.as_str()) {
            Ok(Grouping::True | Grouping::False) => Ok(Some(fallback)),
            Ok(g) => Ok(Some(g)),
            Err(()) => Err(a.throw(ErrorKind::Range, &format!("Value {} out of range for options property useGrouping", s.as_str()))),
        }
    }

    /// The formatter for `settings`, which name `locale`, too.
    fn build(a: &Scope<'_, '_>, locale: &Locale, settings: Settings) -> Result<Arc<Self>, Error> {
        if let Some(found) = RECENT.with(|recent| recent.find(&settings)) {
            return Ok(found);
        }
        let strategy = match settings.grouping {
            None => GroupingStrategy::Never,
            Some(Grouping::Always) => GroupingStrategy::Always,
            Some(Grouping::Min2) => GroupingStrategy::Min2,
            Some(_) => GroupingStrategy::Auto,
        };
        let mut prefs = DecimalFormatterPreferences::from(&Locale::from(locale.id.clone()));
        let cldr = Cldr::new(locale);
        let (system, digits) = Self::numbering(&settings.numbering_system, cldr);
        prefs.numbering_system = system;
        let failed = |_| a.throw(ErrorKind::Range, "Unsupported number format options");
        let decimal = DecimalFormatter::try_new(prefs, DecimalFormatterOptions::from(strategy)).map_err(failed)?;
        let exponent = DecimalFormatter::try_new(prefs, DecimalFormatterOptions::from(GroupingStrategy::Never)).map_err(failed)?;
        let compact = match settings.compact_display {
            None => None,
            Some(display) => {
                let mut cprefs = CompactDecimalFormatterPreferences::from(&Locale::from(locale.id.clone()));
                cprefs.numbering_system = prefs.numbering_system;
                let copts = CompactDecimalFormatterOptions::from(strategy);
                Some(
                    match display {
                        CompactDisplay::Short => CompactDecimalFormatter::try_new_short(cprefs, copts),
                        CompactDisplay::Long => CompactDecimalFormatter::try_new_long(cprefs, copts),
                    }
                    .map_err(failed)?,
                )
            }
        };
        let template = match &settings.currency {
            Some((code, display, sign)) => Template::currency(locale, code, *display, *sign),
            None if settings.style == Style::Percent => Template::percent(locale),
            None => None,
        };
        let made = Arc::new(Self { template, decimal, exponent, compact, digits, cldr, settings });
        RECENT.with(|recent| recent.keep(made.settings.clone(), Arc::clone(&made)));
        Ok(made)
    }

    fn exponent_for(&self, magnitude: i16) -> i16 {
        match self.settings.notation {
            Notation::Standard => 0,
            Notation::Scientific => magnitude,
            Notation::Engineering => magnitude.div_euclid(ENGINEERING_STEP) * ENGINEERING_STEP,
            Notation::Compact => self.compact.as_ref().map_or(0, |c| i16::from(c.compact_exponent_for_magnitude(magnitude))),
        }
    }

    fn scaled(&self, x: &Decimal) -> (Decimal, i16) {
        if x.absolute.is_zero() {
            return (self.settings.digits.round(x), 0);
        }
        let magnitude = x.absolute.nonzero_magnitude_start();
        let exponent = self.exponent_for(magnitude);
        let mut shifted = x.clone();
        shifted.absolute.multiply_pow10(-exponent);
        let rounded = self.settings.digits.round(&shifted);
        if rounded.absolute.is_zero() || rounded.absolute.nonzero_magnitude_start() == magnitude - exponent {
            return (rounded, exponent);
        }
        let exponent = self.exponent_for(magnitude + 1);
        let mut shifted = x.clone();
        shifted.absolute.multiply_pow10(-exponent);
        (self.settings.digits.round(&shifted), exponent)
    }

    fn number_part(parts: &[&Part]) -> &'static str {
        parts.last().map_or(LITERAL, |p| match p.category {
            "decimal" => p.value,
            _ => LITERAL,
        })
    }

    fn compact_part(parts: &[&Part]) -> &'static str {
        match parts.last() {
            Some(p) if p.category == "decimal" => p.value,
            _ => "compact",
        }
    }

    fn sign(&self, value: &mut Decimal, negative: bool) {
        if negative && value.sign != Sign::Negative {
            value.sign = Sign::Negative;
        }
        value.apply_sign_display(self.settings.sign_display.into());
    }

    fn special(&self, text: &str, kind: &'static str, negative: bool) -> Pieces {
        let zero_like = kind == "nan" && self.settings.sign_display == SignDisplay::ExceptZero;
        let mut probe = Decimal::from(u8::from(!zero_like));
        self.sign(&mut probe, negative);
        let mut out = Pieces::default();
        for (k, t) in Pieces::collect(&self.decimal.format(&probe), Self::number_part).0 {
            if k == "integer" {
                out.push(kind, text);
            } else {
                out.push(k, &t);
            }
        }
        out
    }

    fn finite(&self, x: &Decimal) -> Pieces {
        let mut x = x.clone();
        if self.settings.style == Style::Percent {
            x.absolute.multiply_pow10(PERCENT_SHIFT);
        }
        let negative = x.sign == Sign::Negative;
        let (mut value, exponent) = self.scaled(&x);
        self.sign(&mut value, negative);
        match (&self.compact, self.settings.notation) {
            (Some(c), Notation::Compact) => match c.format_with_exponent(&value, u8::try_from(exponent).unwrap_or(0)) {
                Ok(w) => Self::split_compact(Pieces::collect(&w, Self::compact_part)),
                Err(_) => Pieces::collect(&self.decimal.format(&value), Self::number_part),
            },
            (_, Notation::Scientific | Notation::Engineering) => {
                let mut out = Pieces::collect(&self.decimal.format(&value), Self::number_part);
                out.push("exponentSeparator", self.cldr.get("n/exponential").unwrap_or(EXPONENT));
                if exponent < 0 {
                    out.push("exponentMinusSign", "-");
                }
                let e = Decimal::from(exponent.unsigned_abs());
                let digits = Pieces::collect(&self.exponent.format(&e), Self::number_part);
                for (_, t) in digits.0 {
                    out.push("exponentInteger", &t);
                }
                out
            }
            _ => Pieces::collect(&self.decimal.format(&value), Self::number_part),
        }
    }

    fn split_compact(p: Pieces) -> Pieces {
        let mut out = Pieces::default();
        for (k, t) in p.0 {
            if k != "compact" {
                out.push(k, &t);
                continue;
            }
            let core = t.trim();
            let lead = &t[..t.len() - t.trim_start().len()];
            let tail = &t[t.trim_end().len()..];
            out.push(LITERAL, lead);
            out.push("compact", core);
            out.push(LITERAL, tail);
        }
        out
    }

    pub(crate) fn pieces(&self, x: &Numeric) -> Pieces {
        let body = self.body(x);
        let mut out = match self.outer(self.category(x), x) {
            Some((before, after, kind)) => Self::wrapped(&before, body, &after, kind),
            None => body,
        };
        self.digits.apply(&mut out);
        out
    }

    /// The number with its sign and with what stands for the currency or for percent, but without names.
    fn body(&self, x: &Numeric) -> Pieces {
        let mut out = match x {
            Numeric::NotANumber => self.special(self.cldr.get("n/nan").unwrap_or(NAN), "nan", false),
            Numeric::Infinite(negative) => self.special(INFINITY, "infinity", *negative),
            Numeric::Finite(d) => self.finite(d),
        };
        match &self.template {
            Some(_) if matches!(self.settings.currency, Some((_, CurrencyDisplay::Name, _))) => out,
            Some(template) => template.fill(out),
            None if self.settings.style == Style::Percent => {
                out.push("percentSign", PERCENT);
                out
            }
            None => out,
        }
    }

    /// What stands before and after the number if a unit or the name of a currency goes with it, and what they are.
    fn outer(&self, category: PluralCategory, amount: &Numeric) -> Option<(String, String, &'static str)> {
        if let Some((code, CurrencyDisplay::Name, _)) = &self.settings.currency {
            let (before, after) = self.currency_name(code, amount).unwrap_or_else(|| (String::new(), format!(" {code}")));
            return Some((before, after, "currency"));
        }
        let (unit, display) = self.settings.unit.as_ref()?;
        let pattern = self.unit_pattern(unit, *display, category).unwrap_or_else(|| format!("{{0}} {unit}"));
        let (before, after) = pattern.split_once("{0}")?;
        Some((String::from(before), String::from(after), "unit"))
    }

    fn plural_rules(&self) -> Option<PluralRulesWithRanges<PluralRules>> {
        let locale = Tags::parse(&self.settings.locale)?;
        let mut options = icu_plurals::PluralRulesOptions::default();
        options.rule_type = Some(icu_plurals::PluralRuleType::Cardinal);
        super::plural::Plurals::rules(&locale, options)
    }

    /// Singular or plural, for formats that need to know it.
    fn category(&self, x: &Numeric) -> PluralCategory {
        if self.settings.unit.is_none() {
            return PluralCategory::Other;
        }
        self.plural_rules().map_or(PluralCategory::Other, |rules| rules.rules().category_for(self.operands(x)))
    }

    fn between(&self, from: &Numeric, to: &Numeric) -> PluralCategory {
        self.plural_rules().map_or(PluralCategory::Other, |rules| rules.category_for_range(self.operands(from), self.operands(to)))
    }

    /// A range, as ICU's `NumberRangeFormatter` writes it: what both ends have in common is there only once if it is more than one character.
    fn range(&self, from: &Numeric, to: &Numeric) -> alloc::vec::Vec<(&'static str, Pieces)> {
        let (start, end) = (self.body(from), self.body(to));
        if start.0 == end.0 {
            let mark = self.cldr.get("n/approximatelySign").unwrap_or("~");
            let whole = self.pieces(from);
            return Pieces::range(whole, self.pieces(to), mark, "");
        }
        let is_number = |(kind, _): &(&'static str, String)| !matches!(*kind, LITERAL | "currency" | "percentSign" | "plusSign" | "minusSign");
        let split = |p: &Pieces| {
            let first = p.0.iter().position(is_number).unwrap_or(0);
            let last = p.0.iter().rposition(is_number).map_or(0, |i| i + 1);
            (Pieces(p.0[..first].to_vec()), Pieces(p.0[first..last].to_vec()), Pieces(p.0[last..].to_vec()))
        };
        let ((before, first, after), (before_end, last, after_end)) = (split(&start), split(&end));
        let length = |x: &Pieces, y: &Pieces| x.0.iter().chain(&y.0).map(|(_, text)| text.chars().count()).sum::<usize>();
        let shared = before.0 == before_end.0 && after.0 == after_end.0 && length(&before, &after) > 1;
        let is_repeated = !shared && length(&before, &after) + length(&before_end, &after_end) > 0;
        let has_more = first.0.iter().chain(&last.0).any(|(kind, _)| matches!(*kind, "compact" | "exponentSeparator"));
        let mut dash = String::from(self.cldr.get("n/range").and_then(|p| p.strip_prefix("{0}")?.strip_suffix("{1}")).unwrap_or("–"));
        if (is_repeated || has_more) && !dash.starts_with(char::is_whitespace) {
            dash = format!(" {dash} ");
        }
        let mut middle = Pieces::default();
        middle.push(LITERAL, &dash);
        let mut out = if shared {
            alloc::vec![("shared", before), ("startRange", first), ("shared", middle), ("endRange", last), ("shared", after)]
        } else {
            alloc::vec![("startRange", start), ("shared", middle), ("endRange", end)]
        };
        if let Some((before, after, kind)) = self.outer(self.between(from, to), to) {
            let (mut left, mut right) = (Pieces::default(), Pieces::default());
            Self::affix(&mut left, &before, kind);
            Self::affix(&mut right, &after, kind);
            out.insert(0, ("shared", left));
            out.push(("shared", right));
        }
        for (_, pieces) in &mut out {
            self.digits.apply(pieces);
        }
        out
    }

    fn wrapped(before: &str, number: Pieces, after: &str, kind: &'static str) -> Pieces {
        let mut out = Pieces::default();
        Self::affix(&mut out, before, kind);
        for (k, t) in number.0 {
            out.push(k, &t);
        }
        Self::affix(&mut out, after, kind);
        out
    }

    /// What stands before and after the number when the currency's name is written out: "5.00 US dollars".
    fn currency_name(&self, code: &str, amount: &Numeric) -> Option<(String, String)> {
        let locale = Tags::parse(&self.settings.locale)?;
        let data_locale = DataLocale::from(&locale.id);
        let baked = &icu_experimental::provider::Baked;
        let mut metadata = DataRequestMetadata::default();
        metadata.silent = true;
        let id = DataIdentifierBorrowed::for_marker_attributes_and_locale(DataMarkerAttributes::try_from_str(code).ok()?, &data_locale);
        let names = DataProvider::<CurrencyExtendedDataV1>::load(baked, DataRequest { id, metadata }).ok()?.payload;
        let request = DataRequest { id: DataIdentifierBorrowed::for_locale(&data_locale), ..DataRequest::default() };
        let patterns = DataProvider::<CurrencyPatternsDataV1>::load(baked, request).ok()?.payload;
        let rules = PluralRules::try_new_cardinal(icu_plurals::PluralRulesPreferences::from(&*locale)).ok()?;
        let operands = self.operands(amount);
        let filled = patterns.get().get(operands, &rules).interpolate_to_string((NUMBER_MARK, names.get().get(operands, &rules)));
        let (before, after) = filled.split_once(NUMBER_MARK)?;
        Some((String::from(before), String::from(after)))
    }

    /// The rounded number that decides between singular and plural.
    fn counted(&self, x: &Decimal) -> Decimal {
        let (mut value, exponent) = self.rounded(x);
        // "1E4 bits" and "1K days": all of the number counts, not the 1 in front. Many sites load their own
        // `Intl.NumberFormat` if they find this wrong (the test in @formatjs/intl-numberformat).
        if self.settings.notation != Notation::Standard {
            value.absolute.multiply_pow10(exponent);
        }
        value
    }

    /// What decides between singular and plural.
    fn operands(&self, x: &Numeric) -> icu_plurals::PluralOperands {
        match x {
            Numeric::Finite(d) => icu_plurals::PluralOperands::from(&self.counted(d)),
            _ => icu_plurals::PluralOperands::from(0u8),
        }
    }

    /// Adds `text`, what is not space in it as `kind`.
    fn affix(out: &mut Pieces, text: &str, kind: &'static str) {
        let word = text.trim_matches(char::is_whitespace);
        let Some(at) = text.find(word).filter(|_| !word.is_empty()) else {
            out.push(LITERAL, text);
            return;
        };
        out.push(LITERAL, &text[..at]);
        out.push(kind, word);
        out.push(LITERAL, &text[at + word.len()..]);
    }

    /// The pattern for amounts of `unit`, with `{0}` where the number goes.
    fn unit_pattern(&self, unit: &str, display: UnitDisplay, category: PluralCategory) -> Option<String> {
        let category = match category {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => "other",
        };
        let width = display.name();
        let amount = |unit: &str, category: &str| self.cldr.get(&format!("u/{width}/{unit}/{category}")).or_else(|| self.cldr.get(&format!("u/{width}/{unit}/other")));
        if let Some(pattern) = amount(unit, category) {
            return Some(String::from(pattern));
        }
        let (of, per) = unit.split_once("-per-")?;
        let of = amount(of, category)?;
        if let Some(pattern) = self.cldr.get(&format!("u/{width}/{per}/per")) {
            return Some(pattern.replace("{0}", of));
        }
        let name = amount(per, "one")?.replace("{0}", "");
        Some(self.cldr.get(&format!("u/{width}/per")).unwrap_or("{0}/{1}").replace("{1}", name.trim()).replace("{0}", of))
    }

    pub(crate) fn format(&self, x: &Numeric) -> String {
        self.pieces(x).text()
    }
}

impl Settings {
    fn resolved<'scope>(&self, a: &mut Scope<'scope, '_>) -> Result<Value<'scope>, Error> {
        let o = a.object();
        let text = |a: &mut Scope<'scope, '_>, s: &str| -> Value<'scope> { a.string(s).into() };
        let d = &self.digits;
        let mut fields: alloc::vec::Vec<(&str, Value<'scope>)> =
            alloc::vec![("locale", text(a, &self.locale)), ("numberingSystem", text(a, &self.numbering_system)), ("style", text(a, self.style.name())),];
        if let Some((code, display, sign)) = &self.currency {
            fields.push(("currency", text(a, code)));
            fields.push(("currencyDisplay", text(a, display.name())));
            fields.push(("currencySign", text(a, sign.name())));
        }
        if let Some((unit, display)) = &self.unit {
            fields.push(("unit", text(a, unit)));
            fields.push(("unitDisplay", text(a, display.name())));
        }
        d.precision_fields(&mut fields);
        let grouping = self.grouping.map_or(Value::from(false), |g| text(a, g.name()));
        fields.push(("useGrouping", grouping));
        fields.push(("notation", text(a, self.notation.name())));
        if let Some(c) = self.compact_display {
            fields.push(("compactDisplay", text(a, c.name())));
        }
        fields.push(("signDisplay", text(a, self.sign_display.name())));
        d.rounding_fields(a, &mut fields);
        for (k, v) in fields {
            Tags::put(a, o, k, v)?;
        }
        Ok(o.into())
    }
}

pub(crate) struct NumberFormats;

impl NumberFormats {
    fn usual<'scope>(a: &mut Scope<'scope, '_>, args: &[Value<'scope>]) -> Result<Arc<NumberFormat>, Error> {
        USUAL.with(|usual| usual.get(a, (), args, |a| NumberFormat::new(a, args.at(0), args.at(1))))
    }

    pub(crate) fn construct<'scope>(a: &mut Scope<'scope, '_>, ctor: JsObject<'scope>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let proto = Hosted::proto(a, ctor, this);
        let nf = Self::usual(a, args)?;
        let made = Hosted::alloc(a, Service::Number(nf), proto);
        Hosted::chained(a, ctor, this, made)
    }

    fn own<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>) -> Result<Value<'scope>, Error> {
        let proto = a.context.intl_protos[1];
        Hosted::unchained(a, this, proto, |service| matches!(service, Service::Number(_)))
    }

    fn with<'scope, R>(a: &Scope<'scope, '_>, this: Value<'scope>, method: &str, f: impl FnOnce(&NumberFormat) -> R) -> Result<R, Error> {
        Hosted::with(a, this, |h| match &h.service {
            Service::Number(n) => Some(f(n)),
            _ => None,
        })
        .ok_or_else(|| Hosted::incompatible(a, method))
    }

    fn format_bound<'scope>(a: &mut Scope<'scope, '_>, f: JsObject<'scope>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let target = Hosted::slot(f, TARGET_SLOT).unwrap_or_default();
        let x = Numeric::read(a, args.at(0))?;
        let s = Self::with(a, target, "format", |n| n.format(&x))?;
        Ok(a.string_from(&s, s.is_ascii()).into())
    }

    pub(crate) fn format<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let this = Self::own(a, this)?;
        Self::with(a, this, "get Intl.NumberFormat.prototype.format", |_| ())?;
        Hosted::bound(a, this, Self::format_bound, 1).map(Value::from).ok_or_else(|| Hosted::incompatible(a, "format"))
    }

    pub(crate) fn format_to_parts<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::with(a, this, "Intl.NumberFormat.prototype.formatToParts", |_| ())?;
        let x = Numeric::read(a, args.at(0))?;
        let pieces = Self::with(a, this, "formatToParts", |n| n.pieces(&x))?;
        pieces.array(a)
    }

    /// Both ends of a range, formatted.
    fn range<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>], method: &str) -> Result<alloc::vec::Vec<(&'static str, Pieces)>, Error> {
        Self::with(a, this, method, |_| ())?;
        if args.at(0) == Value::Undefined || args.at(1) == Value::Undefined {
            return Err(a.throw(ErrorKind::Type, "A range needs a start and an end"));
        }
        let from = Numeric::read(a, args.at(0))?;
        let to = Numeric::read(a, args.at(1))?;
        if matches!((&from, &to), (Numeric::NotANumber, _) | (_, Numeric::NotANumber)) {
            return Err(a.throw(ErrorKind::Range, "A range cannot start or end at NaN"));
        }
        Self::with(a, this, method, |n| {
            n.range(&from, &to)
        })
    }

    pub(crate) fn format_range<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let range = Self::range(a, this, args, "Intl.NumberFormat.prototype.formatRange")?;
        let text: String = range.iter().map(|(_, pieces)| pieces.text()).collect();
        Ok(a.string(&text).into())
    }

    pub(crate) fn format_range_to_parts<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let range = Self::range(a, this, args, "Intl.NumberFormat.prototype.formatRangeToParts")?;
        Pieces::range_array(a, &range)
    }

    pub(crate) fn resolved_options<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let this = Self::own(a, this)?;
        let settings = Self::with(a, this, "Intl.NumberFormat.prototype.resolvedOptions", |n| n.settings.clone())?;
        settings.resolved(a)
    }

    pub(crate) fn to_locale_string<'scope>(a: &mut Scope<'scope, '_>, x: &Numeric, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let nf = Self::usual(a, args)?;
        let s = nf.format(x);
        Ok(a.string_from(&s, s.is_ascii()).into())
    }

    pub(crate) fn number_to_locale_string<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let ValueKind::Number(x) = this.unwrapped().kind() else {
            return Err(a.throw(ErrorKind::Type, "Number.prototype.toLocaleString requires that 'this' be a Number"));
        };
        Self::to_locale_string(a, &Numeric::from(x), args)
    }

    pub(crate) fn bigint_to_locale_string<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let x = match this.unwrapped().kind() {
            ValueKind::BigInt(b) => Decimal::try_from_str(&b.0.to_string()).map_or(Numeric::NotANumber, Numeric::Finite),
            _ => return Err(a.throw(ErrorKind::Type, "BigInt.prototype.toLocaleString requires that 'this' be a BigInt")),
        };
        Self::to_locale_string(a, &x, args)
    }
}
