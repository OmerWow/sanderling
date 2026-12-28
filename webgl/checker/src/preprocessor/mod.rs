//! Carries out the lines that begin with `#`, and replaces macros.

mod condition;
mod lexer;
mod macros;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::log::{Log, Place, Result, error, whole_error};
use crate::numbers::read_integer;
use crate::{Extensions, Settings};
use condition::Condition;
use lexer::Lexer;
pub use lexer::{Joined, Kind, Token, join_lines};
use macros::{Growth, Macro, Meaning};

/// The most tokens in a shader. The largest that pages have come with had about 40,000.
const MOST_TOKENS: usize = 1 << 20;

/// A shader after this step.
#[derive(Default)]
pub struct Source<'a> {
    pub tokens: Vec<Token<'a>>,
    /// Whether it is written in GLSL ES 3.00 and not in 1.00.
    pub es3: bool,
    /// The extensions that it has turned on.
    pub extensions: Extensions,
    /// Whether all outputs shall be invariant.
    pub invariant: bool,
}

struct Preprocessor<'a, 's> {
    settings: &'s Settings,
    log: &'s mut Log,
    lexer: Lexer<'a>,
    macros: HashMap<&'a str, Rc<Macro<'a>>>,
    /// What macros have made and nobody has read yet, the innermost last.
    growths: Vec<Growth<'a>>,
    pushed_back: Option<Token<'a>>,
    /// The tokens in `growths`.
    pending: usize,
    /// The tokens that macros have made so far.
    steps: u32,
    /// How deeply arguments of macros nest here.
    depth: u32,
    conditionals: Vec<Conditional>,
    /// Whether nothing but directives came before the next token in its line.
    line_starts: bool,
    /// Whether anything came before that rules out `#version`.
    started: bool,
    /// Whether anything but directives came before.
    has_code: bool,
    result: Source<'a>,
}

/// An `#if` that has not ended.
struct Conditional {
    place: Place,
    /// Whether it is inside something that is skipped.
    unreachable: bool,
    /// Whether the current part of it is skipped.
    skips: bool,
    /// Whether a part of it was used already.
    used: bool,
    /// Whether its `#else` has come.
    last: bool,
}

pub fn preprocess<'a>(
    source: &'a Joined,
    settings: &Settings,
    log: &mut Log,
) -> Result<Source<'a>> {
    let mut macros = HashMap::new();
    let mut define = |name, meaning, value| {
        macros.insert(name, Rc::new(Macro::predefined(meaning, value)));
    };
    define("__LINE__", Meaning::Line, 0);
    define("__FILE__", Meaning::File, 0);
    define("__VERSION__", Meaning::Predefined, 100);
    define("GL_ES", Meaning::Predefined, 1);
    define("GL_FRAGMENT_PRECISION_HIGH", Meaning::Predefined, 1);
    for (name, get) in EXTENSIONS {
        if *get(&mut settings.extensions.clone()) {
            define(name, Meaning::Predefined, 1);
        }
    }
    let mut preprocessor = Preprocessor {
        settings,
        log,
        lexer: Lexer::new(source, if settings.webgl2 { 1024 } else { 256 }),
        macros,
        growths: Vec::new(),
        pushed_back: None,
        pending: 0,
        steps: 0,
        depth: 0,
        conditionals: Vec::new(),
        line_starts: true,
        started: false,
        has_code: false,
        result: Source::default(),
    };
    preprocessor.result.tokens.reserve(source.text.len() / 4);
    loop {
        let token = preprocessor.next_expanded()?;
        match token.kind {
            Kind::End => break,
            Kind::Other(_) | Kind::Sign("#") => {
                return error(token.place, token.text(), "invalid character");
            }
            _ => preprocessor.result.tokens.push(token),
        }
        if preprocessor.result.tokens.len() > MOST_TOKENS {
            return whole_error("the shader is too long");
        }
    }
    if let Some(conditional) = preprocessor.conditionals.last() {
        return error(
            conditional.place,
            "#if",
            "unexpected end of file found in conditional block",
        );
    }
    Ok(preprocessor.result)
}

type Switch = fn(&mut Extensions) -> &mut bool;

const EXTENSIONS: [(&str, Switch); 3] = [
    ("GL_OES_standard_derivatives", |all| &mut all.derivatives),
    ("GL_EXT_shader_texture_lod", |all| &mut all.texture_lod),
    ("GL_EXT_frag_depth", |all| &mut all.frag_depth),
];

