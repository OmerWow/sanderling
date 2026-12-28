//! Reads Fontconfig's settings: where fonts are, which are left out, and the rules.
//! <https://www.freedesktop.org/software/fontconfig/fontconfig-user.html>

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use roxmltree::{Document, Node, ParsingOptions};

use crate::chars::Chars;
use crate::languages::Languages;
use crate::pattern::{Binding, Name, Names, Pattern, Value};
use crate::rules::{
    Change, Comparison, Edit, Expression, Mode, Operator, Rule, Step, Test, Which, compare,
};

/// Files can include each other. Fontconfig reads each once, but links could hide that.
const DEEPEST: usize = 16;

#[derive(Debug)]
pub enum Choice {
    /// By the path, in which `*` and `?` stand for others.
    Path(String),
    Pattern(Pattern),
}

impl Choice {
    fn fits(&self, path: &str, font: Option<&Pattern>) -> bool {
        match (self, font) {
            (Choice::Path(glob), None) => fits_glob(glob.as_bytes(), path.as_bytes()),
            (Choice::Pattern(pattern), Some(font)) => is_listed(pattern, font),
            _ => false,
        }
    }
}

/// Whether the font has all values of the pattern.
pub fn is_listed(pattern: &Pattern, font: &Pattern) -> bool {
    pattern.lists().all(|(name, wanted)| {
        let has = font.get(name);
        wanted.iter().all(|(wanted, _)| {
            has.iter()
                .any(|(value, _)| compare(value, Comparison::Listing, true, wanted))
        })
    })
}

fn fits_glob(glob: &[u8], text: &[u8]) -> bool {
    // Where to go on when the last star has to stand for more.
    let mut star: Option<(usize, usize)> = None;
    let (mut at, mut place) = (0, 0);
    while place < text.len() {
        match glob.get(at) {
            Some(b'*') => {
                star = Some((at + 1, place));
                at += 1;
            }
            Some(byte) if *byte == b'?' || *byte == text[place] => {
                at += 1;
                place += 1;
            }
            _ => match &mut star {
                Some((after, from)) => {
                    *from += 1;
                    (at, place) = (*after, *from);
                }
                None => return false,
            },
        }
    }
    glob[at..].iter().all(|byte| *byte == b'*')
}

#[derive(Debug, Default)]
pub struct Config {
    pub folders: Vec<PathBuf>,
    accepted: Vec<Choice>,
    rejected: Vec<Choice>,
    /// For what is wanted.
    pub wanted: Vec<Rule>,
    /// For what a font is said to be.
    pub scanned: Vec<Rule>,
    /// Which general families the rules put a family in. By its name without spaces.
    generics: HashMap<String, Vec<i32>>,
    pub names: Names,
    files: HashSet<PathBuf>,
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn home() -> Option<PathBuf> {
    variable("HOME").map(PathBuf::from)
}

/// From one of the variables for a person's folders, or below their home.
pub fn personal(name: &str, usual: &str) -> Option<PathBuf> {
    variable(name)
        .map(PathBuf::from)
        .or_else(|| Some(home()?.join(usual)))
}

fn with_home(path: &str) -> Option<PathBuf> {
    match path.strip_prefix('~') {
        Some(rest) => Some(home()?.join(rest.trim_start_matches('/'))),
        None => Some(path.into()),
    }
}

fn find(path: &str) -> Option<PathBuf> {
    let path = with_home(path)?;
    if path.is_absolute() {
        return Some(path);
    }
    let folders = variable("FONTCONFIG_PATH").unwrap_or_default();
    let folders = folders
        .split(':')
        .filter(|folder| !folder.is_empty())
        .chain(["/etc/fonts"]);
    folders
        .map(|folder| Path::new(folder).join(&path))
        .find(|path| path.exists())
}

impl Config {
    /// The settings of this system.
    pub fn read() -> Self {
        let mut config = Self::default();
        let file = variable("FONTCONFIG_FILE").unwrap_or("fonts.conf".into());
        match find(&file) {
            Some(file) => config.read_path(&file, 0),
            None => log::warn!("There is no {file}"),
        }
        if config.folders.is_empty() {
            config.add_folder("/usr/share/fonts".into());
            config.add_folder("/usr/local/share/fonts".into());
            config.add_personal_folders("fonts");
        }
        config
    }

