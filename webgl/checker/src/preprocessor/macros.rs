//! Macros and what they grow into.

use std::cell::Cell;
use std::rc::Rc;

use super::Preprocessor;
use super::lexer::{Kind, Token};
use crate::log::{Result, error, whole_error};

/// The most tokens that macros may have in the making at a time.
const MOST_PENDING: usize = 10_000;
/// How deeply calls of macros may nest in the arguments of others.
const DEEPEST: u32 = 200;
/// The most tokens that macros may make in all, also those that others consume. It keeps a few
/// lines from growing without end.
const MOST_STEPS: u32 = 4 << 20;

#[derive(Debug)]
pub struct Macro<'a> {
    /// None if it takes no brackets.
    pub parameters: Option<Vec<&'a str>>,
    pub body: Vec<Token<'a>>,
    pub meaning: Meaning,
    /// Whether what it made is still being read, so that its name in there stays as it is.
    pub open: Cell<bool>,
    /// How many calls of it are not complete yet.
    pub calls: Cell<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Meaning {
    /// The page has defined it.
    Own,
    Predefined,
    Line,
    File,
}

impl<'a> Macro<'a> {
    pub fn predefined(meaning: Meaning, value: i32) -> Self {
        Macro {
            parameters: None,
            body: vec![Token {
                kind: Kind::Value(value),
                place: Default::default(),
                spaced: false,
                settled: false,
            }],
            meaning,
            open: Cell::new(false),
            calls: Cell::new(0),
        }
    }

    pub fn same(&self, other: &Self) -> bool {
        self.parameters == other.parameters
            && self.body.len() == other.body.len()
            && self
                .body
                .iter()
                .zip(&other.body)
                .all(|(a, b)| a.kind == b.kind && a.spaced == b.spaced)
    }
}

/// What a macro has made and nobody has read yet.
pub struct Growth<'a> {
    /// None for the argument of a macro.
    origin: Option<Rc<Macro<'a>>>,
    tokens: Vec<Token<'a>>,
    next: usize,
}

