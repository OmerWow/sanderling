//! Chooses the pattern of a date or time for the fields a script asks for, as ICU's `DateTimePatternGenerator` and
//! `DateIntervalFormat` do: <https://unicode.org/reports/tr35/tr35-dates.html#Matching_Skeletons>.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::cldr::Cldr;

const ERA: usize = 0;
const YEAR: usize = 1;
const MONTH: usize = 3;
const WEEKDAY: usize = 6;
const DAY: usize = 9;
const DAY_PERIOD: usize = 10;
const HOUR: usize = 11;
const MINUTE: usize = 12;
const SECOND: usize = 13;
const FRACTION: usize = 14;
const ZONE: usize = 15;
const FIELDS: usize = 16;

const DATE_MASK: u32 = (1 << DAY_PERIOD) - 1;
const TIME_MASK: u32 = (1 << FIELDS) - 1 - DATE_MASK;
const SECONDS_MASK: u32 = 1 << SECOND | 1 << FRACTION;

/// The key of the pattern that adds a field, and of the field's name.
const APPEND: [(&str, &str); FIELDS] = [
    ("Era", "era"),
    ("Year", "year"),
    ("Quarter", "quarter"),
    ("Month", "month"),
    ("Week", "weekOfYear"),
    ("Week", "weekOfYear"),
    ("Day-Of-Week", "weekday"),
    ("Day", "day"),
    ("Day-Of-Week", "weekday"),
    ("Day", "day"),
    ("Hour", "dayPeriod"),
    ("Hour", "hour"),
    ("Minute", "minute"),
    ("Second", "second"),
    ("Second", "second"),
    ("Timezone", "timeZoneName"),
];

/// Which field a letter of a pattern shows, and how: names below 0, numbers above, so that names are nearer to names.
fn kind(letter: char, count: usize) -> Option<(usize, i32)> {
    const NARROW: i32 = -0x101;
    const SHORT: i32 = -0x103;
    const LONG: i32 = -0x104;
    const NUMERIC: i32 = 0x100;
    const DELTA: i32 = 0x10;
    let length = i32::try_from(count).unwrap_or(1);
    let name = |delta: i32| match count {
        0..=3 => SHORT - delta,
        4 => LONG - delta,
        _ => NARROW - delta,
    };
    let number = |delta: i32| NUMERIC + delta + length;
    let month = |delta: i32| if count < 3 { number(delta) } else { name(delta) };
    Some(match letter {
        'G' => (ERA, name(0)),
        'y' => (YEAR, number(0)),
        'M' => (MONTH, month(0)),
        'L' => (MONTH, month(DELTA)),
        'E' => (WEEKDAY, name(0)),
        'c' => (WEEKDAY, if count < 3 { number(2 * DELTA) } else { name(2 * DELTA) }),
        'e' => (WEEKDAY, if count < 3 { number(DELTA) } else { name(DELTA) }),
        'd' => (DAY, number(0)),
        'a' => (DAY_PERIOD, name(0)),
        'b' => (DAY_PERIOD, name(DELTA)),
        'B' => (DAY_PERIOD, name(3 * DELTA)),
        'H' => (HOUR, number(10 * DELTA)),
        'k' => (HOUR, number(11 * DELTA)),
        'h' => (HOUR, number(0)),
        'K' => (HOUR, number(DELTA)),
        'm' => (MINUTE, number(0)),
        's' => (SECOND, number(0)),
        'S' => (FRACTION, number(0)),
        'z' => (ZONE, name(0)),
        'O' => (ZONE, name(DELTA)),
        'v' => (ZONE, name(2 * DELTA)),
        _ => return None,
    })
}

/// A part of a pattern: a field, or text as it stands there, quotes included.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item<'p> {
    Field(char, usize),
    Text(&'p str),
}