    pub fn accepts_path(&self, path: &str) -> bool {
        self.accepts(path, None)
    }

    pub fn accepts_font(&self, font: &Pattern) -> bool {
        self.accepts("", Some(font))
    }

    fn accepts(&self, path: &str, font: Option<&Pattern>) -> bool {
        self.accepted.iter().any(|choice| choice.fits(path, font))
            || !self.rejected.iter().any(|choice| choice.fits(path, font))
    }

    fn add_folder(&mut self, folder: PathBuf) {
        if !self.folders.contains(&folder) {
            self.folders.push(folder);
        }
    }

    fn add_personal_folders(&mut self, path: &str) {
        let Some(own) = personal("XDG_DATA_HOME", ".local/share") else {
            return;
        };
        self.add_folder(own.join(path));
        let shared = variable("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into());
        for folder in shared.split(':').filter(|folder| !folder.is_empty()) {
            self.add_folder(Path::new(folder).join(path));
        }
    }

    fn read_path(&mut self, path: &Path, depth: usize) {
        let Ok(real) = path.canonicalize() else {
            return;
        };
        if depth > DEEPEST || !self.files.insert(real) {
            return;
        }
        if path.is_dir() {
            let Ok(entries) = std::fs::read_dir(path) else {
                return;
            };
            let names = entries
                .flatten()
                .filter_map(|entry| entry.file_name().into_string().ok());
            let mut names: Vec<_> = names
                .filter(|name| {
                    name.starts_with(|first: char| first.is_ascii_digit())
                        && name.ends_with(".conf")
                })
                .collect();
            names.sort_unstable();
            for name in names {
                self.read_path(&path.join(name), depth + 1);
            }
            return;
        }
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if let Err(error) = self.read_text(&text, path, depth) {
                    log::warn!("{} is left out: {error}", path.display());
                }
            }
            Err(error) => log::warn!("{} cannot be read: {error}", path.display()),
        }
    }

    pub fn read_text(
        &mut self,
        text: &str,
        path: &Path,
        depth: usize,
    ) -> Result<(), roxmltree::Error> {
        let options = ParsingOptions {
            allow_dtd: true,
            ..ParsingOptions::default()
        };
        // Fontconfig's own files use this prefix without saying what it stands for.
        let text = match text.contains("xmlns:xsi") {
            true => text.into(),
            false => text.replace("xsi:nil=", "nil="),
        };
        let document = Document::parse_with_options(&text, options)?;
        for node in document.root_element().children().filter(Node::is_element) {
            let content = text_of(node);
            let prefix = node.attribute("prefix");
            match node.tag_name().name() {
                // The attribute of the second is only for caches.
                "dir" | "remap-dir" if !content.is_empty() => match prefix {
                    Some("xdg") => self.add_personal_folders(&content),
                    Some("relative") => {
                        if let Some(folder) =
                            path.canonicalize().ok().as_deref().and_then(Path::parent)
                        {
                            self.add_folder(folder.join(&content));
                        }
                    }
                    _ => {
                        if let Some(folder) = with_home(&content) {
                            self.add_folder(folder);
                        }
                    }
                },
                "reset-dirs" => self.folders.clear(),
                "include" => {
                    let file = match prefix {
                        Some("xdg") => {
                            personal("XDG_CONFIG_HOME", ".config").map(|own| own.join(&content))
                        }
                        _ => find(&content),
                    };
                    if let Some(file) = file {
                        self.read_path(&file, depth + 1);
                    }
                }
                "selectfont" => self.read_choices(node),
                "match" => self.read_match(node),
                "alias" => self.read_alias(node),
                _ => {}
            }
        }
        Ok(())
    }

    fn read_choices(&mut self, node: Node) {
        for list in node.children().filter(Node::is_element) {
            let accepted = match list.tag_name().name() {
                "acceptfont" => true,
                "rejectfont" => false,
                _ => continue,
            };
            for node in list.children().filter(Node::is_element) {
                let choice = match node.tag_name().name() {
                    "glob" => match with_home(&text_of(node)) {
                        Some(glob) => Choice::Path(glob.to_string_lossy().into_owned()),
                        None => continue,
                    },
                    "pattern" => Choice::Pattern(self.read_pattern(node)),
                    _ => continue,
                };
                if accepted {
                    &mut self.accepted
                } else {
                    &mut self.rejected
                }
                .push(choice);
            }
        }
    }

