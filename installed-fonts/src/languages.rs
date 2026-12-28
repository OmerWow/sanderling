//! Which characters each language needs, and how the names of languages compare.

use std::cmp::Ordering;
use std::sync::LazyLock;

use crate::chars::{Chars, Page};

/// Made by `examples/pack-languages.rs` from Fontconfig's lists.
static PACKED: &[u8] = include_bytes!("languages.bin");

struct Language {
    name: String,
    chars: Chars,
}

/// Sorted by name.
static LANGUAGES: LazyLock<Vec<Language>> = LazyLock::new(|| unpack(PACKED).unwrap_or_default());

fn unpack(mut data: &[u8]) -> Option<Vec<Language>> {
    let number = |data: &mut &[u8]| {
        data.split_off(..2)
            .map(|two| u16::from_le_bytes([two[0], two[1]]))
    };
    let pages: Vec<Page> = (0..number(&mut data)?)
        .map(|_| {
            let bytes = data.split_off(..32)?;
            Some(std::array::from_fn(|index| {
                u64::from_le_bytes(std::array::from_fn(|byte| bytes[8 * index + byte]))
            }))
        })
        .collect::<Option<_>>()?;
    (0..number(&mut data)?)
        .map(|_| {
            let length = number(&mut data)?;
            let name = str::from_utf8(data.split_off(..usize::from(length))?)
                .ok()?
                .to_owned();
            let chars = (0..number(&mut data)?)
                .map(|_| {
                    Some((
                        number(&mut data)?,
                        *pages.get(usize::from(number(&mut data)?))?,
                    ))
                })
                .collect::<Option<_>>()?;
            Some(Language {
                name,
                chars: Chars::from_pages(chars),
            })
        })
        .collect()
}

/// Fonts for one of these are often made of characters of all of them, drawn for that one. They
/// say in their code pages which one it is.
const CHOOSY: [(u32, &str); 4] = [(17, "ja"), (18, "zh-cn"), (19, "ko"), (20, "zh-tw")];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Likeness {
    Same,
    OtherCountry,
    Different,
}

/// Compares names such as `pt-br`.
pub fn compare(first: &str, second: &str) -> Likeness {
    let mut seconds = second
        .bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .chain([0]);
    let mut unknown = first.len() >= 3
        && first.as_bytes()[..3].eq_ignore_ascii_case(b"und")
        && matches!(first.as_bytes().get(3), None | Some(b'-'));
    let mut likeness = Likeness::Different;
    let ends = |byte: u8| matches!(byte, 0 | b'-');
    for (index, one) in first
        .bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .chain([0])
        .enumerate()
    {
        let two = seconds.next().unwrap_or(0);
        if one != two {
            if !unknown && ends(one) && ends(two) {
                likeness = Likeness::OtherCountry;
            }
            return likeness;
        }
        if one == 0 {
            return if unknown { likeness } else { Likeness::Same };
        }
        if one == b'-' && !unknown {
            likeness = Likeness::OtherCountry;
        }
        // After "und-" there is something known.
        if index == 3 {
            unknown = false;
        }
    }
    likeness
}

/// Whether they are the same, or one of them leaves out the country.
fn contains(first: &str, second: &str) -> bool {
    let (first, second) = (first.to_ascii_lowercase(), second.to_ascii_lowercase());
    let (short, long) = if first.len() < second.len() {
        (first, second)
    } else {
        (second, first)
    };
    long.strip_prefix(&short)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

fn position(name: &str) -> Option<usize> {
    LANGUAGES
        .binary_search_by(|language| {
            let name = name.bytes().map(|byte| byte.to_ascii_lowercase());
            match language.name.bytes().cmp(name) {
                Ordering::Equal => Ordering::Equal,
                other => other,
            }
        })
        .ok()
}

pub fn is_known(name: &str) -> bool {
    position(name).is_some()
}

/// The languages that a font can write.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Languages {
    known: [u64; 5],
    others: Vec<String>,
}

impl Languages {
    /// From the characters of a font, and the code pages that it says it is for.
    pub fn of(chars: &Chars, code_pages: u32) -> Self {
        let mut choosy = CHOOSY.iter().filter(|(bit, _)| code_pages >> bit & 1 != 0);
        let only = match (choosy.next(), choosy.next()) {
            (Some((_, name)), None) => {
                position(name).map(|index| LANGUAGES[index].chars.pages().len())
            }
            _ => None,
        };
        let mut languages = Self::default();
        for (index, language) in LANGUAGES.iter().enumerate() {
            // Fontconfig tells them apart by this too.
            let left_out = only.is_some_and(|pages| {
                CHOOSY.iter().any(|(_, name)| *name == language.name)
                    && language.chars.pages().len() != pages
            });
            if !left_out && language.chars.is_subset(chars) {
                languages.known[index / 64] |= 1 << (index % 64);
            }
        }
        languages
    }

    pub fn insert(&mut self, name: &str) {
        match position(name) {
            Some(index) => self.known[index / 64] |= 1 << (index % 64),
            None if self.others.iter().any(|other| other == name) => {}
            None => self.others.push(name.into()),
        }
    }

    fn has(&self, index: usize) -> bool {
        self.known[index / 64] >> (index % 64) & 1 != 0
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        let known = (0..LANGUAGES.len()).filter(|index| self.has(*index));
        known
            .map(|index| &*LANGUAGES[index].name)
            .chain(self.others.iter().map(|name| &**name))
    }

