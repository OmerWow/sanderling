//! What is known of a font, or wanted from one: lists of values under names such as `family`.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::chars::Chars;
use crate::languages::Languages;

/// The name of a list. The first ones are always there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Name(pub u16);

macro_rules! names {
    ($($constant:ident $text:literal $kind:ident,)*) => {
        // Some are only here for their kind.
        #[allow(dead_code, non_camel_case_types, clippy::upper_case_acronyms)]
        enum Numbers { $($constant,)* }
        #[allow(dead_code)]
        impl Name { $(pub const $constant: Name = Name(Numbers::$constant as u16);)* }
        const KNOWN: &[(&str, Kind)] = &[$(($text, Kind::$kind),)*];
    };
}

/// Which values fit.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Number,
    Range,
    Bool,
    Chars,
    Languages,
    Any,
}

names! {
    FAMILY "family" Text,
    STYLE "style" Text,
    FULL_NAME "fullname" Text,
    FOUNDRY "foundry" Text,
    FILE "file" Text,
    INDEX "index" Number,
    FORMAT "fontformat" Text,
    SLANT "slant" Number,
    WEIGHT "weight" Range,
    WIDTH "width" Range,
    SIZE "size" Range,
    PIXEL_SIZE "pixelsize" Number,
    OUTLINE "outline" Bool,
    SCALABLE "scalable" Bool,
    COLOR "color" Bool,
    CHARS "charset" Chars,
    LANGUAGES "lang" Languages,
    VERSION "fontversion" Number,
    DECORATIVE "decorative" Bool,
    SYMBOL "symbol" Bool,
    VARIABLE "variable" Bool,
    NAMED_INSTANCE "namedinstance" Bool,
    HAS_HINTS "fonthashint" Bool,
    ORDER "order" Number,
    GENERIC "genericfamily" Number,
    PROGRAM "prgname" Text,
    ANTIALIAS "antialias" Bool,
    // Not looked at here, but their kinds matter where rules set them.
    SPACING "spacing" Number,
    HINT_STYLE "hintstyle" Number,
    RGBA "rgba" Number,
    LCD_FILTER "lcdfilter" Number,
    HINTING "hinting" Bool,
    AUTOHINT "autohint" Bool,
    EMBOLDEN "embolden" Bool,
    EMBEDDED_BITMAP "embeddedbitmap" Bool,
    MATRIX "matrix" Any,
}

/// Those that rules use besides the known ones.
#[derive(Debug, Default)]
pub struct Names(Vec<String>);

impl Names {
    pub fn get(&mut self, name: &str) -> Name {
        if let Some(index) = KNOWN.iter().position(|(known, _)| *known == name) {
            return Name(index as u16);
        }
        let index = self
            .0
            .iter()
            .position(|other| other == name)
            .unwrap_or_else(|| {
                self.0.push(name.to_owned());
                self.0.len() - 1
            });
        Name((KNOWN.len() + index) as u16)
    }

    pub fn count(&self) -> usize {
        KNOWN.len() + self.0.len()
    }
}

/// A text with what it is compared by.
#[derive(Debug, PartialEq)]
pub struct Text {
    pub text: String,
    /// In small letters.
    pub folded: String,
    /// Also without spaces.
    pub squeezed: String,
}

impl Serialize for Text {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.text.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Text::new(<&str>::deserialize(deserializer)?))
    }
}

impl Text {
    fn new(text: &str) -> Self {
        let folded = fold(text);
        let squeezed = folded.replace(' ', "");
        Self {
            text: text.to_owned(),
            folded,
            squeezed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Void,
    Integer(i32),
    Real(f64),
    Range(f64, f64),
    /// None if it does not matter.
    Bool(Option<bool>),
    Text(Arc<Text>),
    Chars(Arc<Chars>),
    Languages(Arc<Languages>),
}

impl Value {
    pub fn text(text: &str) -> Self {
        Value::Text(Arc::new(Text::new(text)))
    }

    pub fn as_text(&self) -> Option<&Text> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => *value,
            _ => None,
        }
    }

