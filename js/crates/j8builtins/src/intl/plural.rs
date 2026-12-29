use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use icu_locale_core::Locale;
use icu_plurals::provider::rules::reference::ast;
use icu_plurals::provider::rules::runtime::ast::Rule;
use icu_plurals::provider::{PluralRulesData, PluralsCardinalV1, PluralsOrdinalV1};
use icu_plurals::{PluralCategory, PluralOperands, PluralRuleType, PluralRules, PluralRulesOptions, PluralRulesPreferences, PluralRulesWithRanges};
use icu_provider::prelude::*;
use j8framework::{Error, ErrorKind, JsObject, Scope, Value, ValueKind};

use super::cldr::Cldr;
use super::locale::{ExtKey, LocaleData, Options, Tags, choices};
use super::number::{CompactDisplay, Digits, Notation, NumberFormat, Numeric};

use super::service::{Hosted, Service};
use crate::Args;

choices! {
    PluralType { Cardinal = "cardinal", Ordinal = "ordinal" }
}

const PLURAL_MAX_FRACTION: u32 = 3;
const CATEGORY_ORDER: [PluralCategory; 6] = [PluralCategory::Zero, PluralCategory::One, PluralCategory::Two, PluralCategory::Few, PluralCategory::Many, PluralCategory::Other];
const OTHER: &str = "other";

struct PluralData;

impl LocaleData for PluralData {
    const KEYS: &'static [ExtKey] = &[];

    fn default_value(_: ExtKey, _: &Locale) -> Option<String> {
        None
    }

    fn supports(_: ExtKey, _: &str, _: &Locale) -> bool {
        false
    }
}

#[derive(Clone)]
struct Settings {
    locale: String,
    kind: PluralType,
    notation: Notation,
    compact_display: Option<CompactDisplay>,
    digits: Digits,
    categories: Vec<&'static str>,
}

/// The plural rules of `cldr.bin` for one language, as data for icu4x.
struct Rules<'l> {
    language: &'l str,
}

impl Rules<'_> {
    /// A rule such as `v = 0 and i % 10 = 1..3,5 or n != 7`.
    fn parse(text: &str) -> Option<Rule<'static>> {
        let value = |text: &str| text.trim().parse().ok().map(ast::Value);
        let relation = |text: &str| {
            let (left, operator, right) = match text.split_once("!=") {
                Some((left, right)) => (left, ast::Operator::NotEq, right),
                None => text.split_once('=').map(|(left, right)| (left, ast::Operator::Eq, right))?,
            };
            let (operand, modulus) = left.split_once('%').map_or((left, None), |(operand, modulus)| (operand, Some(modulus)));
            let operand = match operand.trim() {
                "n" => ast::Operand::N,
                "i" => ast::Operand::I,
                "v" => ast::Operand::V,
                "w" => ast::Operand::W,
                "f" => ast::Operand::F,
                "t" => ast::Operand::T,
                "c" => ast::Operand::C,
                "e" => ast::Operand::E,
                _ => return None,
            };
            let modulus = match modulus {
                Some(modulus) => Some(value(modulus)?),
                None => None,
            };
            let item = |text: &str| match text.split_once("..") {
                Some((from, to)) => Some(ast::RangeListItem::Range(value(from)?..=value(to)?)),
                None => value(text).map(ast::RangeListItem::Value),
            };
            let range_list = ast::RangeList(right.split(',').map(item).collect::<Option<Vec<_>>>()?);
            Some(ast::Relation { expression: ast::Expression { operand, modulus }, operator, range_list })
        };
        let all = |text: &str| text.split(" and ").map(relation).collect::<Option<Vec<_>>>().map(ast::AndCondition);
        let condition = ast::Condition(text.split(" or ").map(all).collect::<Option<Vec<_>>>()?);
        Rule::try_from(&ast::Rule { condition, samples: None }).ok()
    }

    fn load(&self, kind: &str) -> PluralRulesData<'static> {
        let rule = |category: &str| Cldr::root().get(&alloc::format!("p/{kind}/{}/{category}", self.language)).and_then(Self::parse);
        PluralRulesData { zero: rule("zero"), one: rule("one"), two: rule("two"), few: rule("few"), many: rule("many") }
    }
}