    fn read_pattern(&mut self, node: Node) -> Pattern {
        let mut pattern = Pattern::default();
        for part in node.children().filter(|node| node.has_tag_name("patelt")) {
            let Some(name) = part.attribute("name").map(|name| self.names.get(name)) else {
                continue;
            };
            for value in self.expressions(part) {
                if let Expression::Value(value) = value {
                    pattern.add(name, value);
                }
            }
        }
        pattern
    }

    fn read_match(&mut self, node: Node) {
        let target = node.attribute("target").unwrap_or("pattern");
        let steps = node.children().filter(Node::is_element);
        let rule: Option<Rule> = steps
            .map(|node| match node.tag_name().name() {
                "test" => self.test(node, target).map(Step::Test),
                "edit" => self.edit(node).map(Step::Edit),
                _ => None,
            })
            .collect();
        match (rule, target) {
            (Some(rule), "pattern") => self.wanted.push(rule),
            (Some(rule), "scan") => self.scanned.push(rule),
            // The rest is about how fonts are drawn.
            _ => {}
        }
    }

    fn test(&mut self, node: Node, target: &str) -> Option<Test> {
        let name = self.names.get(node.attribute("name")?);
        let which = match node.attribute("qual").unwrap_or("any") {
            "any" => Which::Any,
            "all" => Which::All,
            "first" => Which::First,
            "not_first" => Which::NotFirst,
            _ => return None,
        };
        let comparison = comparison(node.attribute("compare").unwrap_or("eq"))?;
        let ignore_blanks =
            node.attribute("ignore-blanks").and_then(boolean).flatten() == Some(true);
        let values = self.expressions(node);
        if values.is_empty() {
            return None;
        }
        let marks = node
            .attribute("target")
            .is_none_or(|own| own == target || own == "default");
        Some(Test {
            name,
            which,
            comparison,
            ignore_blanks,
            values,
            marks,
        })
    }

    fn edit(&mut self, node: Node) -> Option<Edit> {
        let mode = match node.attribute("mode").unwrap_or("assign") {
            "assign" => Mode::Assign,
            "assign_replace" => Mode::AssignReplace,
            "prepend" => Mode::Prepend,
            "prepend_first" => Mode::PrependFirst,
            "append" => Mode::Append,
            "append_last" => Mode::AppendLast,
            "delete" => Mode::Delete,
            "delete_all" => Mode::DeleteAll,
            _ => return None,
        };
        Some(Edit {
            name: self.names.get(node.attribute("name")?),
            mode,
            binding: binding(node)?,
            values: self.expressions(node),
        })
    }

    /// Short for a rule about families.
    fn read_alias(&mut self, node: Node) {
        let Some(binding) = binding(node) else {
            return;
        };
        let mut rule = Rule::new();
        let mut families = Vec::new();
        let [mut prefer, mut accept, mut default] = [const { Vec::new() }; 3];
        let children = |node: Node| {
            let families = node.children().filter(|node| node.has_tag_name("family"));
            families.map(family).collect::<Vec<_>>()
        };
        for part in node.children().filter(Node::is_element) {
            match part.tag_name().name() {
                "family" => families.push(family(part)),
                "prefer" => prefer = children(part),
                "accept" => accept = children(part),
                "default" => default = children(part),
                "test" => match self.test(part, "pattern") {
                    Some(test) => rule.push(Step::Test(test)),
                    None => return,
                },
                _ => {}
            }
        }
        if families.is_empty() || prefer.is_empty() && accept.is_empty() && default.is_empty() {
            return;
        }
        self.note_generics(&families, &default);
        self.note_generics(&prefer, &families);
        rule.push(Step::Test(Test {
            name: Name::FAMILY,
            which: Which::Any,
            comparison: Comparison::Equal,
            ignore_blanks: true,
            values: families,
            marks: true,
        }));
        let edits = [
            (Mode::Prepend, prefer),
            (Mode::Append, accept),
            (Mode::AppendLast, default),
        ];
        for (mode, values) in edits {
            if !values.is_empty() {
                rule.push(Step::Edit(Edit {
                    name: Name::FAMILY,
                    mode,
                    binding,
                    values,
                }));
            }
        }
        self.wanted.push(rule);
    }

