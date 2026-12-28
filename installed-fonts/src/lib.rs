//! Finds the fonts of a Linux system, and chooses among them as Fontconfig does: by the same
//! settings, the same rules and the same order of what matters. So pages get the fonts that all
//! other programs use, without the C library.
//!
//! Left out are fonts that nothing here could draw (Type 1 and bitmaps), and settings about how
//! fonts are drawn.

mod cache;
mod chars;
mod choose;
mod config;
mod languages;
mod pattern;
mod rules;
mod scan;
#[cfg(test)]
mod tests;

use std::sync::{Arc, LazyLock};

use chars::Chars;
use config::Config;
use pattern::{Binding, Name, Pattern, Value};

pub struct Installed {
    config: Config,
    fonts: Vec<Pattern>,
}

/// One font, or one of the styles that a variable font names.
#[derive(Clone, Copy, Debug)]
pub struct Font<'a>(&'a Pattern);

/// What a font should be like. The families are in the order of preference, and can be general
/// ones such as `sans-serif`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wish<'a> {
    pub families: &'a [&'a str],
    pub character: Option<char>,
    /// Such as `ja` or `pt-BR`.
    pub language: Option<&'a str>,
    /// For emoji.
    pub color: bool,
}

impl Installed {
    /// Looks for the fonts at the first call, and only reads files that are new since the last time
    /// a program did. Later calls answer at once, and don't notice new fonts.
    pub fn get() -> &'static Self {
        static INSTALLED: LazyLock<Installed> = LazyLock::new(|| Installed::read(Config::read()));
        &INSTALLED
    }

    fn read(config: Config) -> Self {
        let start = std::time::Instant::now();
        let cache = config::personal("XDG_CACHE_HOME", ".cache")
            .map(|folder| folder.join("sanderling/fonts"));
        let fonts = scan::all(&config, cache.as_deref());
        log::debug!("Found {} fonts in {:?}", fonts.len(), start.elapsed());
        Self { config, fonts }
    }

    /// Also has the variable ones, which have no fixed style.
    pub fn fonts(&self) -> impl Iterator<Item = Font<'_>> {
        self.fonts.iter().map(Font)
    }

    /// The fonts of one family. The name has to be that of a font, not a general one.
    pub fn family(&self, name: &str) -> impl Iterator<Item = Font<'_>> {
        let mut wanted = Pattern::default();
        wanted.add(Name::FAMILY, Value::text(name));
        self.fonts
            .iter()
            .filter(move |font| config::is_listed(&wanted, font))
            .map(Font)
    }

    /// An installed family that is meant to take the place of this one, such as Liberation Sans for
    /// Arial: both need the same room. None if there is only something like it.
    pub fn replacement(&self, family: &str) -> Option<&str> {
        let meant = |family| {
            let wanted = self.wanted(Wish {
                families: &[family],
                ..Wish::default()
            });
            let families = wanted.get(Name::FAMILY).iter();
            let meant = families.filter(|(_, binding)| *binding == Binding::Strong);
            meant.map(|(family, _)| family.clone()).collect::<Vec<_>>()
        };
        // Some systems put a font, often one for emoji, in front of every family.
        let always = meant("no such family");
        meant(family)
            .iter()
            .filter(|family| !always.contains(family))
            .find_map(|family| {
                let family = &family.as_text()?.squeezed;
                let mut names = self.fonts().flat_map(|font| font.0.get(Name::FAMILY));
                names.find_map(|(name, _)| {
                    name.as_text()
                        .filter(|name| name.squeezed == *family)
                        .map(|name| &*name.text)
                })
            })
    }

    /// The closest font. It may not have what was wished for.
    pub fn best(&self, wish: Wish) -> Option<Font<'_>> {
        choose::best(&self.wanted(wish), &self.fonts).map(Font)
    }

    /// The closest font and those that have characters that no closer one has.
    pub fn all(&self, wish: Wish) -> Vec<Font<'_>> {
        choose::sorted(&self.wanted(wish), &self.fonts)
            .into_iter()
            .map(Font)
            .collect()
    }

    fn wanted(&self, wish: Wish) -> Pattern {
        let mut wanted = Pattern::default();
        for family in wish.families {
            wanted.add(Name::FAMILY, Value::text(family));
        }
        if let Some(character) = wish.character {
            let chars: Chars = [character as u32].into_iter().collect();
            wanted.add(Name::CHARS, Value::Chars(Arc::new(chars)));
            wanted.add(Name::SCALABLE, Value::Bool(Some(true)));
        }
        if wish.color {
            wanted.add(Name::COLOR, Value::Bool(Some(true)));
        }
        if let Some(language) = wish.language {
            wanted.add(Name::LANGUAGES, Value::text(language));
        }
        choose::add_system(&mut wanted);
        rules::apply(&self.config.wanted, &mut wanted, self.config.names.count());
        choose::add_usual(&mut wanted);
        wanted
    }
}

impl<'a> Font<'a> {
    pub fn path(&self) -> &'a str {
        self.text(Name::FILE)
    }

    /// Which one it is in a file with several.
    pub fn face(&self) -> u16 {
        self.integer(Name::INDEX) as u16
    }

    /// Which of the styles of a variable font, from 1. 0 is how it is without any settings.
    pub fn named_instance(&self) -> u16 {
        (self.integer(Name::INDEX) >> 16) as u16
    }

    /// Whether this stands for all styles of a variable font. Each of them is there as well.
    pub fn is_variable(&self) -> bool {
        self.is(Name::VARIABLE)
    }

    pub fn has_colors(&self) -> bool {
        self.is(Name::COLOR)
    }

    pub fn has_character(&self, character: char) -> bool {
        matches!(self.0.first(Name::CHARS), Some(Value::Chars(chars)) if chars.contains(character as u32))
    }

    /// Its names in all languages, English first.
    pub fn families(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        self.0
            .get(Name::FAMILY)
            .iter()
            .filter_map(|(family, _)| Some(&*family.as_text()?.text))
    }

    /// On Fontconfig's scale: 80 is regular, 200 bold. None for a range.
    pub fn weight(&self) -> Option<i32> {
        self.0.first(Name::WEIGHT)?.as_integer()
    }

    /// In percent. None for a range.
    pub fn width(&self) -> Option<i32> {
        self.0.first(Name::WIDTH)?.as_integer()
    }

    /// 100 is italic, 110 oblique.
    pub fn slant(&self) -> i32 {
        self.integer(Name::SLANT)
    }

    fn text(&self, name: Name) -> &'a str {
        self.0
            .first(name)
            .and_then(Value::as_text)
            .map_or("", |text| &text.text)
    }

    fn integer(&self, name: Name) -> i32 {
        self.0
            .first(name)
            .and_then(Value::as_integer)
            .unwrap_or_default()
    }

    fn is(&self, name: Name) -> bool {
        self.0.first(name).and_then(Value::as_bool) == Some(true)
    }
}