impl DataProvider<PluralsCardinalV1> for Rules<'_> {
    fn load(&self, _: DataRequest<'_>) -> Result<DataResponse<PluralsCardinalV1>, DataError> {
        Ok(DataResponse { metadata: DataResponseMetadata::default(), payload: DataPayload::from_owned(Rules::load(self, "cardinal")) })
    }
}

impl DataProvider<PluralsOrdinalV1> for Rules<'_> {
    fn load(&self, _: DataRequest<'_>) -> Result<DataResponse<PluralsOrdinalV1>, DataError> {
        Ok(DataResponse { metadata: DataResponseMetadata::default(), payload: DataPayload::from_owned(Rules::load(self, "ordinal")) })
    }
}

pub(crate) struct Plurals {
    rules: PluralRulesWithRanges<PluralRules>,
    rounding: Arc<NumberFormat>,
    settings: Settings,
}

impl Plurals {
    /// The rules of the language of `locale`. icu4x has them for the larger half of the languages.
    pub(crate) fn rules(locale: &Locale, options: PluralRulesOptions) -> Option<PluralRulesWithRanges<PluralRules>> {
        let prefs = PluralRulesPreferences::from(locale);
        let known = PluralRulesWithRanges::try_new(prefs, options).ok()?;
        if known.rules().categories().count() > 1 {
            return Some(known);
        }
        let own = PluralRules::try_new_unstable(&Rules { language: locale.id.language.as_str() }, prefs, options).ok()?;
        PluralRulesWithRanges::try_new_with_rules(prefs, own).ok()
    }

    fn name(c: PluralCategory) -> &'static str {
        match c {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => OTHER,
        }
    }

    fn new<'scope>(a: &mut Scope<'scope, '_>, locales: Value<'scope>, options: Value<'scope>) -> Result<Self, Error> {
        let requested = Tags::list(a, locales)?;
        let options = Options::coerce(a, options)?;
        options.matcher(a)?;
        let kind = options.choice(a, "type")?.unwrap_or(PluralType::Cardinal);
        let notation = options.choice(a, "notation")?.unwrap_or(Notation::Standard);
        let compact_display = options.choice(a, "compactDisplay")?.unwrap_or(CompactDisplay::Short);
        let digits = Digits::read(a, options, 0, PLURAL_MAX_FRACTION, notation)?;
        let resolved = Tags::resolve::<PluralData>(a, &requested, &[]);
        let locale = Locale::from(resolved.locale.id.clone());
        let mut opts = PluralRulesOptions::default();
        opts.rule_type = Some(match kind {
            PluralType::Cardinal => PluralRuleType::Cardinal,
            PluralType::Ordinal => PluralRuleType::Ordinal,
        });
        let rules = Self::rules(&locale, opts).ok_or_else(|| a.throw(ErrorKind::Range, "Unsupported plural rules options"))?;
        let rounding = NumberFormat::rounding(a, &locale, digits, notation, compact_display)?;
        let categories = CATEGORY_ORDER.into_iter().filter(|c| rules.rules().categories().any(|k| k == *c)).map(Self::name).collect();
        let settings = Settings { locale: resolved.tag(), kind, notation, compact_display: (notation == Notation::Compact).then_some(compact_display), digits, categories };
        Ok(Self { rules, rounding, settings })
    }

    fn operands(&self, x: &Numeric) -> Option<PluralOperands> {
        let Numeric::Finite(d) = x else { return None };
        let (rounded, exponent) = self.rounding.rounded(d);
        Some(match u8::try_from(exponent) {
            Ok(e) if e > 0 => PluralOperands::from_significand_and_exponent(&rounded.absolute, e),
            _ => PluralOperands::from(&rounded),
        })
    }

    fn select(&self, x: &Numeric) -> &'static str {
        self.operands(x).map_or(OTHER, |o| Self::name(self.rules.rules().category_for(o)))
    }

    fn select_range(&self, x: &Numeric, y: &Numeric) -> &'static str {
        match (self.operands(x), self.operands(y)) {
            (Some(s), Some(e)) => Self::name(self.rules.category_for_range(s, e)),
            _ => OTHER,
        }
    }
}