pub(crate) fn items(pattern: &str) -> impl Iterator<Item = Item<'_>> {
    let mut rest = pattern;
    core::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let end = if first == '\'' {
            rest[1..].find('\'').map_or(rest.len(), |i| i + 2)
        } else if first.is_ascii_alphabetic() {
            rest.find(|c| c != first).unwrap_or(rest.len())
        } else {
            rest.find(|c: char| c == '\'' || c.is_ascii_alphabetic()).unwrap_or(rest.len())
        };
        let (item, after) = rest.split_at(end);
        rest = after;
        Some(if first.is_ascii_alphabetic() { Item::Field(first, end) } else { Item::Text(item) })
    })
}

fn rewrite(pattern: &str, mut field: impl FnMut(char, usize) -> (char, usize)) -> String {
    let mut out = String::with_capacity(pattern.len());
    for item in items(pattern) {
        match item {
            Item::Text(text) => out.push_str(text),
            Item::Field(letter, count) => {
                let (letter, count) = field(letter, count);
                out.extend(core::iter::repeat_n(letter, count));
            }
        }
    }
    out
}

/// Puts texts into the places `{0}`, `{1}` and `{2}` of a pattern.
fn fill(pattern: &str, values: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let place = rest[at + 1..].chars().next().and_then(|c| c.to_digit(10)).and_then(|i| values.get(i as usize));
        out.push_str(place.copied().unwrap_or_default());
        rest = rest.get(at + 3..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// The fields that a pattern shows or that a script asks for: letter and count for each kind of field.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Skeleton {
    fields: [Option<(char, usize)>; FIELDS],
}

impl Skeleton {
    /// The [`kind`] of each field, 0 for those it has not.
    fn kinds(&self) -> [i32; FIELDS] {
        self.fields.map(|f| f.and_then(|(letter, count)| kind(letter, count)).map_or(0, |(_, kind)| kind))
    }

    pub(crate) fn add(&mut self, letter: char, count: usize) {
        if let Some((field, _)) = kind(letter, count) {
            self.fields[field] = Some((letter, count));
        }
    }

    pub(crate) fn of(pattern: &str) -> Self {
        let mut s = Self::default();
        for item in items(pattern) {
            if let Item::Field(letter, count) = item {
                s.add(letter, count);
            }
        }
        s
    }

    /// A clock of twelve hours needs to say which half of the day it is, and the other one never does.
    fn with_day_period(mut self) -> Self {
        match self.fields[HOUR] {
            Some(('h' | 'K', _)) if self.fields[DAY_PERIOD].is_none() => self.fields[DAY_PERIOD] = Some(('a', 1)),
            Some(('H' | 'k', _)) => self.fields[DAY_PERIOD] = None,
            _ => {}
        }
        if self.fields[FRACTION].is_some() && self.fields[MINUTE].is_some() && self.fields[SECOND].is_none() {
            self.fields[SECOND] = Some(('s', 1));
        }
        self
    }

    fn mask(&self) -> u32 {
        (0..FIELDS).filter(|&i| self.fields[i].is_some()).fold(0, |mask, i| mask | 1 << i)
    }

    fn only(&self, mask: u32) -> Self {
        let mut s = *self;
        for (i, field) in s.fields.iter_mut().enumerate() {
            if mask & 1 << i == 0 {
                *field = None;
            }
        }
        s
    }

    pub(crate) fn date(&self) -> Self {
        self.only(DATE_MASK)
    }

    pub(crate) fn time(&self) -> Self {
        self.only(TIME_MASK)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.mask() == 0
    }

    /// Only those of its fields that one of `letters` stands for.
    pub(crate) fn keep(&self, letters: &str) -> Self {
        self.only(letters.chars().filter_map(|letter| kind(letter, 1)).fold(0, |mask, (field, _)| mask | 1 << field))
    }

    pub(crate) fn has(&self, letter: char) -> bool {
        kind(letter, 1).is_some_and(|(field, _)| self.fields[field].is_some())
    }

    /// How many digits of a fraction of the seconds it shows.
    pub(crate) fn fraction(&self) -> usize {
        self.fields[FRACTION].map_or(0, |(_, digits)| digits)
    }

    pub(crate) fn hour(&self) -> Option<char> {
        self.fields[HOUR].map(|(letter, _)| letter)
    }

    /// The same with another clock.
    pub(crate) fn with_clock(mut self, letter: char) -> Self {
        if let Some((hour, _)) = &mut self.fields[HOUR] {
            *hour = letter;
            if matches!(self.fields[DAY_PERIOD], Some(('a' | 'b', _))) {
                self.fields[DAY_PERIOD] = None;
            }
        }
        self
    }
}

struct Candidate {
    skeleton: Skeleton,
    kinds: [i32; FIELDS],
    pattern: &'static str,
    /// Whether the data names the skeleton, which may ask for less than the pattern shows.
    named: bool,
}

impl Candidate {
    fn new(skeleton: Skeleton, pattern: &'static str, named: bool) -> Self {
        Self { skeleton, kinds: skeleton.kinds(), pattern, named }
    }
}

#[derive(Clone, Copy)]
struct Match<'c> {
    candidate: &'c Candidate,
    missing: u32,
    extra: u32,
}