    /// Remembers which of the general families, among others, these belong to.
    fn note_generics(&mut self, families: &[Expression], general: &[Expression]) {
        let text = |family: &Expression| match family {
            Expression::Value(Value::Text(text)) => Some(text.clone()),
            _ => None,
        };
        let numbers: Vec<i32> = general
            .iter()
            .filter_map(|family| generic(&text(family)?.folded))
            .collect();
        if numbers.is_empty() {
            return;
        }
        for family in families.iter().filter_map(text) {
            let known = self.generics.entry(family.squeezed.clone()).or_default();
            known.extend(&numbers);
        }
    }

    /// Adds the general families that a font belongs to by the rules.
    pub fn add_generics(&self, font: &mut Pattern) {
        let more: Vec<Value> = font
            .get(Name::FAMILY)
            .iter()
            .filter_map(|(family, _)| self.generics.get(&family.as_text()?.squeezed))
            .flatten()
            .map(|number| Value::Integer(*number))
            .collect();
        if more.is_empty() {
            return;
        }
        font.edit(Name::GENERIC, |list| {
            list.retain(|(value, _)| *value != Value::Integer(0));
            for value in more {
                if !list.iter().any(|(known, _)| *known == value) {
                    list.push((value, Binding::Strong));
                }
            }
        });
    }

    fn expressions(&mut self, node: Node) -> Vec<Expression> {
        node.children()
            .filter(Node::is_element)
            .filter_map(|node| self.expression(node))
            .collect()
    }

    fn expression(&mut self, node: Node) -> Option<Expression> {
        let text = text_of(node);
        let value = match node.tag_name().name() {
            "string" => Value::text(&text),
            "int" => Value::Integer(integer(&text)? as i32),
            "double" => Value::Real(text.trim().parse().ok()?),
            "bool" => Value::Bool(boolean(text.trim())?),
            // Stands for no value at all.
            "const" if is_nil(node) => Value::Void,
            "const" => constant(text.trim())?,
            "range" => {
                let (first, last) = ends(node)?;
                Value::Range(first, last)
            }
            "charset" => {
                let mut chars = Chars::default();
                for part in node.children().filter(Node::is_element) {
                    let (first, last) = match part.tag_name().name() {
                        "int" => {
                            let character = integer(&text_of(part))?;
                            (character, character)
                        }
                        "range" => {
                            let (first, last) = ends(part)?;
                            (first as i64, last as i64)
                        }
                        _ => return None,
                    };
                    for character in first.max(0)..=last.min(0x10ffff) {
                        chars.insert(character as u32);
                    }
                }
                Value::Chars(Arc::new(chars))
            }
            "langset" => {
                let mut languages = Languages::default();
                for part in node.children().filter(|node| node.has_tag_name("string")) {
                    languages.insert(&text_of(part));
                }
                Value::Languages(Arc::new(languages))
            }
            "name" => return Some(Expression::Name(self.names.get(text.trim()))),
            "if" => {
                let parts = self.expressions(node).try_into().ok()?;
                return Some(Expression::If(Box::new(parts)));
            }
            name @ ("not" | "floor" | "ceil" | "round" | "trunc") => {
                let change = match name {
                    "not" => Change::Not,
                    "floor" => Change::Floor,
                    "ceil" => Change::Ceil,
                    "round" => Change::Round,
                    _ => Change::Truncate,
                };
                return Some(Expression::Change(
                    change,
                    Box::new(self.expressions(node).pop()?),
                ));
            }
            name => {
                let operator = match name {
                    "or" => Operator::Or,
                    "and" => Operator::And,
                    "plus" => Operator::Plus,
                    "minus" => Operator::Minus,
                    "times" => Operator::Times,
                    "divide" => Operator::Divide,
                    name => Operator::Compare(comparison(name)?),
                };
                // The last two first.
                return self
                    .expressions(node)
                    .into_iter()
                    .rev()
                    .reduce(|rest, first| Expression::Operator(operator, Box::new([first, rest])));
            }
        };
        Some(Expression::Value(value))
    }
}

fn text_of(node: Node) -> String {
    node.children()
        .filter(Node::is_text)
        .filter_map(|node| node.text())
        .collect()
}

fn is_nil(node: Node) -> bool {
    let mut attributes = node.attributes();
    attributes.any(|attribute| attribute.name() == "nil" && attribute.value() == "true")
}