    /// How close the closest one is.
    pub fn likeness(&self, name: &str) -> Likeness {
        if position(name).is_some_and(|index| self.has(index)) {
            return Likeness::Same;
        }
        // Names of one language are next to each other. The rest is only for names with two parts.
        let first = name.split('-').next().unwrap_or(name).to_ascii_lowercase();
        let start = LANGUAGES.partition_point(|language| *language.name < *first);
        let near = (start..LANGUAGES.len())
            .take_while(|index| LANGUAGES[*index].name.starts_with(&first))
            .filter(|index| self.has(*index))
            .map(|index| compare(name, &LANGUAGES[index].name));
        let others = self.others.iter().map(|other| compare(name, other));
        near.chain(others).min().unwrap_or(Likeness::Different)
    }

    pub fn likeness_of_any(&self, other: &Languages) -> Likeness {
        other
            .names()
            .map(|name| self.likeness(name))
            .min()
            .unwrap_or(Likeness::Different)
    }

    pub fn contains(&self, other: &Languages) -> bool {
        other
            .names()
            .all(|name| self.names().any(|own| contains(own, name)))
    }

    pub fn union(&self, other: &Languages) -> Languages {
        let mut all = self.clone();
        other.names().for_each(|name| all.insert(name));
        all
    }

    pub fn without(&self, other: &Languages) -> Languages {
        Languages {
            known: std::array::from_fn(|index| self.known[index] & !other.known[index]),
            others: self
                .others
                .iter()
                .filter(|name| !other.others.contains(name))
                .cloned()
                .collect(),
        }
    }
}

/// From the name of a locale such as `de_AT.UTF-8`.
fn from_locale(locale: &str) -> Option<String> {
    let locale = locale.to_ascii_lowercase();
    if matches!(&*locale, "c" | "c.utf-8" | "c.utf8" | "posix") {
        return Some("en".into());
    }
    let (name, modifier) = match locale.split_once('@') {
        Some((name, modifier)) => (name, Some(modifier)),
        None => (&*locale, None),
    };
    let name = name.split('.').next().unwrap_or(name);
    let (language, country) = match name.split_once(['_', '-']) {
        Some((language, country)) => (language, Some(country)),
        None => (name, None),
    };
    let fits = matches!(language.len(), 2 | 3)
        && country.is_none_or(|country| {
            matches!(country.len(), 2 | 3) || country.starts_with('z') && country.len() < 5
        });
    if !fits {
        return None;
    }
    let whole = country.map_or(language.to_owned(), |country| {
        format!("{language}-{country}")
    });
    let candidates = [
        modifier.map(|modifier| format!("{whole}@{modifier}")),
        Some(whole.clone()),
        modifier.map(|modifier| format!("{language}@{modifier}")),
        Some(language.to_owned()),
    ];
    let known = candidates.into_iter().flatten().find(|name| is_known(name));
    Some(known.unwrap_or(match modifier {
        Some(modifier) => format!("{whole}@{modifier}"),
        None => whole,
    }))
}

/// Those that the person uses, from the settings of the system.
pub fn of_system() -> Vec<String> {
    let set = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    let setting = set("FC_LANG")
        .or_else(|| set("LC_ALL"))
        .or_else(|| set("LC_CTYPE").filter(|value| !value.eq_ignore_ascii_case("utf-8")))
        .or_else(|| set("LANG"));
    let mut names: Vec<String> = Vec::new();
    for name in setting
        .iter()
        .flat_map(|setting| setting.split(':'))
        .filter_map(from_locale)
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        names.push("en".into());
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        use Likeness::*;
        for (first, second, likeness) in [
            ("en", "en", Same),
            ("EN", "en", Same),
            ("zh", "zh-cn", OtherCountry),
            ("zh-tw", "zh-cn", OtherCountry),
            ("pt-br", "pt", OtherCountry),
            ("pa", "pap", Different),
            ("en", "de", Different),
            ("und", "und", Different),
            ("und-zsye", "und-zsye", Same),
        ] {
            assert_eq!(compare(first, second), likeness, "{first} {second}");
        }
        assert_eq!(from_locale("de_AT.UTF-8").unwrap(), "de");
        assert_eq!(from_locale("zh_TW.UTF-8").unwrap(), "zh-tw");
        assert_eq!(from_locale("C.UTF-8").unwrap(), "en");
        assert_eq!(from_locale("nonsense"), None);
    }

    #[test]
    fn coverage() {
        assert_eq!(LANGUAGES.len(), 279);
        assert!(LANGUAGES.is_sorted_by(|a, b| a.name < b.name));
        let latin: Chars = (0x20..0x250).collect();
        let languages = Languages::of(&latin, 0);
        assert_eq!(languages.likeness("en"), Likeness::Same);
        assert_eq!(languages.likeness("de"), Likeness::Same);
        assert_eq!(languages.likeness("ja"), Likeness::Different);
        assert_eq!(languages.likeness("ru"), Likeness::Different);

        let all: Chars = (0x20..0x20000).collect();
        let japanese = Languages::of(&all, 1 << 17);
        assert_eq!(japanese.likeness("ja"), Likeness::Same);
        assert_eq!(japanese.likeness("ko"), Likeness::Different);
        assert_eq!(Languages::of(&all, 0).likeness("ko"), Likeness::Same);
        // Any Chinese will do, if the page does not say which.
        assert_eq!(
            Languages::of(&all, 0).likeness("zh"),
            Likeness::OtherCountry
        );
    }
}
