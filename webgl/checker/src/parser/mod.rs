//! Reads a shader, checks it and prints it, all in one pass.
//!
//! What a part of the shader prints goes to the end of `out` as soon as it is read, much like the
//! source itself, so there is no tree of the shader. If an expression turns out to be constant,
//! its value replaces what it had printed.

mod calls;
mod declarations;
mod expressions;
mod qualifiers;
mod statements;
mod words;

use std::collections::HashMap;
use std::rc::Rc;

use crate::builtins::Caller;
use crate::constant::Value;
use crate::log::{Log, Place, Result, error, whole_error};
use crate::packing;
use crate::preprocessor::{Kind, Source};
use crate::types::{Precision, Type, Types};
use crate::{Settings, Stage};
use declarations::Defaults;
use words::{Word, classify};

/// How deeply statements and expressions may nest, as in ANGLE.
const DEEPEST: u32 = 256;
/// How many functions may be open at a time.
const DEEPEST_CALLS: usize = 256;
/// The most memory for variables that are not uniforms, inputs or outputs.
const MOST_PRIVATE_BYTES: u64 = 1 << 20;
/// The largest that a variable may be.
const MOST_BYTES: u64 = 2 << 30;

pub fn parse(source: &Source, settings: &Settings, log: &mut Log) -> Result<String> {
    let mut parser = Parser::new(source, settings, log)?;
    if source.invariant && settings.stage == Stage::Vertex {
        parser.globals.push_str("invariant gl_Position;\n");
    }
    while parser.peek().kind != TokenKind::End {
        parser.global_declaration()?;
        parser.globals.push_str(&parser.out);
        parser.out.clear();
    }
    parser.finish()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TokenKind<'a> {
    Keyword(&'static str),
    Type(Type),
    /// A name, by its number.
    Name(u32),
    Number(&'a str),
    Value(i32),
    Sign(&'static str),
    End,
}

#[derive(Clone, Copy, Debug)]
struct Token<'a> {
    kind: TokenKind<'a>,
    place: Place,
}

/// What a name stands for.
#[derive(Clone, Copy, Debug)]
enum Symbol {
    Variable(u32),
    Struct(u32),
    Function,
    /// The name of a uniform block, which nothing can refer to.
    Block,
}

/// Where a variable gets its value from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Storage {
    /// It is an ordinary one, in a function or outside.
    Private,
    Const,
    /// A parameter that keeps its value.
    ConstIn,
    Uniform,
    /// A field of a uniform block without a name for its instance, or such an instance.
    Block,
    /// `attribute`, or `in` of a vertex shader.
    Attribute,
    VaryingIn,
    VaryingOut,
    /// `out` of a fragment shader.
    Output,
    /// Of the language itself, and only for reading.
    Given,
    /// Of the language itself, and for writing too.
    Special,
}

#[derive(Debug)]
struct Variable<'a> {
    name: &'a str,
    ty: Type,
    storage: Storage,
    /// Its value if it is known already.
    value: Option<Rc<[Value]>>,
    /// Whether it counts a loop of GLSL ES 1.00 whose body is being read.
    counts: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    In,
    Out,
    InOut,
}

#[derive(Clone, Debug)]
struct Parameter {
    ty: Type,
    direction: Direction,
}

#[derive(Debug)]
struct Function<'a> {
    name: &'a str,
    result: Type,
    parameters: Vec<Parameter>,
    /// What it prints, once its body has come.
    text: Option<String>,
    calls: Vec<u32>,
}

/// The function that is being read.
#[derive(Debug, Default)]
struct Current {
    result: Option<Type>,
    /// Whether it returns a value anywhere.
    returns: bool,
    calls: Vec<u32>,
    loops: u32,
    switches: u32,
}