/// The patterns of one language.
pub(crate) struct Patterns {
    cldr: Cldr,
    candidates: Vec<Candidate>,
}

/// The parts of a day and the units above it that two times can differ in, the largest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Unit {
    Era,
    Year,
    Month,
    Day,
    Half,
    Hour,
    Minute,
    Second,
    Fraction,
}

/// How a range is shown.
pub(crate) enum Span {
    /// As one time.
    One(String),
    /// Both times in full, and what stands between, with `{0}` and `{1}` for them.
    Both(String, &'static str),
    /// A pattern in two halves, the first for the start and the second for the end.
    Halves(String, String),
    /// As the same date for both, with their times in full: the pattern of the date, of the time, how date and time go together, and what stands between the times.
    Times(String, String, &'static str, &'static str),
}

impl Patterns {
    /// Those of `cldr`. Reading them takes several times longer than all else a formatter needs, so the last languages' stay.
    pub(crate) fn of(cldr: Cldr) -> Rc<Self> {
        const KEPT: usize = 2;
        thread_local!(static RECENT: RefCell<Vec<Rc<Patterns>>> = const { RefCell::new(Vec::new()) });
        RECENT.with_borrow_mut(|recent| {
            let found = recent.iter().position(|p| p.cldr == cldr);
            let patterns = found.map_or_else(|| Rc::new(Self::new(cldr)), |i| recent.remove(i));
            recent.truncate(KEPT - 1);
            recent.insert(0, Rc::clone(&patterns));
            patterns
        })
    }

    fn new(cldr: Cldr) -> Self {
        let named = cldr.all("a/").map(|(key, pattern)| Candidate::new(Skeleton::of(key).with_day_period(), pattern, true));
        let mut candidates: Vec<Candidate> = named.collect();
        for prefix in ["d/", "t/"] {
            for (_, pattern) in cldr.all(prefix) {
                let skeleton = Skeleton::of(pattern).with_day_period();
                if !candidates.iter().any(|c| c.skeleton == skeleton) {
                    candidates.push(Candidate::new(skeleton, pattern, false));
                }
            }
        }
        for pattern in ["G", "y", "M", "E", "d", "H", "m", "s", "v", "B"] {
            candidates.push(Candidate::new(Skeleton::of(pattern), pattern, false));
        }
        Self { cldr, candidates }
    }

    /// The pattern for a date or time in one of the usual lengths, a script's `dateStyle` and `timeStyle`.
    pub(crate) fn styled(&self, date: Option<&str>, time: Option<&str>, clock: Option<char>) -> String {
        let get = |kind: &str, style: &str| self.cldr.get(&alloc::format!("{kind}/{style}")).unwrap_or_default();
        let time_pattern = time.map(|style| {
            let pattern = get("t", style);
            let skeleton = Skeleton::of(pattern);
            let twelve = |c: Option<char>| matches!(c, Some('h' | 'K'));
            match clock {
                Some(clock) if twelve(skeleton.hour()) != twelve(Some(clock)) => self.best(skeleton.with_clock(clock)),
                _ => String::from(pattern),
            }
        });
        match (date, time_pattern) {
            (Some(date), Some(time)) => fill(get("G", date), &[&time, get("d", date)]),
            (Some(date), None) => String::from(get("d", date)),
            (None, time) => time.unwrap_or_default(),
        }
    }

