//! Finds the fonts that come closest to what is wanted, in the order that Fontconfig has for what
//! matters more.

use std::cmp::Ordering;

use crate::chars::Chars;
use crate::languages::{self, Languages, Likeness};
use crate::pattern::{Binding, Entry, Name, Pattern, Value};

/// How far a value of a font is from the one that is wanted.
type Distance = fn(&Value, &Value) -> f64;

#[derive(Clone, Copy)]
enum Matter {
    By(Name, Distance),
    /// Of families that were asked for by the page, or only by a rule.
    Family(Binding),
}

/// What matters more comes first.
const MATTERS: [Matter; 25] = [
    Matter::By(Name::FILE, text),
    Matter::By(Name::FORMAT, text),
    Matter::By(Name::VARIABLE, truth),
    Matter::By(Name::NAMED_INSTANCE, truth),
    Matter::By(Name::SCALABLE, truth),
    Matter::By(Name::COLOR, truth),
    Matter::By(Name::FOUNDRY, text),
    Matter::By(Name::CHARS, chars),
    Matter::Family(Binding::Strong),
    // Only asked for by the rules of Fontconfig 2.18 and later.
    Matter::By(Name::GENERIC, same),
    LANGUAGE,
    Matter::Family(Binding::Weak),
    Matter::By(Name::SYMBOL, truth),
    Matter::By(Name::SIZE, size),
    Matter::By(Name::PIXEL_SIZE, number),
    Matter::By(Name::STYLE, text),
    Matter::By(Name::SLANT, number),
    Matter::By(Name::WEIGHT, range),
    Matter::By(Name::WIDTH, range),
    Matter::By(Name::HAS_HINTS, truth),
    Matter::By(Name::DECORATIVE, truth),
    Matter::By(Name::ANTIALIAS, truth),
    Matter::By(Name::OUTLINE, truth),
    Matter::By(Name::ORDER, number),
    Matter::By(Name::VERSION, number),
];

const LANGUAGE: Matter = Matter::By(Name::LANGUAGES, language);

fn far(is_far: bool) -> f64 {
    f64::from(u8::from(is_far))
}

fn text(wanted: &Value, has: &Value) -> f64 {
    let folded = |value: &'_ Value| value.as_text().map(|text| text.folded.clone());
    far(folded(wanted) != folded(has))
}

fn truth(wanted: &Value, has: &Value) -> f64 {
    far(wanted
        .as_bool()
        .zip(has.as_bool())
        .is_some_and(|(wanted, has)| wanted != has))
}

fn same(wanted: &Value, has: &Value) -> f64 {
    far(wanted != has)
}

fn chars(wanted: &Value, has: &Value) -> f64 {
    match (wanted, has) {
        (Value::Chars(wanted), Value::Chars(has)) => wanted.missing_in(has) as f64,
        _ => 0.0,
    }
}

fn language(wanted: &Value, has: &Value) -> f64 {
    let Value::Languages(has) = has else {
        return 2.0;
    };
    let likeness = match wanted {
        Value::Text(wanted) => has.likeness(&wanted.text),
        Value::Languages(wanted) => has.likeness_of_any(wanted),
        _ => Likeness::Different,
    };
    match likeness {
        Likeness::Same => 0.0,
        Likeness::OtherCountry => 1.0,
        Likeness::Different => 2.0,
    }
}

fn range(wanted: &Value, has: &Value) -> f64 {
    let Some(((from, to), (first, last))) = wanted.as_range().zip(has.as_range()) else {
        return 0.0;
    };
    if to < first || last < from {
        (first - to).abs().min((from - last).abs())
    } else {
        0.0
    }
}

fn number(wanted: &Value, has: &Value) -> f64 {
    range(wanted, has)
}

fn size(wanted: &Value, has: &Value) -> f64 {
    let distance = range(wanted, has);
    match wanted.as_range().zip(has.as_range()) {
        // A range ends before its last size.
        Some(((from, _), (first, last))) if distance == 0.0 && first != last && from == last => {
            1e-15
        }
        _ => distance,
    }
}

/// Earlier wishes count more, and the first names of fonts, but both less than the distance.
fn score(matter: Matter, wanted: &Pattern, font: &Pattern) -> f64 {
    match matter {
        Matter::By(name, distance) => {
            let (wanted, has) = (wanted.get(name), font.get(name));
            if wanted.is_empty() || has.is_empty() {
                return 0.0;
            }
            let mut best = f64::MAX;
            for (place, (wanted, _)) in wanted.iter().enumerate() {
                for (nth, (value, _)) in has.iter().enumerate() {
                    let nth = if value.as_text().is_some() { nth } else { 0 };
                    let score = distance(wanted, value) * 1000.0 + (place * 100 + nth) as f64;
                    best = best.min(score);
                    if best < 1000.0 {
                        return best;
                    }
                }
            }
            best
        }
        Matter::Family(binding) => {
            let has = font.get(Name::FAMILY);
            let is_there = |wanted: &Value| {
                let Some(wanted) = wanted.as_text() else {
                    return false;
                };
                has.iter().any(|(value, _)| {
                    value
                        .as_text()
                        .is_some_and(|value| value.squeezed == wanted.squeezed)
                })
            };
            let place = wanted
                .get(Name::FAMILY)
                .iter()
                .position(|(wanted, own)| *own == binding && is_there(wanted));
            place.map_or(f64::MAX, |place| place as f64)
        }
    }
}