struct Parser<'a, 's> {
    settings: &'s Settings,
    log: &'s mut Log,
    caller: Caller,
    es3: bool,
    tokens: Vec<Token<'a>>,
    position: usize,
    names: Vec<&'a str>,
    /// The meanings of each name and their scopes, the innermost last.
    symbols: Vec<Vec<(u32, Symbol)>>,
    /// The names that each open scope has declared.
    scopes: Vec<Vec<u32>>,
    /// The precisions that types have where none is given, for each scope.
    precisions: Vec<Vec<(Type, Precision)>>,
    types: Types<'a>,
    variables: Vec<Variable<'a>>,
    functions: Vec<Function<'a>>,
    /// The functions of each name.
    overloads: HashMap<&'a str, Vec<u32>>,
    current: Current,
    defaults: Defaults,
    uniforms: Vec<Type>,
    outputs: Vec<Output<'a>>,
    private_bytes: u64,
    /// What [`Parser::spend`] has counted.
    work: usize,
    writes_color: bool,
    writes_data: bool,
    depth: u32,
    /// Whether the value of a variable outside of functions is being read.
    in_global_value: bool,
    /// What the declarations outside of functions have printed.
    globals: String,
    /// What the current declaration or function has printed.
    out: String,
}

/// An output of a fragment shader.
#[derive(Debug)]
struct Output<'a> {
    name: &'a str,
    place: Place,
    location: Option<u32>,
    length: u32,
}

impl<'a, 's> Parser<'a, 's> {
    fn new(source: &Source<'a>, settings: &'s Settings, log: &'s mut Log) -> Result<Self> {
        let mut parser = Parser {
            settings,
            log,
            caller: Caller {
                stage: settings.stage,
                es3: source.es3,
                extensions: source.extensions,
            },
            es3: source.es3,
            tokens: Vec::with_capacity(source.tokens.len()),
            position: 0,
            names: Vec::new(),
            symbols: Vec::new(),
            scopes: vec![Vec::new()],
            precisions: vec![declarations::first_precisions(settings.stage)],
            types: Types::default(),
            variables: Vec::new(),
            functions: Vec::new(),
            overloads: HashMap::new(),
            current: Current::default(),
            defaults: Defaults::default(),
            uniforms: Vec::new(),
            outputs: Vec::new(),
            private_bytes: 0,
            work: 0,
            writes_color: false,
            writes_data: false,
            depth: 0,
            in_global_value: false,
            globals: String::with_capacity(source.tokens.len() * 8),
            out: String::new(),
        };
        if source.es3 {
            parser.globals.push_str("#version 300 es\n");
        }
        parser.read_words(source)?;
        Ok(parser)
    }

    /// Finds out what each word is, once for all the times that it comes.
    fn read_words(&mut self, source: &Source<'a>) -> Result<()> {
        let mut known: HashMap<&'a str, TokenKind<'a>> = HashMap::new();
        let mut after_point = false;
        for token in &source.tokens {
            let kind = match token.kind {
                Kind::Word(word) => {
                    let names = &mut self.names;
                    let mut add = || {
                        names.push(word);
                        TokenKind::Name(names.len() as u32 - 1)
                    };
                    match known.get(word) {
                        Some(kind) => *kind,
                        // The name of a field or of `.length` may be any word.
                        None if after_point => add(),
                        None => {
                            let kind = match classify(word, self.es3) {
                                Word::Keyword(keyword) => TokenKind::Keyword(keyword),
                                Word::Type(ty) => TokenKind::Type(ty),
                                Word::Name => add(),
                                Word::Reserved => {
                                    return error(
                                        token.place,
                                        word,
                                        "Illegal use of reserved word",
                                    );
                                }
                            };
                            known.insert(word, kind);
                            kind
                        }
                    }
                }
                Kind::Number(text) => TokenKind::Number(text),
                Kind::Value(value) => TokenKind::Value(value),
                Kind::Sign(sign) => TokenKind::Sign(sign),
                Kind::Other(_) | Kind::Newline | Kind::End => continue,
            };
            after_point = kind == TokenKind::Sign(".");
            self.tokens.push(Token {
                kind,
                place: token.place,
            });
        }
        self.symbols = self.names.iter().map(|_| Vec::new()).collect();
        Ok(())
    }