impl<'a> Preprocessor<'a, '_> {
    /// The next token, with macros replaced.
    pub(super) fn next_expanded(&mut self) -> Result<Token<'a>> {
        loop {
            let mut token = self.pull()?;
            let Kind::Word(name) = token.kind else {
                return Ok(token);
            };
            if token.settled {
                return Ok(token);
            }
            let Some(found) = self.macros.get(name).cloned() else {
                return Ok(token);
            };
            if found.open.get() {
                token.settled = true;
                return Ok(token);
            }
            // The brackets can be in a later line, and directives can come before them.
            found.calls.set(found.calls.get() + 1);
            let grown = if found.parameters.is_none() {
                self.grow_word(&found, token)
            } else {
                let next = self.pull()?;
                if !next.is("(") {
                    self.pushed_back = Some(next);
                    found.calls.set(found.calls.get() - 1);
                    return Ok(token);
                }
                self.grow_call(&found, token, name)?
            };
            found.calls.set(found.calls.get() - 1);
            self.pending += grown.len();
            if self.pending > MOST_PENDING {
                return error(token.place, name, "out of memory");
            }
            found.open.set(true);
            self.growths.push(Growth {
                origin: Some(found),
                tokens: grown,
                next: 0,
            });
        }
    }

    fn grow_word(&self, found: &Macro<'a>, token: Token<'a>) -> Vec<Token<'a>> {
        let mut grown = found.body.clone();
        for new in &mut grown {
            new.place = token.place;
            match found.meaning {
                Meaning::Line => new.kind = Kind::Value(token.place.line),
                Meaning::File => new.kind = Kind::Value(token.place.file),
                _ => {}
            }
        }
        if let Some(first) = grown.first_mut() {
            first.spaced = token.spaced;
        }
        grown
    }

    /// Reads the arguments of a macro after the opening bracket and puts them into its body.
    fn grow_call(
        &mut self,
        found: &Macro<'a>,
        token: Token<'a>,
        name: &str,
    ) -> Result<Vec<Token<'a>>> {
        let mut arguments = vec![Vec::new()];
        let mut depth = 1;
        let mut place;
        loop {
            let next = self.pull()?;
            place = next.place;
            match next.kind {
                Kind::End => {
                    return error(token.place, name, "unterminated macro invocation");
                }
                Kind::Sign("(") => depth += 1,
                Kind::Sign(")") => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                Kind::Sign(",") if depth == 1 => {
                    arguments.push(Vec::new());
                    continue;
                }
                _ => {}
            }
            if let Some(argument) = arguments.last_mut() {
                argument.push(next);
            }
        }
        let parameters = found.parameters.as_deref().unwrap_or_default();
        if parameters.is_empty() && matches!(&arguments[..], [only] if only.is_empty()) {
            arguments.clear();
        }
        if arguments.len() != parameters.len() {
            let reason = if arguments.len() < parameters.len() {
                "Not enough arguments for macro"
            } else {
                "Too many arguments for macro"
            };
            return error(token.place, name, reason);
        }
        for argument in &mut arguments {
            *argument = self.expand(std::mem::take(argument))?;
        }
        let mut grown = Vec::with_capacity(found.body.len());
        for part in &found.body {
            let index = match part.kind {
                Kind::Word(word) => parameters.iter().position(|name| *name == word),
                _ => None,
            };
            let start = grown.len();
            match index {
                Some(index) => grown.extend_from_slice(&arguments[index]),
                None => grown.push(*part),
            }
            if grown.len() > MOST_PENDING {
                return error(token.place, name, "out of memory");
            }
            if let Some(first) = grown.get_mut(start) {
                first.spaced = part.spaced;
            }
        }
        for new in &mut grown {
            new.place = place;
        }
        if let Some(first) = grown.first_mut() {
            first.spaced = token.spaced;
        }
        Ok(grown)
    }

    /// Replaces the macros in some tokens on their own.
    pub(super) fn expand(&mut self, tokens: Vec<Token<'a>>) -> Result<Vec<Token<'a>>> {
        if tokens
            .iter()
            .all(|token| !matches!(token.kind, Kind::Word(_)))
        {
            return Ok(tokens);
        }
        if self.depth == DEEPEST {
            return whole_error("macro invocation chain too deep");
        }
        self.depth += 1;
        let alone = Growth {
            origin: None,
            tokens,
            next: 0,
        };
        let outer = std::mem::replace(&mut self.growths, vec![alone]);
        let outer_pushed_back = self.pushed_back.take();
        let mut expanded = Vec::new();
        loop {
            let token = self.next_expanded()?;
            if token.kind == Kind::End {
                break;
            }
            expanded.push(token);
            if expanded.len() + self.pending > MOST_PENDING {
                return error(token.place, token.text(), "out of memory");
            }
        }
        self.growths = outer;
        self.pushed_back = outer_pushed_back;
        self.depth -= 1;
        Ok(expanded)
    }

    /// The next token before macros are replaced in it: from what a macro has made, or else from
    /// the source.
    fn pull(&mut self) -> Result<Token<'a>> {
        if let Some(token) = self.pushed_back.take() {
            return Ok(token);
        }
        while let Some(growth) = self.growths.last_mut() {
            if let Some(token) = growth.tokens.get(growth.next) {
                growth.next += 1;
                self.steps += 1;
                if self.steps > MOST_STEPS {
                    return whole_error("the macros of this shader take too long");
                }
                return Ok(*token);
            }
            if let Some(Growth {
                origin: Some(origin),
                tokens,
                ..
            }) = self.growths.pop()
            {
                origin.open.set(false);
                self.pending -= tokens.len();
            }
        }
        if self.depth > 0 {
            // An argument ends where its tokens do.
            return Ok(Token {
                kind: Kind::End,
                place: self.lexer.place,
                spaced: false,
                settled: false,
            });
        }
        self.next_in_source()
    }
}