    /// Without what comes after the point. None for a range.
    pub fn as_integer(&self) -> Option<i32> {
        match self {
            Value::Integer(value) => Some(*value),
            Value::Real(value) => Some(*value as i32),
            _ => None,
        }
    }

    pub fn as_range(&self) -> Option<(f64, f64)> {
        match self {
            Value::Integer(value) => Some((f64::from(*value), f64::from(*value))),
            Value::Real(value) => Some((*value, *value)),
            Value::Range(first, last) => Some((*first, *last)),
            _ => None,
        }
    }

    pub fn fits(&self, name: Name) -> bool {
        let Some((_, kind)) = KNOWN.get(usize::from(name.0)) else {
            return true;
        };
        match kind {
            Kind::Text => matches!(self, Value::Text(_)),
            Kind::Number => matches!(self, Value::Integer(_) | Value::Real(_)),
            Kind::Range => matches!(self, Value::Integer(_) | Value::Real(_) | Value::Range(..)),
            Kind::Bool => matches!(self, Value::Bool(_)),
            Kind::Chars => matches!(self, Value::Chars(_)),
            Kind::Languages => matches!(self, Value::Languages(_) | Value::Text(_)),
            Kind::Any => true,
        }
    }

    /// Turns it into the kind of the other one, where that is possible.
    fn like(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Integer(_) | Value::Real(_), Value::Range(..)) => {
                let (first, last) = self.as_range().unwrap_or_default();
                Value::Range(first, last)
            }
            (Value::Integer(value), _) => Value::Real(f64::from(*value)),
            (Value::Void, Value::Languages(_)) => Value::Languages(Arc::default()),
            (Value::Void, Value::Chars(_)) => Value::Chars(Arc::default()),
            (Value::Text(text), Value::Languages(_)) => {
                let mut languages = Languages::default();
                languages.insert(&text.text);
                Value::Languages(Arc::new(languages))
            }
            _ => self.clone(),
        }
    }

    /// Both as the same kind, if they can be.
    pub fn alike(first: &Value, second: &Value) -> (Value, Value) {
        let first = first.like(second);
        let second = second.like(&first);
        (first, second)
    }
}

pub fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// How sure a family was asked for. Languages come between the two when a font is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Binding {
    Weak,
    Strong,
}

pub type Entry = (Value, Binding);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pattern {
    /// Sorted by name. No list is empty.
    lists: Vec<(Name, Vec<Entry>)>,
}

impl Pattern {
    pub fn get(&self, name: Name) -> &[Entry] {
        match self.lists.binary_search_by_key(&name, |(name, _)| *name) {
            Ok(index) => &self.lists[index].1,
            Err(_) => &[],
        }
    }

    pub fn first(&self, name: Name) -> Option<&Value> {
        self.get(name).first().map(|(value, _)| value)
    }

    pub fn has(&self, name: Name) -> bool {
        !self.get(name).is_empty()
    }

    pub fn edit(&mut self, name: Name, edit: impl FnOnce(&mut Vec<Entry>)) {
        let index = match self.lists.binary_search_by_key(&name, |(name, _)| *name) {
            Ok(index) => index,
            Err(index) => {
                self.lists.insert(index, (name, Vec::new()));
                index
            }
        };
        edit(&mut self.lists[index].1);
        if self.lists[index].1.is_empty() {
            self.lists.remove(index);
        }
    }

    pub fn add_bound(&mut self, name: Name, value: Value, binding: Binding) {
        self.edit(name, |list| list.push((value, binding)));
    }

    pub fn add(&mut self, name: Name, value: Value) {
        self.add_bound(name, value, Binding::Strong);
    }

    pub fn lists(&self) -> impl Iterator<Item = (Name, &[Entry])> {
        self.lists.iter().map(|(name, list)| (*name, &**list))
    }
}