    fn peek(&self) -> Token<'a> {
        self.peek_at(0)
    }

    fn peek_at(&self, distance: usize) -> Token<'a> {
        let found = self.tokens.get(self.position + distance).copied();
        found.unwrap_or(Token {
            kind: TokenKind::End,
            place: self
                .tokens
                .last()
                .map(|last| last.place)
                .unwrap_or_default(),
        })
    }

    fn place(&self) -> Place {
        self.peek().place
    }

    fn next(&mut self) -> Token<'a> {
        let token = self.peek();
        self.position += 1;
        token
    }

    fn sees(&self, sign: &str) -> bool {
        matches!(self.peek().kind, TokenKind::Sign(found) if found == sign)
    }

    fn eat(&mut self, sign: &str) -> bool {
        let found = self.sees(sign);
        self.position += usize::from(found);
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = matches!(self.peek().kind, TokenKind::Keyword(found) if found == word);
        self.position += usize::from(found);
        found
    }

    fn expect(&mut self, sign: &str) -> Result<()> {
        if self.eat(sign) {
            Ok(())
        } else {
            self.unexpected()
        }
    }

    /// Refuses the next token.
    fn unexpected<T>(&self) -> Result<T> {
        let token = self.peek();
        error(token.place, self.text(token), "syntax error")
    }

    fn text(&self, token: Token) -> String {
        match token.kind {
            TokenKind::Keyword(word) => word.into(),
            TokenKind::Type(ty) => self.types.describe(ty),
            TokenKind::Name(name) => self.names[name as usize].into(),
            TokenKind::Number(text) => text.into(),
            TokenKind::Value(value) => value.to_string(),
            TokenKind::Sign(sign) => sign.into(),
            TokenKind::End => String::new(),
        }
    }

    /// Reads a name, whatever it stands for so far.
    fn name(&mut self) -> Result<u32> {
        let TokenKind::Name(name) = self.peek().kind else {
            return self.unexpected();
        };
        self.position += 1;
        Ok(name)
    }

    fn name_text(&self, name: u32) -> &'a str {
        self.names[name as usize]
    }

    /// Refuses names that the language or WebGL keeps for itself.
    fn check_name(&self, place: Place, name: &str) -> Result<()> {
        let prefixes = ["gl_", "webgl_", "_webgl_"];
        if prefixes.iter().any(|prefix| name.starts_with(prefix)) {
            return error(place, name, "reserved built-in name");
        }
        if name.contains("__") {
            let reason = "identifiers containing two consecutive underscores (__) are reserved as \
                          possible future keywords";
            return error(place, name, reason);
        }
        Ok(())
    }

    /// Runs `inner` one level deeper, unless that is too deep.
    fn nested<T>(&mut self, inner: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth == DEEPEST {
            return whole_error("Expression too complex.");
        }
        self.depth += 1;
        let result = inner(self);
        self.depth -= 1;
        result
    }

    fn scoped<T>(&mut self, inner: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.scopes.push(Vec::new());
        self.precisions.push(Vec::new());
        let result = inner(self);
        for name in self.scopes.pop().unwrap_or_default() {
            self.symbols[name as usize].pop();
        }
        self.precisions.pop();
        result
    }

    fn at_global_level(&self) -> bool {
        self.scopes.len() == 1
    }

    fn lookup(&self, name: u32) -> Option<Symbol> {
        self.symbols[name as usize]
            .last()
            .map(|(_, symbol)| *symbol)
    }

    /// Gives a name a meaning in the current scope. False if it has one there already.
    fn define(&mut self, name: u32, symbol: Symbol) -> bool {
        let scope = self.scopes.len() as u32;
        let symbols = &mut self.symbols[name as usize];
        if symbols.last().is_some_and(|(known, _)| *known == scope) {
            return false;
        }
        symbols.push((scope, symbol));
        if let Some(names) = self.scopes.last_mut() {
            names.push(name);
        }
        true
    }

    fn variable(&self, id: u32) -> &Variable<'a> {
        &self.variables[id as usize]
    }

    /// Checks what can only be known at the end, and puts together what was printed.
    fn finish(mut self) -> Result<String> {
        let Some(&[main]) = self.overloads.get("main").map(|ids| &ids[..]) else {
            return whole_error("Missing main()");
        };
        if self.functions[main as usize].text.is_none() {
            return whole_error("Missing main()");
        }
        let order = self.order_functions(main)?;
        if self.writes_color && self.writes_data {
            return whole_error("cannot use both gl_FragData and gl_FragColor");
        }
        self.check_outputs()?;
        if self.private_bytes > MOST_PRIVATE_BYTES {
            return whole_error(
                "Total size of declared private variables exceeds implementation-defined limit",
            );
        }
        let limits = &self.settings.limits;
        let vectors = match self.settings.stage {
            Stage::Vertex => limits.vertex_uniform_vectors,
            Stage::Fragment => limits.fragment_uniform_vectors,
        };
        if !packing::fits(&self.types, &self.uniforms, vectors as usize) {
            return whole_error("too many uniforms");
        }
        for id in order {
            if let Some(text) = &self.functions[id as usize].text {
                self.globals.push_str(text);
            }
        }
        Ok(self.globals)
    }

    fn check_outputs(&self) -> Result<()> {
        let most = self.settings.limits.draw_buffers;
        let mut taken: HashMap<u32, &str> = HashMap::new();
        for output in &self.outputs {
            let Some(location) = output.location else {
                if self.outputs.len() > 1 {
                    let reason = "must explicitly specify all locations when using multiple \
                                  fragment outputs";
                    return error(output.place, output.name, reason);
                }
                if output.length > most {
                    let reason = "output array size would exceed MAX_DRAW_BUFFERS";
                    return error(output.place, output.name, reason);
                }
                return Ok(());
            };
            let end = location.saturating_add(output.length);
            if end > most {
                let reason = if output.length > 1 {
                    "output array locations would exceed MAX_DRAW_BUFFERS"
                } else {
                    "output location must be < MAX_DRAW_BUFFERS"
                };
                return error(output.place, output.name, reason);
            }
            for location in location..end {
                if let Some(other) = taken.insert(location, output.name) {
                    let reason = format!(
                        "conflicting output locations with previously defined output '{other}'"
                    );
                    return error(output.place, output.name, reason);
                }
            }
        }
        Ok(())
    }

    /// The functions that `main` needs, each after those that it calls. All others have to follow
    /// the rules too.
    fn order_functions(&self, main: u32) -> Result<Vec<u32>> {
        #[derive(Clone, Copy, PartialEq)]
        enum State {
            New,
            Open,
            Done,
        }
        let count = self.functions.len() as u32;
        let mut states = vec![State::New; count as usize];
        let mut order = Vec::new();
        let mut needed = 0;
        // How many functions are open at the most when it runs, itself included.
        let mut depths = vec![1; count as usize];
        for start in std::iter::once(main).chain(0..count) {
            if states[start as usize] != State::New || self.functions[start as usize].text.is_none()
            {
                continue;
            }
            let mut stack = vec![(start, 0)];
            while let Some((id, call)) = stack.pop() {
                states[id as usize] = State::Open;
                let calls = &self.functions[id as usize].calls;
                let Some(&callee) = calls.get(call) else {
                    let deepest = calls.iter().map(|callee| depths[*callee as usize]).max();
                    depths[id as usize] = deepest.unwrap_or(0) + 1;
                    if depths[id as usize] > DEEPEST_CALLS {
                        return whole_error("Call stack too deep");
                    }
                    states[id as usize] = State::Done;
                    order.push(id);
                    continue;
                };
                stack.push((id, call + 1));
                let name = self.functions[callee as usize].name;
                match states[callee as usize] {
                    State::New if self.functions[callee as usize].text.is_none() => {
                        return whole_error(format!("Undefined function '{name}()' used"));
                    }
                    State::New => stack.push((callee, 0)),
                    State::Open => {
                        return whole_error(format!("Recursive function call of '{name}'"));
                    }
                    State::Done => {}
                }
            }
            if start == main && needed == 0 {
                needed = order.len();
            }
        }
        order.truncate(needed);
        Ok(order)
    }
}
