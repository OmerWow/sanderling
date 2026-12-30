//! Texts of the Unicode Common Locale Data Repository that icu4x does not carry.
//!
//! `cldr.bin` is made by `tools/cldr_extra.py`, which describes it, from the release of the data that icu4x is made from.

use alloc::borrow::Cow;
use alloc::string::String;
use core::ops::Range;

use icu_locale::fallback::{LocaleFallbackConfig, LocaleFallbacker};
use icu_locale_core::Locale;
use icu_provider::DataLocale;

static DATA: &[u8] = include_bytes!("cldr.bin");

const HEAD: usize = 12;
const LOCALE_BYTES: usize = 8;
const ENTRY_BYTES: usize = 4;
const NO_PARENT: usize = 0xffff;

fn u16_at(at: usize) -> usize {
    DATA.get(at..at + 2).map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

fn u32_at(at: usize) -> usize {
    DATA.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Texts one after the other, behind the places where they end.
#[derive(Clone, Copy)]
struct Texts {
    count: usize,
    at: usize,
}

impl Texts {
    fn start(self) -> usize {
        self.at + 4 * (self.count + 1)
    }

    fn get(self, i: usize) -> &'static str {
        let range = self.start() + u32_at(self.at + 4 * i)..self.start() + u32_at(self.at + 4 * i + 4);
        DATA.get(range).and_then(|b| str::from_utf8(b).ok()).unwrap_or_default()
    }

    fn end(self) -> usize {
        self.start() + u32_at(self.at + 4 * self.count)
    }

    /// Which text is `wanted`. They are sorted.
    fn find(self, wanted: &str) -> Option<usize> {
        search(0..self.count, |i| self.get(i).as_bytes().cmp(wanted.as_bytes()))
    }
}

fn search(range: Range<usize>, order: impl Fn(usize) -> core::cmp::Ordering) -> Option<usize> {
    let Range { start: mut low, end: mut high } = range;
    while low < high {
        let middle = usize::midpoint(low, high);
        match order(middle) {
            core::cmp::Ordering::Equal => return Some(middle),
            core::cmp::Ordering::Less => low = middle + 1,
            core::cmp::Ordering::Greater => high = middle,
        }
    }
    None
}

/// The texts for one language, or for a language in one region.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cldr {
    locale: usize,
}

impl Cldr {
    fn keys() -> Texts {
        Texts { count: u32_at(0), at: HEAD }
    }

    fn strings() -> Texts {
        Texts { count: u32_at(4), at: Self::keys().end() }
    }

    fn named(name: &str) -> Option<usize> {
        let (strings, count) = (Self::strings(), u32_at(8));
        let at = strings.end();
        search(0..count, |i| strings.get(u16_at(at + i * LOCALE_BYTES)).as_bytes().cmp(name.as_bytes()))
    }

    pub(crate) fn new(locale: &Locale) -> Self {
        let mut chain = LocaleFallbacker::new().for_config(LocaleFallbackConfig::default()).fallback_for(DataLocale::from(&locale.id));
        loop {
            let id = chain.get();
            if id.is_unknown() {
                return Self::root();
            }
            let name: Cow<'_, str> = writeable::Writeable::write_to_string(id);
            if let Some(locale) = Self::named(&name) {
                return Self { locale };
            }
            chain.step();
        }
    }

    /// What holds where no language says anything else.
    pub(crate) fn root() -> Self {
        Self { locale: Self::named("und").unwrap_or_default() }
    }

    fn entries(locale: usize) -> Range<usize> {
        let at = Self::strings().end();
        let end = |i: usize| u32_at(at + i * LOCALE_BYTES + 4);
        (if locale == 0 { 0 } else { end(locale - 1) })..end(locale)
    }

    /// The text named `key`.
    pub(crate) fn get(self, key: &str) -> Option<&'static str> {
        let key = Self::keys().find(key)?;
        let strings = Self::strings();
        let locales = strings.end();
        let entries = locales + u32_at(8) * LOCALE_BYTES;
        let mut locale = self.locale;
        loop {
            if let Some(i) = search(Self::entries(locale), |i| u16_at(entries + i * ENTRY_BYTES).cmp(&key)) {
                return Some(strings.get(u16_at(entries + i * ENTRY_BYTES + 2))).filter(|text| !text.is_empty());
            }
            locale = u16_at(locales + locale * LOCALE_BYTES + 2);
            if locale == NO_PARENT {
                return None;
            }
        }
    }

    /// The names that start with `prefix`, without it, and their texts, sorted by name.
    pub(crate) fn all(self, prefix: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
        let keys = Self::keys();
        let first = {
            let (mut low, mut high) = (0, keys.count);
            while low < high {
                let middle = usize::midpoint(low, high);
                if keys.get(middle) < prefix { low = middle + 1 } else { high = middle }
            }
            low
        };
        (first..keys.count).map(move |i| keys.get(i)).map_while(move |key| key.strip_prefix(prefix).map(|rest| (key, rest))).filter_map(move |(key, rest)| Some((rest, self.get(key)?)))
    }

    /// The clocks that `locale` uses in `region`, the usual one first: "h", "H", "K" or "k".
    pub(crate) fn clocks(language: &str, region: &str) -> String {
        let find = |place: &str| Self::root().get(&alloc::format!("hours/{place}"));
        let found = find(&alloc::format!("{language}-{region}")).or_else(|| find(region)).or_else(|| find("001")).unwrap_or("H");
        let mut out = String::new();
        for clock in found.chars().filter(|c| matches!(c, 'h' | 'H' | 'K' | 'k')) {
            if !out.contains(clock) {
                out.push(clock);
            }
        }
        out
    }
}