fn family(node: Node) -> Expression {
    Expression::Value(Value::text(&text_of(node)))
}

/// Outside None if it is not a binding, inside for "same".
fn binding(node: Node) -> Option<Option<Binding>> {
    match node.attribute("binding").unwrap_or("weak") {
        "weak" => Some(Some(Binding::Weak)),
        "strong" => Some(Some(Binding::Strong)),
        "same" => Some(None),
        _ => None,
    }
}

fn comparison(name: &str) -> Option<Comparison> {
    Some(match name {
        "eq" => Comparison::Equal,
        "not_eq" => Comparison::NotEqual,
        "less" => Comparison::Less,
        "less_eq" => Comparison::LessEqual,
        "more" => Comparison::More,
        "more_eq" => Comparison::MoreEqual,
        "contains" => Comparison::Contains,
        "not_contains" => Comparison::NotContains,
        _ => return None,
    })
}

/// As in C, where a zero in front means another base.
fn integer(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text),
    };
    let number = if let Some(digits) = digits.strip_prefix("0x").or(digits.strip_prefix("0X")) {
        u32::from_str_radix(digits, 16)
    } else if digits.len() > 1 && digits.starts_with('0') {
        u32::from_str_radix(digits, 8)
    } else {
        digits.parse()
    };
    number.ok().map(|number| sign * i64::from(number))
}

fn ends(node: Node) -> Option<(f64, f64)> {
    let mut numbers =
        node.children()
            .filter(Node::is_element)
            .map(|node| match node.tag_name().name() {
                "int" => integer(&text_of(node)).map(|number| number as f64),
                _ => text_of(node).trim().parse().ok(),
            });
    let (first, last) = (numbers.next()??, numbers.next()??);
    (first <= last && numbers.next().is_none()).then_some((first, last))
}

/// Inside None if it does not matter.
fn boolean(text: &str) -> Option<Option<bool>> {
    let text = text.to_ascii_lowercase();
    match text.as_bytes() {
        [b't' | b'y' | b'1', ..] | [b'o', b'n', ..] => Some(Some(true)),
        [b'f' | b'n' | b'0', ..] | [b'o', b'f', ..] => Some(Some(false)),
        [b'd' | b'x' | b'2', ..] | [b'o', b'r', ..] => Some(None),
        _ => None,
    }
}

fn constant(name: &str) -> Option<Value> {
    let number = match &*name.to_ascii_lowercase() {
        "thin" => 0,
        "extralight" | "ultralight" => 40,
        "light" => 50,
        "demilight" | "semilight" => 55,
        "book" => 75,
        // The width of this name can't be asked for.
        "regular" | "normal" => 80,
        "medium" => 100,
        "demibold" | "semibold" => 180,
        "bold" => 200,
        "extrabold" | "ultrabold" => 205,
        "black" | "heavy" => 210,
        "extrablack" | "ultrablack" => 215,
        "roman" => 0,
        "italic" => 100,
        "oblique" => 110,
        "ultracondensed" => 50,
        "extracondensed" => 63,
        "condensed" => 75,
        "semicondensed" => 87,
        "semiexpanded" => 113,
        "expanded" => 125,
        "extraexpanded" => 150,
        "ultraexpanded" => 200,
        "proportional" => 0,
        "dual" => 90,
        "mono" => 100,
        "charcell" => 110,
        "unknown" | "hintnone" | "lcdnone" => 0,
        "rgb" | "hintslight" | "lcddefault" => 1,
        "bgr" | "hintmedium" | "lcdlight" => 2,
        "vrgb" | "hintfull" | "lcdlegacy" => 3,
        "vbgr" => 4,
        "none" => 5,
        name => generic(name)?,
    };
    Some(Value::Integer(number))
}

/// The numbers of the general families.
fn generic(name: &str) -> Option<i32> {
    Some(match name {
        "serif" => 1,
        "sans-serif" => 2,
        "monospace" => 3,
        "cursive" => 4,
        "fantasy" => 5,
        "system-ui" => 6,
        "ui-serif" => 7,
        "ui-sans-serif" => 8,
        "ui-monospace" => 9,
        "ui-rounded" => 10,
        "emoji" => 11,
        "math" => 12,
        "fangsong" => 13,
        _ => return None,
    })
}