impl Settings {
    fn resolved<'scope>(&self, a: &mut Scope<'scope, '_>) -> Result<Value<'scope>, Error> {
        let o = a.object();
        let mut fields: Vec<(&str, Value<'scope>)> =
            alloc::vec![("locale", a.string(&self.locale).into()), ("type", a.string(self.kind.name()).into()), ("notation", a.string(self.notation.name()).into()),];
        if let Some(c) = self.compact_display {
            fields.push(("compactDisplay", a.string(c.name()).into()));
        }
        self.digits.precision_fields(&mut fields);
        let categories: Vec<String> = self.categories.iter().map(|c| String::from(*c)).collect();
        fields.push(("pluralCategories", Tags::strings(a, &categories)));
        self.digits.rounding_fields(a, &mut fields);
        for (k, v) in fields {
            Tags::put(a, o, k, v)?;
        }
        Ok(o.into())
    }
}

pub(crate) struct PluralRulesBuiltins;

impl PluralRulesBuiltins {
    pub(crate) fn construct<'scope>(a: &mut Scope<'scope, '_>, ctor: JsObject<'scope>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        if matches!(a.new_target.kind(), ValueKind::Undefined) {
            return Err(a.throw(ErrorKind::Type, "Constructor Intl.PluralRules requires 'new'"));
        }
        let proto = Hosted::proto(a, ctor, this);
        let p = Plurals::new(a, args.at(0), args.at(1))?;
        Ok(Hosted::alloc(a, Service::Plural(Box::new(p)), proto).into())
    }

    fn with<'scope, R>(a: &Scope<'scope, '_>, this: Value<'scope>, method: &str, f: impl FnOnce(&Plurals) -> R) -> Result<R, Error> {
        Hosted::with(a, this, |h| match &h.service {
            Service::Plural(p) => Some(f(p)),
            _ => None,
        })
        .ok_or_else(|| Hosted::incompatible(a, method))
    }

    pub(crate) fn select<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::with(a, this, "Intl.PluralRules.prototype.select", |_| ())?;
        let x = Numeric::read(a, args.at(0))?;
        let c = Self::with(a, this, "select", |p| p.select(&x))?;
        Ok(a.string(c).into())
    }

    pub(crate) fn select_range<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Self::with(a, this, "Intl.PluralRules.prototype.selectRange", |_| ())?;
        if matches!(args.at(0).kind(), ValueKind::Undefined) || matches!(args.at(1).kind(), ValueKind::Undefined) {
            return Err(a.throw(ErrorKind::Type, "start and end must be defined"));
        }
        let x = Numeric::read(a, args.at(0))?;
        let y = Numeric::read(a, args.at(1))?;
        if matches!((&x, &y), (Numeric::NotANumber, _) | (_, Numeric::NotANumber)) {
            return Err(a.throw(ErrorKind::Range, "start and end must be numbers"));
        }
        let c = Self::with(a, this, "selectRange", |p| p.select_range(&x, &y))?;
        Ok(a.string(c).into())
    }

    pub(crate) fn resolved_options<'scope>(a: &mut Scope<'scope, '_>, this: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let settings = Self::with(a, this, "Intl.PluralRules.prototype.resolvedOptions", |p| p.settings.clone())?;
        settings.resolved(a)
    }
}