    fn nearest(&self, asked: &Skeleton, mask: u32) -> Option<Match<'_>> {
        let mut best: Option<(i32, Match<'_>)> = None;
        let kinds = asked.kinds();
        for candidate in &self.candidates {
            let (mut distance, mut missing, mut extra) = (0, 0, 0);
            for i in 0..FIELDS {
                match (if mask & 1 << i == 0 { 0 } else { kinds[i] }, candidate.kinds[i]) {
                    (0, 0) => {}
                    (0, _) => {
                        distance += 0x10000;
                        extra |= 1 << i;
                    }
                    (_, 0) => {
                        distance += 0x1000;
                        missing |= 1 << i;
                    }
                    (x, y) => distance += (x - y).abs(),
                }
            }
            if best.as_ref().is_none_or(|(least, _)| distance < *least) {
                best = Some((distance, Match { candidate, missing, extra }));
            }
        }
        best.map(|(_, found)| found)
    }

    /// The pattern of `found` with fields as wide as asked for.
    fn adjusted(asked: &Skeleton, found: &Candidate) -> String {
        rewrite(found.pattern, |letter, count| {
            let Some((field, shown)) = kind(letter, count) else { return (letter, count) };
            let Some((wanted, mut length)) = asked.fields[field] else { return (letter, count) };
            if wanted == 'E' {
                length = length.max(3);
            }
            let mut width = length;
            if matches!(field, MINUTE | SECOND) {
                width = count;
            } else if found.named && !matches!(wanted, 'c' | 'e') {
                let in_skeleton = found.skeleton.fields[field];
                let is_number = |f: Option<(char, usize)>| f.and_then(|(letter, count)| kind(letter, count)).is_some_and(|(_, kind)| kind > 0);
                if in_skeleton.map_or(0, |(_, count)| count) == length || (shown > 0) != is_number(in_skeleton) {
                    width = count;
                }
            }
            let letter = if matches!(field, HOUR | MONTH | WEEKDAY | YEAR) { letter } else { wanted };
            (letter, width)
        })
    }

    /// The best pattern for the fields of `mask`: the nearest one there is, and what it lacks added to it.
    fn appended(&self, asked: &Skeleton, mask: u32) -> Option<String> {
        if mask == 0 {
            return None;
        }
        let first = self.nearest(asked, mask)?;
        let mut missing = first.missing;
        let mut pattern = Self::adjusted(asked, first.candidate);
        while missing != 0 {
            if missing & SECONDS_MASK == 1 << FRACTION && mask & SECONDS_MASK == SECONDS_MASK {
                let digits = asked.fields[FRACTION].map(|(_, digits)| digits);
                pattern = Self::with_fraction(&pattern, digits.unwrap_or(1));
                missing &= !(1 << FRACTION);
                continue;
            }
            let next = self.nearest(asked, missing)?;
            let found = missing & !next.missing;
            if found == 0 {
                break;
            }
            let more = Self::adjusted(asked, next.candidate);
            let (append, name) = APPEND[(FIELDS - 1).min((u32::BITS - 1 - found.leading_zeros()) as usize)];
            let name = alloc::format!("'{}'", self.cldr.get(&alloc::format!("f/long/{name}")).unwrap_or_default().replace('\'', "''"));
            let append = self.cldr.get(&alloc::format!("+/{append}")).unwrap_or("{0} {1}");
            pattern = fill(append, &[&pattern, &more, &name]);
            missing = next.missing;
        }
        Some(pattern)
    }

    fn with_fraction(pattern: &str, digits: usize) -> String {
        let mut out = String::new();
        for item in items(pattern) {
            match item {
                Item::Text(text) => out.push_str(text),
                Item::Field(letter, count) => {
                    out.extend(core::iter::repeat_n(letter, count));
                    if letter == 's' {
                        out.push('.');
                        out.extend(core::iter::repeat_n('S', digits));
                    }
                }
            }
        }
        out
    }