/// The closest font, and the first of those that are equally close.
pub fn best<'a>(wanted: &Pattern, fonts: &'a [Pattern]) -> Option<&'a Pattern> {
    let mut left: Vec<&Pattern> = fonts.iter().collect();
    for matter in MATTERS {
        if left.len() < 2 {
            break;
        }
        let scores: Vec<f64> = left
            .iter()
            .map(|font| score(matter, wanted, font))
            .collect();
        let least = scores.iter().copied().fold(f64::MAX, f64::min);
        let mut scores = scores.into_iter();
        left.retain(|_| scores.next() == Some(least));
    }
    left.first().copied()
}

/// All fonts that have characters that no closer one has.
pub fn sorted<'a>(wanted: &Pattern, fonts: &'a [Pattern]) -> Vec<&'a Pattern> {
    type Scores = [f64; MATTERS.len()];
    let order = |first: &(Scores, &Pattern), second: &(Scores, &Pattern)| {
        first.0.partial_cmp(&second.0).unwrap_or(Ordering::Equal)
    };
    let of_language = MATTERS
        .iter()
        .position(|matter| matches!(matter, Matter::By(Name::LANGUAGES, _)))
        .unwrap_or_default();
    let mut scored: Vec<(Scores, &Pattern)> = fonts
        .iter()
        .map(|font| (MATTERS.map(|matter| score(matter, wanted, font)), font))
        .collect();
    scored.sort_by(order);

    // A language only helps the closest font that has it.
    let mut wishes: Vec<&Entry> = wanted.get(Name::LANGUAGES).iter().collect();
    for (scores, font) in &mut scored {
        let has = font.first(Name::LANGUAGES);
        let helps = scores[of_language] < 2000.0
            && has.is_some_and(|has| {
                let found = wishes
                    .iter()
                    .position(|(wanted, _)| language(wanted, has) < 2.0);
                found.map(|index| wishes.remove(index)).is_some()
            });
        if !helps {
            scores[of_language] = 10_000.0;
        }
    }
    scored.sort_by(order);

    let mut covered = Chars::default();
    let mut fonts = Vec::new();
    for (index, (_, font)) in scored.into_iter().enumerate() {
        if let Some(Value::Chars(chars)) = font.first(Name::CHARS)
            && (covered.add(chars) || index == 0)
        {
            fonts.push(font);
        }
    }
    fonts
}

/// Adds what Fontconfig always wants, before the rules see it.
pub fn add_system(wanted: &mut Pattern) {
    let languages = languages::of_system();
    wanted.edit(Name::LANGUAGES, |list| {
        for language in languages {
            let is_there = list.iter().any(|(value, _)| match value {
                Value::Text(text) => text.folded == language.to_lowercase() || text.folded == "und",
                Value::Languages(own) => is_same(own, &language),
                _ => false,
            });
            if is_there {
                break;
            }
            list.push((Value::text(&language), Binding::Weak));
        }
    });
    if !wanted.has(Name::PROGRAM)
        && let Ok(program) = std::env::current_exe()
        && let Some(name) = program.file_name()
    {
        wanted.add(Name::PROGRAM, Value::text(&name.to_string_lossy()));
    }
}

fn is_same(languages: &Languages, language: &str) -> bool {
    languages.likeness(language) == Likeness::Same
}

/// Adds what is still open after the rules.
pub fn add_usual(wanted: &mut Pattern) {
    let usual = [
        (Name::WEIGHT, Value::Integer(80)),
        (Name::SLANT, Value::Integer(0)),
        (Name::WIDTH, Value::Integer(100)),
        (Name::DECORATIVE, Value::Bool(Some(false))),
        (Name::SYMBOL, Value::Bool(Some(false))),
        (Name::VARIABLE, Value::Bool(Some(false))),
        (Name::SIZE, Value::Real(12.0)),
        (Name::VERSION, Value::Integer(i32::MAX)),
        (Name::ORDER, Value::Integer(0)),
    ];
    for (name, value) in usual {
        if !wanted.has(name) {
            wanted.add(name, value);
        }
    }
    // For a screen with 75 points per inch.
    if !wanted.has(Name::PIXEL_SIZE)
        && let Some((size, _)) = wanted.first(Name::SIZE).and_then(Value::as_range)
    {
        wanted.add(Name::PIXEL_SIZE, Value::Real(size * 75.0 / 72.0));
    }
}