impl<'a> Preprocessor<'a, '_> {
    /// The next token outside of directives and of what they skip.
    fn next_in_source(&mut self) -> Result<Token<'a>> {
        loop {
            let token = self.lexer.next()?;
            let starts_line = std::mem::replace(&mut self.line_starts, false);
            match token.kind {
                Kind::Newline => self.line_starts = true,
                Kind::Sign("#") if starts_line => {
                    self.directive()?;
                    self.line_starts = true;
                    self.started = true;
                }
                Kind::End => return Ok(token),
                _ if self.skips() => {}
                _ => {
                    self.started = true;
                    self.has_code = true;
                    return Ok(token);
                }
            }
        }
    }

    fn skips(&self) -> bool {
        let last = self.conditionals.last();
        last.is_some_and(|conditional| conditional.unreachable || conditional.skips)
    }

    /// Reads and carries out a directive after its `#`, up to the end of its line.
    fn directive(&mut self) -> Result<()> {
        let mut line = Vec::new();
        loop {
            let token = self.lexer.next()?;
            if token.ends_line() {
                break;
            }
            line.push(token);
        }
        let Some((name, line)) = line.split_first() else {
            return Ok(());
        };
        let word = match name.kind {
            Kind::Word(word) => word,
            _ => "",
        };
        let place = name.place;
        match word {
            "if" | "ifdef" | "ifndef" => {
                let unreachable = self.skips();
                let holds = !unreachable
                    && match word {
                        "if" => self.condition(place, line)?,
                        _ => self.is_defined(place, line)? == (word == "ifdef"),
                    };
                self.conditionals.push(Conditional {
                    place,
                    unreachable,
                    skips: !holds,
                    used: holds,
                    last: false,
                });
            }
            "elif" | "else" | "endif" => self.next_part(place, word, line)?,
            _ if self.skips() => return Ok(()),
            "define" => self.define(place, line)?,
            "undef" => self.undefine(place, line)?,
            "error" => {
                let words: Vec<String> = line.iter().map(Token::text).collect();
                return error(place, "#error", words.join(" "));
            }
            "pragma" => self.pragma(place, line)?,
            "extension" => self.extension(place, line)?,
            "version" => self.version(place, line)?,
            "line" => self.line(place, line)?,
            _ => return error(place, name.text(), "invalid directive name"),
        }
        Ok(())
    }

    /// `#elif`, `#else` and `#endif`.
    fn next_part(&mut self, place: Place, word: &str, line: &[Token<'a>]) -> Result<()> {
        let Some(conditional) = self.conditionals.last_mut() else {
            let reason = format!("unexpected #{word} found without a matching #if");
            return error(place, word, reason);
        };
        if word == "endif" {
            self.conditionals.pop();
        } else if conditional.unreachable {
            return Ok(());
        } else if conditional.last {
            let reason = format!("unexpected #{word} found after another #else");
            return error(place, word, reason);
        } else if conditional.used {
            conditional.skips = true;
            conditional.last = word == "else";
            if word == "elif" {
                return Ok(());
            }
        } else if word == "else" {
            (conditional.skips, conditional.used) = (false, true);
            conditional.last = true;
        } else {
            let holds = self.condition(place, line)?;
            if let Some(conditional) = self.conditionals.last_mut() {
                (conditional.skips, conditional.used) = (!holds, holds);
            }
            return Ok(());
        }
        expect_end(line, "unexpected token after conditional expression")
    }

    /// Works out what follows `#if` or `#elif`.
    fn condition(&mut self, place: Place, line: &[Token<'a>]) -> Result<bool> {
        let unexpected = "unexpected token after conditional expression";
        let mut tokens = Vec::with_capacity(line.len());
        let mut rest = line;
        while let Some((&token, after)) = rest.split_first() {
            rest = after;
            if token.kind != Kind::Word("defined") {
                tokens.push(token);
                continue;
            }
            let (name, after) = match rest {
                [open, name, close, after @ ..] if open.is("(") && close.is(")") => (name, after),
                [name, after @ ..] => (name, after),
                [] => return error(place, "defined", unexpected),
            };
            let Kind::Word(word) = name.kind else {
                return error(name.place, name.text(), unexpected);
            };
            rest = after;
            tokens.push(Token {
                kind: Kind::Value(self.macros.contains_key(word).into()),
                ..token
            });
        }
        let tokens = self.expand(tokens)?;
        // Whether macros may bring this word along is left open by the language.
        if let Some(token) = tokens
            .iter()
            .find(|token| token.kind == Kind::Word("defined"))
        {
            return error(token.place, "defined", unexpected);
        }
        let mut condition = Condition {
            tokens: &tokens,
            place,
            depth: 0,
            unexpected,
        };
        let value = condition.value(1, true)?;
        expect_end(condition.tokens, unexpected)?;
        Ok(value != 0)
    }

    fn is_defined(&self, place: Place, line: &[Token<'a>]) -> Result<bool> {
        let (name, rest) = read_word(place, line)?;
        expect_end(rest, "unexpected token after conditional expression")?;
        Ok(self.macros.contains_key(name))
    }

    fn define(&mut self, place: Place, line: &[Token<'a>]) -> Result<()> {
        let (name, mut rest) = read_word(place, line)?;
        let known = self.macros.get(name);
        if known.is_some_and(|known| known.meaning != Meaning::Own) {
            return error(place, name, "predefined macro redefined");
        }
        if name == "defined" || name.starts_with("GL_") {
            return error(place, name, "macro name is reserved");
        }
        if name.contains("__") {
            let reason = "macro name with a double underscore is reserved - unintented behavior \
                          is possible";
            self.log.warn(place, name, reason);
        }
        let mut parameters = None;
        if let Some((open, inside)) = rest.split_first()
            && open.is("(")
            && !open.spaced
        {
            let mut names = Vec::new();
            rest = inside;
            if let Some((close, after)) = rest.split_first()
                && close.is(")")
            {
                rest = after;
            } else {
                loop {
                    let (name, after) = read_word(place, rest)?;
                    if names.contains(&name) {
                        return error(place, name, "duplicate macro parameter name");
                    }
                    names.push(name);
                    let Some((next, after)) = after.split_first() else {
                        return error(place, "", "unexpected token");
                    };
                    rest = after;
                    if next.is(")") {
                        break;
                    }
                    if !next.is(",") {
                        return error(next.place, next.text(), "unexpected token");
                    }
                    // ANGLE lets the last comma pass.
                    if let Some((close, after)) = rest.split_first()
                        && close.is(")")
                    {
                        rest = after;
                        break;
                    }
                }
            }
            parameters = Some(names);
        }
        let mut body = rest.to_vec();
        if let Some(first) = body.first_mut() {
            first.spaced = false;
        }
        let new = Macro {
            parameters,
            body,
            meaning: Meaning::Own,
            open: Cell::new(false),
            calls: Cell::new(0),
        };
        match known {
            Some(known) if !known.same(&new) => error(place, name, "macro redefined"),
            Some(_) => Ok(()),
            None => {
                self.macros.insert(name, Rc::new(new));
                Ok(())
            }
        }
    }

    fn undefine(&mut self, place: Place, line: &[Token<'a>]) -> Result<()> {
        let (name, rest) = read_word(place, line)?;
        if let Some(known) = self.macros.get(name) {
            if known.meaning != Meaning::Own {
                return error(place, name, "predefined macro undefined");
            }
            if known.calls.get() > 0 {
                return error(place, name, "macro undefined while being invoked");
            }
            self.macros.remove(name);
        }
        expect_end(rest, "unexpected token")
    }

    fn pragma(&mut self, place: Place, line: &[Token<'a>]) -> Result<()> {
        let (standard, line) = match line {
            [first, rest @ ..] if first.kind == Kind::Word("STDGL") => (true, rest),
            _ => (false, line),
        };
        let word = |token: &Token<'a>| match token.kind {
            Kind::Word(word) => Some(word),
            _ => None,
        };
        let (name, value) = match line {
            [] => return Ok(()),
            [name] => (word(name), Some("")),
            [name, open, value, close] if open.is("(") && close.is(")") => {
                (word(name), word(value))
            }
            _ => (None, None),
        };
        match (standard, name.zip(value)) {
            (true, Some(("invariant", "all"))) => {
                if self.result.es3 && self.settings.stage == crate::Stage::Fragment {
                    let reason = "#pragma STDGL invariant(all) can not be used in fragment shader";
                    return error(place, "invariant", reason);
                }
                self.result.invariant = true;
            }
            // Nothing here depends on them.
            (true, Some(_)) | (false, Some(("optimize" | "debug", "on" | "off"))) => {}
            (false, Some((name @ ("optimize" | "debug"), value))) => {
                return error(
                    place,
                    name,
                    format!("invalid pragma value '{value}', 'on' or 'off' expected"),
                );
            }
            _ => {
                let name = name.unwrap_or_default();
                self.log.warn(place, name, "unrecognized pragma");
            }
        }
        Ok(())
    }

    fn extension(&mut self, place: Place, line: &[Token<'a>]) -> Result<()> {
        let [name, colon, behavior] = line else {
            return error(place, "extension", "invalid extension directive");
        };
        let (Kind::Word(name), true, Kind::Word(behavior)) =
            (name.kind, colon.is(":"), behavior.kind)
        else {
            return error(place, "extension", "invalid extension directive");
        };
        if self.has_code {
            let reason = "extension directive must occur before any non-preprocessor tokens";
            if self.result.es3 || self.settings.webgl2 {
                return error(place, "extension", reason);
            }
            // Pages for WebGL 1 have come to rely on it.
            self.log.warn(place, "extension", reason);
        }
        let on = match behavior {
            "require" | "enable" | "warn" => true,
            "disable" => false,
            _ => return error(place, behavior, "behavior invalid"),
        };
        if name == "all" {
            if matches!(behavior, "require" | "enable") {
                let reason = format!("extension 'all' cannot have '{behavior}' behavior");
                return error(place, "all", reason);
            }
            self.result.extensions = if on {
                self.settings.extensions
            } else {
                Extensions::default()
            };
            return Ok(());
        }
        let known = EXTENSIONS
            .iter()
            .find(|(known, get)| *known == name && *get(&mut self.settings.extensions.clone()));
        if let Some((_, get)) = known {
            *get(&mut self.result.extensions) = on;
        } else if behavior == "require" {
            return error(place, name, "extension is not supported");
        } else {
            self.log.warn(place, name, "extension is not supported");
        }
        Ok(())
    }

    fn version(&mut self, place: Place, line: &[Token<'a>]) -> Result<()> {
        if self.started {
            let reason = "#version directive must occur before anything else, except for comments \
                          and white space";
            return error(place, "version", reason);
        }
        let Some((number, rest)) = line.split_first() else {
            return error(place, "version", "invalid version directive");
        };
        let version = match number.kind {
            Kind::Number(text) => read_integer(text).map(|number| number.value),
            _ => None,
        };
        let Some(version) = version else {
            return error(place, number.text(), "invalid version number");
        };
        let rest = match rest {
            [word, rest @ ..] if version >= 300 && word.kind == Kind::Word("es") => rest,
            _ if version >= 300 => {
                return error(place, "version", "invalid version directive");
            }
            _ => rest,
        };
        expect_end(rest, "unexpected token")?;
        if version >= 300 && place.line > 1 {
            let reason = "#version directive must occur on the first line of the shader";
            return error(place, "version", reason);
        }
        if version != 100 && (version != 300 || !self.settings.webgl2) {
            return error(place, version.to_string(), "unsupported shader version");
        }
        self.result.es3 = version == 300;
        let version = Macro::predefined(Meaning::Predefined, version as i32);
        self.macros.insert("__VERSION__", Rc::new(version));
        Ok(())
    }

    fn line(&mut self, place: Place, line: &[Token<'a>]) -> Result<()> {
        let tokens = self.expand(line.to_vec())?;
        let mut condition = Condition {
            tokens: &tokens,
            place,
            depth: 0,
            unexpected: "invalid line number",
        };
        let number = condition.value(1, true)?;
        if !condition.tokens.is_empty() {
            condition.unexpected = "invalid file number";
            self.lexer.place.file = condition.value(1, true)?;
        }
        expect_end(condition.tokens, "unexpected token")?;
        self.lexer.place.line = number;
        Ok(())
    }
}

fn read_word<'a, 't>(place: Place, line: &'t [Token<'a>]) -> Result<(&'a str, &'t [Token<'a>])> {
    match line.split_first() {
        Some((token, rest)) => match token.kind {
            Kind::Word(word) => Ok((word, rest)),
            _ => error(token.place, token.text(), "unexpected token"),
        },
        None => error(place, "", "unexpected token"),
    }
}

fn expect_end(line: &[Token], reason: &str) -> Result<()> {
    match line.first() {
        Some(token) => error(token.place, token.text(), reason),
        None => Ok(()),
    }
}