    /// The pattern that shows what `asked` names.
    pub(crate) fn best(&self, asked: Skeleton) -> String {
        let asked = asked.with_day_period();
        let mask = asked.mask();
        if mask == 1 << FRACTION {
            return core::iter::repeat_n('S', asked.fields[FRACTION].map_or(1, |(_, digits)| digits)).collect();
        }
        if let Some(found) = self.nearest(&asked, mask).filter(|found| found.missing == 0 && found.extra == 0) {
            return Self::adjusted(&asked, found.candidate);
        }
        match (self.appended(&asked, mask & DATE_MASK), self.appended(&asked, mask & TIME_MASK)) {
            (Some(date), Some(time)) => fill(self.glue(&asked), &[&time, &date]),
            (date, time) => date.or(time).unwrap_or_default(),
        }
    }

    /// How a date like `asked` and a time go together.
    fn glue(&self, asked: &Skeleton) -> &'static str {
        let style = match asked.fields[MONTH] {
            Some((_, 4)) if asked.fields[WEEKDAY].is_some() => "full",
            Some((_, 4)) => "long",
            Some((_, 3)) => "medium",
            _ => "short",
        };
        self.cldr.get(&alloc::format!("G/{style}")).unwrap_or("{1} {0}")
    }

    /// The pattern for a range whose ends differ in `letter`, if the data has one for these fields.
    fn interval(&self, asked: &Skeleton, letter: char) -> Option<(String, String)> {
        let named = |s: &Skeleton| {
            let mut fields = s.fields;
            for (letter, count) in fields.iter_mut().flatten() {
                match letter {
                    'E' | 'G' | 'B' | 'z' | 'v' if *count <= 3 => *count = 1,
                    _ => {}
                }
                match letter {
                    'z' => *letter = 'v',
                    'K' => *letter = 'h',
                    'k' => *letter = 'H',
                    _ => {}
                }
            }
            if matches!(fields[DAY_PERIOD], Some(('a', _))) {
                fields[DAY_PERIOD] = None;
            }
            fields
        };
        let mine = named(asked);
        let mut best: Option<(usize, &'static str, Skeleton)> = None;
        for (key, _) in self.cldr.all("i/") {
            let Some((skeleton, _)) = key.split_once('/') else { continue };
            if best.is_some_and(|(_, found, _)| found == skeleton) {
                continue;
            }
            let theirs = Skeleton::of(skeleton);
            let distance = mine.iter().zip(theirs.fields).try_fold(0, |sum, (x, y)| match (x, y) {
                (None, None) => Some(sum),
                (Some((x, m)), Some((y, n))) if *x == y => Some(sum + m.abs_diff(n) + if y == 'M' && (*m < 3) != (n < 3) { 0x100 } else { 0 }),
                _ => None,
            });
            if let Some(distance) = distance
                && best.is_none_or(|(least, ..)| distance < least)
            {
                best = Some((distance, skeleton, theirs));
            }
        }
        let (_, skeleton, theirs) = best?;
        let pattern = self.cldr.get(&alloc::format!("i/{skeleton}/{letter}"))?;
        let wide = rewrite(pattern, |letter, count| {
            let Some((field, _)) = kind(letter, count) else { return (letter, count) };
            match (mine[field], theirs.fields[field]) {
                (Some((_, wanted)), Some((_, named))) if named == count && wanted > named => (letter, wanted),
                _ => (letter, count),
            }
        });
        // The second half starts where a field comes again.
        let mut seen = Vec::new();
        let mut at = 0;
        for item in items(&wide) {
            at += match item {
                Item::Text(text) => text.len(),
                Item::Field(letter, count) => {
                    let field = if letter == 'L' { 'M' } else { letter };
                    if seen.contains(&field) {
                        return Some((String::from(&wide[..at]), String::from(&wide[at..])));
                    }
                    seen.push(field);
                    count
                }
            };
        }
        None
    }

    /// How to show a range of what `pattern`, made for `asked`, shows, if its ends differ first in `unit`.
    pub(crate) fn span(&self, pattern: &str, asked: Skeleton, unit: Unit) -> Span {
        let asked = asked.with_day_period();
        let between = self.cldr.get("if").unwrap_or("{0} - {1}");
        let units = [
            (Unit::Era, "G"),
            (Unit::Year, "y"),
            (Unit::Month, "M"),
            (Unit::Day, "dE"),
            (Unit::Hour, "HB"),
            (Unit::Minute, "m"),
            (Unit::Second, "s"),
            (Unit::Fraction, "S"),
        ];
        let shows = |letters: &str| letters.chars().any(|letter| asked.has(letter));
        let finest = units.iter().rev().find(|(_, letters)| shows(letters)).map(|(unit, _)| *unit);
        if finest.is_none_or(|finest| unit > finest) {
            return Span::One(String::from(pattern));
        }
        let (date, time) = (asked.date(), asked.time());
        if unit <= Unit::Day {
            let mut full = asked;
            if date.is_empty() {
                for letter in ['y', 'M', 'd'] {
                    full.add(letter, 1);
                }
                return Span::Both(self.best(full), between);
            }
            for (missing, letter) in [(Unit::Year, 'y'), (Unit::Month, 'M'), (Unit::Day, 'd')] {
                let is_needed = missing >= unit && (missing <= finest.unwrap_or(missing) || !time.is_empty());
                if is_needed && !full.has(letter) && !(letter == 'd' && full.has('E')) {
                    full.add(letter, if letter == 'M' && full.fields[WEEKDAY].is_some() { 3 } else { 1 });
                }
            }
            if time.is_empty() {
                let letter = match unit {
                    Unit::Era => 'G',
                    Unit::Year => 'y',
                    Unit::Month => 'M',
                    _ => 'd',
                };
                if let Some((start, end)) = self.interval(&full, letter) {
                    return Span::Halves(start, end);
                }
            }
            return Span::Both(if full == asked { String::from(pattern) } else { self.best(full) }, between);
        }
        let hour = match time.hour() {
            Some('H' | 'k') => 'H',
            _ => 'h',
        };
        let letter = match unit {
            Unit::Half if hour == 'H' => 'H',
            Unit::Half if matches!(time.fields[DAY_PERIOD], Some(('B', _))) => 'B',
            Unit::Half => 'a',
            Unit::Hour => hour,
            Unit::Minute => 'm',
            _ => 's',
        };
        let halves = self.interval(&time, letter);
        if date.is_empty() {
            return halves.map_or_else(|| Span::Both(String::from(pattern), between), |(start, end)| Span::Halves(start, end));
        }
        let (glue, date) = (self.glue(&asked), self.best(date));
        match halves {
            Some((start, end)) => {
                let whole = fill(glue, &["\u{1}", &date]);
                let (before, after) = whole.split_once('\u{1}').unwrap_or((&whole, ""));
                Span::Halves(alloc::format!("{before}{start}"), alloc::format!("{end}{after}"))
            }
            None => Span::Times(date, self.best(time), glue, between),
        }
    }

    /// `text`, a pattern, with the letter of another clock for its hours.
    pub(crate) fn clocked(pattern: &str, clock: char) -> String {
        rewrite(pattern, |letter, count| (if matches!(letter, 'h' | 'H' | 'K' | 'k') { clock } else { letter }, count))
    }

    /// The same if the clock is `old`.
    pub(crate) fn clocked_if(pattern: &str, old: char, clock: char) -> String {
        rewrite(pattern, |letter, count| (if letter == old { clock } else { letter }, count))
    }

    /// The patterns of a date and of a time together, for a date in one of the usual lengths.
    pub(crate) fn joined(&self, date: &str, time: &str, style: &str) -> String {
        fill(self.cldr.get(&alloc::format!("G/{style}")).unwrap_or("{1} {0}"), &[time, date])
    }
}
