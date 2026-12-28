//! Cuts the source into tokens.

use crate::log::{Place, Result, error};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind<'a> {
    Word(&'a str),
    /// What begins like a number. Whether it is one shows only when something reads it.
    Number(&'a str),
    /// What `__LINE__` and its like stand for.
    Value(i32),
    Sign(&'static str),
    /// A character that means nothing in a shader. It matters only outside of what `#if` skips.
    Other(char),
    Newline,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub kind: Kind<'a>,
    pub place: Place,
    /// Whether there is a space before it.
    pub spaced: bool,
    /// Whether it is the name of a macro that must stay as it is.
    pub settled: bool,
}

impl<'a> Token<'a> {
    pub fn is(&self, sign: &str) -> bool {
        matches!(self.kind, Kind::Sign(found) if found == sign)
    }

    pub fn ends_line(&self) -> bool {
        matches!(self.kind, Kind::Newline | Kind::End)
    }

    /// How it looks in a message.
    pub fn text(&self) -> String {
        match self.kind {
            Kind::Word(text) | Kind::Number(text) => text.into(),
            Kind::Value(value) => value.to_string(),
            Kind::Sign(sign) => sign.into(),
            Kind::Other(character) => character.into(),
            Kind::Newline | Kind::End => String::new(),
        }
    }
}

/// Longer ones come before those that they begin with.
const SIGNS: [&str; 46] = [
    "<<=", ">>=", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "^^", "+=", "-=",
    "*=", "/=", "%=", "&=", "|=", "^=", "(", ")", "[", "]", "{", "}", ".", ",", ";", ":", "?", "=",
    "+", "-", "*", "/", "%", "<", ">", "!", "~", "&", "|", "^", "#",
];

/// A source whose lines are joined where one ends in a backslash.
pub struct Joined<'a> {
    pub text: std::borrow::Cow<'a, str>,
    /// Where in the text lines were joined.
    joints: Vec<usize>,
}

pub fn join_lines(source: &str) -> Joined<'_> {
    if !source.contains("\\\n") && !source.contains("\\\r") {
        return Joined {
            text: source.into(),
            joints: Vec::new(),
        };
    }
    let mut text = String::with_capacity(source.len());
    let mut joints = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find('\\') {
        text.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let next = ["\r\n", "\n", "\r"]
            .into_iter()
            .find_map(|end| after.strip_prefix(end));
        if next.is_some() {
            joints.push(text.len());
        } else {
            text.push('\\');
        }
        rest = next.unwrap_or(after);
    }
    text.push_str(rest);
    Joined {
        text: text.into(),
        joints,
    }
}

pub struct Lexer<'a> {
    text: &'a str,
    position: usize,
    joints: &'a [usize],
    pub place: Place,
    longest_token: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a Joined, longest_token: usize) -> Self {
        Lexer {
            text: &source.text,
            position: 0,
            joints: &source.joints,
            place: Place { file: 0, line: 1 },
            longest_token,
        }
    }

    pub fn next(&mut self) -> Result<Token<'a>> {
        let spaced = self.skip_space()?;
        while let [joint, rest @ ..] = self.joints
            && *joint <= self.position
        {
            self.place.line = self.place.line.wrapping_add(1);
            self.joints = rest;
        }
        let place = self.place;
        let rest = &self.text[self.position..];
        let (kind, length) = match rest.as_bytes() {
            [] => (Kind::End, 0),
            [b'\r', b'\n', ..] => (Kind::Newline, 2),
            [b'\r' | b'\n', ..] => (Kind::Newline, 1),
            [b'a'..=b'z' | b'A'..=b'Z' | b'_', ..] => {
                let length = word_length(rest);
                (Kind::Word(&rest[..length]), length)
            }
            [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..] => {
                let length = number_length(rest);
                (Kind::Number(&rest[..length]), length)
            }
            [first, ..] => {
                let mut signs = SIGNS.iter().filter(|sign| sign.as_bytes()[0] == *first);
                match signs.find(|sign| rest.starts_with(**sign)) {
                    Some(sign) => (Kind::Sign(sign), sign.len()),
                    None => {
                        let character = rest.chars().next().unwrap_or_default();
                        (Kind::Other(character), character.len_utf8())
                    }
                }
            }
        };
        if length > self.longest_token {
            return error(place, &rest[..length], "Token too long");
        }
        self.position += length;
        if kind == Kind::Newline {
            self.place.line = place.line.wrapping_add(1);
        }
        Ok(Token {
            kind,
            place,
            spaced,
            settled: false,
        })
    }

    /// Skips spaces and comments up to the end of the line, and tells whether there were any.
    fn skip_space(&mut self) -> Result<bool> {
        let start = self.position;
        loop {
            let rest = &self.text.as_bytes()[self.position..];
            self.position += match rest {
                [b' ' | b'\t' | 0x0b | 0x0c, ..] => 1,
                [b'/', b'/', ..] => rest
                    .iter()
                    .position(|byte| matches!(byte, b'\n' | b'\r'))
                    .unwrap_or(rest.len()),
                [b'/', b'*', ..] => {
                    let inside = &self.text[self.position + 2..];
                    let Some(length) = inside.find("*/") else {
                        return error(
                            self.place,
                            "EOF while in a comment",
                            "unexpected end of file found in comment",
                        );
                    };
                    let lines = count_lines(&inside[..length]);
                    self.place.line = self.place.line.wrapping_add(lines);
                    length + 4
                }
                _ => return Ok(self.position > start),
            };
        }
    }
}

fn count_lines(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let ends =
        |&at: &usize| bytes[at] == b'\n' || bytes[at] == b'\r' && bytes.get(at + 1) != Some(&b'\n');
    (0..bytes.len()).filter(ends).count() as i32
}

fn word_length(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        .count()
}

/// The preprocessor takes more for a number than the language does, such as `1.5.x` or `0xE+1`.
fn number_length(text: &str) -> usize {
    let mut previous = b'0';
    text.bytes()
        .take_while(|&byte| {
            let belongs = byte.is_ascii_alphanumeric()
                || matches!(byte, b'_' | b'.')
                || matches!(byte, b'+' | b'-') && matches!(previous, b'e' | b'E');
            previous = byte;
            belongs
        })
        .count()
}
