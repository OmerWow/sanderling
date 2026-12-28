/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! Sanderling: makes WebRender's shaders short while the browser is built, so that drivers read
//! them faster. In place of `glslopt`, which is written in C++.
//!
//! It does the work of the preprocessor and drops every function, variable and type that `main`
//! does not need. That is most of the text, as each shader includes all that is shared. What is
//! left stays as it was written: drivers optimise it anyway.
//!
//! It knows as much of GLSL as WebRender uses, and gives an error for what it does not know.

use std::collections::{HashMap, HashSet, VecDeque};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone)]
struct Macro {
    /// `None` for one without parentheses.
    parameters: Option<Vec<String>>,
    body: Vec<String>,
}

type Macros = HashMap<String, Macro>;

/// A piece of the shader outside of all functions.
struct Declaration {
    text: Vec<String>,
    /// What it declares. Without a name it is always kept.
    names: Vec<String>,
}

pub fn trim(source: &str) -> Result<String> {
    let mut macros = Macros::new();
    let mut define = |name: &str, value: &str| {
        let body = vec![value.to_owned()];
        macros.insert(
            name.to_owned(),
            Macro {
                parameters: None,
                body,
            },
        );
    };
    let source = without_comments(&source.replace("\\\r\n", " ").replace("\\\n", " "))?;
    let version = source
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("#version "));
    let version = version.ok_or("the first line has no version")?.trim();
    define("__VERSION__", version.split(' ').next().unwrap());
    if version.ends_with("es") {
        define("GL_ES", "1");
    }

    let mut head = format!("#version {version}\n");
    let mut code = Vec::new();
    // What is between two directives. A call of a macro can take several lines.
    let mut pending = Vec::new();
    // For each `#if` around the line: whether it is read, and whether a branch was read already.
    let mut branches: Vec<(bool, bool)> = Vec::new();
    for line in source.lines().skip(1) {
        let line = line.trim();
        let reads = branches.iter().all(|branch| branch.0);
        let Some(directive) = line.strip_prefix('#') else {
            if reads {
                pending.extend(tokens(line)?);
            }
            continue;
        };
        code.extend(expand(std::mem::take(&mut pending), &macros, &[])?);
        let directive = directive.trim_start();
        let end = directive
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(directive.len());
        let (name, rest) = directive.split_at(end);
        let rest = rest.trim();
        match name {
            "if" | "ifdef" | "ifndef" => {
                let holds = reads
                    && match name {
                        "if" => condition(rest, &macros)?,
                        "ifdef" => macros.contains_key(rest),
                        _ => !macros.contains_key(rest),
                    };
                branches.push((holds, holds));
            }
            "elif" | "else" => {
                let (_, done) = branches.pop().ok_or("#else without #if")?;
                let around = branches.iter().all(|branch| branch.0);
                let holds = around && !done && (name == "else" || condition(rest, &macros)?);
                branches.push((holds, done || holds));
            }
            "endif" => {
                branches.pop().ok_or("#endif without #if")?;
            }
            _ if !reads => {}
            "define" => {
                let (name, value) = read_macro(rest)?;
                macros.insert(name, value);
            }
            "undef" => {
                macros.remove(rest);
            }
            "extension" if code.is_empty() => head += &format!("{line}\n"),
            _ => return Err(format!("not known: {line}")),
        }
    }
    if !branches.is_empty() {
        return Err("an #if does not end".to_owned());
    }
    code.extend(expand(pending, &macros, &[])?);

    let declarations = declarations(code)?;
    let is_needed = needed(&declarations)?;
    let mut text = head;
    for (declaration, _) in declarations
        .iter()
        .zip(is_needed)
        .filter(|(_, needed)| *needed)
    {
        write(&declaration.text, &mut text);
    }
    Ok(text)
}

fn without_comments(source: &str) -> Result<String> {
    let mut text = String::new();
    let mut rest = source;
    while let Some(start) = rest.find('/') {
        text += &rest[..start];
        rest = &rest[start..];
        if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if rest.starts_with("/*") {
            text.push(' ');
            rest = &rest[rest.find("*/").ok_or("a comment does not end")? + 2..];
        } else {
            text.push('/');
            rest = &rest[1..];
        }
    }
    Ok(text + rest)
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_name(token: &str) -> bool {
    token.starts_with(|c: char| is_word(c) && !c.is_ascii_digit())
}

fn tokens(line: &str) -> Result<Vec<String>> {
    const LONG: [&str; 20] = [
        "<<=", ">>=", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "==", "!=", "<=",
        ">=", "&&", "||", "^^", "<<",
    ];
    let mut tokens = Vec::new();
    let mut rest = line.trim_start();
    while let Some(first) = rest.chars().next() {
        let second = rest.chars().nth(1).unwrap_or(' ');
        let length = if first.is_ascii_digit() || (first == '.' && second.is_ascii_digit()) {
            let mut last = first;
            rest.find(|c: char| {
                let sign = (c == '+' || c == '-')
                    && (last == 'e' || last == 'E')
                    && !rest.starts_with("0x");
                last = c;
                !(is_word(c) || c == '.' || sign)
            })
            .unwrap_or(rest.len())
        } else if is_word(first) {
            rest.find(|c| !is_word(c)).unwrap_or(rest.len())
        } else if let Some(long) = LONG.iter().find(|long| rest.starts_with(**long)) {
            long.len()
        } else if rest.starts_with(">>") {
            2
        } else if first.is_ascii_punctuation() && !"\"'`@$\\#".contains(first) {
            1
        } else {
            return Err(format!("not known: {rest}"));
        };
        tokens.push(rest[..length].to_owned());
        rest = rest[length..].trim_start();
    }
    Ok(tokens)
}

fn read_macro(text: &str) -> Result<(String, Macro)> {
    let end = text.find(|c| !is_word(c)).unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    let (parameters, body) = match rest.strip_prefix('(') {
        Some(rest) => {
            let (parameters, body) = rest.split_once(')').ok_or("a macro without `)`")?;
            let parameters = parameters.split(',').map(|name| name.trim().to_owned());
            (Some(parameters.collect()), body)
        }
        None => (None, rest),
    };
    if body.contains('#') {
        return Err(format!("not known: {text}"));
    }
    Ok((
        name.to_owned(),
        Macro {
            parameters,
            body: tokens(body)?,
        },
    ))
}

/// Puts in what macros stand for. `inside` are the ones that this is a part of.
fn expand(tokens: Vec<String>, macros: &Macros, inside: &[&str]) -> Result<Vec<String>> {
    let mut output = Vec::new();
    let mut tokens = VecDeque::from(tokens);
    while let Some(token) = tokens.pop_front() {
        let found = macros
            .get_key_value(&token)
            .filter(|(name, _)| !inside.contains(&name.as_str()));
        let Some((name, found)) = found else {
            output.push(token);
            continue;
        };
        let mut body = found.body.clone();
        if let Some(parameters) = &found.parameters {
            if tokens.front().map(String::as_str) != Some("(") {
                output.push(token);
                continue;
            }
            tokens.pop_front();
            let mut arguments = vec![Vec::new()];
            let mut depth = 0;
            loop {
                let next = tokens.pop_front().ok_or(format!("{name} has no `)`"))?;
                match next.as_str() {
                    ")" if depth == 0 => break,
                    "," if depth == 0 => {
                        arguments.push(Vec::new());
                        continue;
                    }
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                }
                arguments.last_mut().unwrap().push(next);
            }
            if arguments.len() != parameters.len() {
                return Err(format!("{name} has {} arguments", arguments.len()));
            }
            let arguments = arguments
                .into_iter()
                .map(|argument| expand(argument, macros, inside));
            let arguments = arguments.collect::<Result<Vec<_>>>()?;
            body = body
                .into_iter()
                .flat_map(
                    |token| match parameters.iter().position(|name| *name == token) {
                        Some(index) => arguments[index].clone(),
                        None => vec![token],
                    },
                )
                .collect();
        }
        let inside: Vec<&str> = inside.iter().copied().chain([name.as_str()]).collect();
        output.extend(expand(body, macros, &inside)?);
    }
    Ok(output)
}

fn condition(text: &str, macros: &Macros) -> Result<bool> {
    let mut plain = Vec::new();
    let mut tokens = tokens(text)?.into_iter();
    while let Some(token) = tokens.next() {
        if token != "defined" {
            plain.push(token);
            continue;
        }
        let mut name = tokens.next().ok_or("defined what?")?;
        if name == "(" {
            name = tokens.next().ok_or("defined what?")?;
            tokens
                .next()
                .filter(|end| end == ")")
                .ok_or("defined( without `)`")?;
        }
        plain.push((macros.contains_key(&name) as u8).to_string());
    }
    let mut tokens = VecDeque::from(expand(plain, macros, &[])?);
    let value = any(&mut tokens)?;
    match tokens.front() {
        Some(token) => Err(format!("not known: {token} in {text}")),
        None => Ok(value != 0),
    }
}

fn next_is(tokens: &mut VecDeque<String>, wanted: &str) -> bool {
    let found = tokens.front().is_some_and(|token| token == wanted);
    if found {
        tokens.pop_front();
    }
    found
}

fn any(tokens: &mut VecDeque<String>) -> Result<i64> {
    let mut value = all(tokens)?;
    while next_is(tokens, "||") {
        value = (all(tokens)? != 0 || value != 0) as i64;
    }
    Ok(value)
}

fn all(tokens: &mut VecDeque<String>) -> Result<i64> {
    let mut value = compared(tokens)?;
    while next_is(tokens, "&&") {
        value = (compared(tokens)? != 0 && value != 0) as i64;
    }
    Ok(value)
}

fn compared(tokens: &mut VecDeque<String>) -> Result<i64> {
    let value = single(tokens)?;
    if next_is(tokens, "==") {
        Ok((value == single(tokens)?) as i64)
    } else if next_is(tokens, "!=") {
        Ok((value != single(tokens)?) as i64)
    } else {
        Ok(value)
    }
}

fn single(tokens: &mut VecDeque<String>) -> Result<i64> {
    let token = tokens.pop_front().ok_or("a condition ends early")?;
    match token.as_str() {
        "!" => Ok((single(tokens)? == 0) as i64),
        "(" => {
            let value = any(tokens)?;
            next_is(tokens, ")")
                .then_some(value)
                .ok_or("a condition without `)`".to_owned())
        }
        name if is_name(name) => Ok(0),
        number => number
            .parse()
            .map_err(|_| format!("not a number: {number}")),
    }
}

fn declarations(code: Vec<String>) -> Result<Vec<Declaration>> {
    let mut declarations = Vec::new();
    let mut text: Vec<String> = Vec::new();
    let mut depth = 0;
    let mut is_function = false;
    for token in code {
        let mut ends = false;
        match token.as_str() {
            "(" | "[" => depth += 1,
            "{" => {
                if depth == 0 {
                    is_function = text.last().is_some_and(|last| last == ")");
                }
                depth += 1;
            }
            ")" | "]" => depth -= 1,
            "}" => {
                depth -= 1;
                ends = depth == 0 && is_function;
            }
            ";" => ends = depth == 0,
            _ => {}
        }
        text.push(token);
        if ends {
            let names = names(&text, std::mem::take(&mut is_function));
            declarations.push(Declaration {
                names,
                text: std::mem::take(&mut text),
            });
        }
    }
    if text.is_empty() {
        Ok(declarations)
    } else {
        Err(format!("a declaration does not end: {}", text.join(" ")))
    }
}

fn names(text: &[String], is_function: bool) -> Vec<String> {
    let mut start = 0;
    if text[0] == "layout" {
        start = text
            .iter()
            .position(|token| token == ")")
            .map_or(0, |end| end + 1);
    }
    let text = &text[start..];
    let first = text[0].as_str();
    if matches!(first, "precision" | "invariant") {
        return Vec::new();
    }
    if first == "struct" {
        return vec![text[1].clone()];
    }
    let position = |wanted: &str| text.iter().position(|token| token == wanted);
    let value = position("=").unwrap_or(text.len());
    if let Some(bracket) = position("(").filter(|bracket| is_function || *bracket < value) {
        return vec![text[bracket - 1].clone()];
    }
    if position("{").is_some_and(|block| block < value) {
        // The members of a block have names of their own.
        return Vec::new();
    }
    // Names stand before these. If a type or a value does too, more than needed is kept.
    let mut depth = 0;
    let mut names = Vec::new();
    for pair in text.windows(2) {
        match pair[0].as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        if depth == 0 && is_name(&pair[0]) && matches!(pair[1].as_str(), "=" | "," | ";" | "[") {
            names.push(pair[0].clone());
        }
    }
    names
}

/// Which ones `main` uses, or something that it uses.
fn needed(declarations: &[Declaration]) -> Result<Vec<bool>> {
    let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut open = Vec::new();
    for (index, declaration) in declarations.iter().enumerate() {
        if declaration.names.is_empty() {
            open.push(index);
        }
        for name in &declaration.names {
            by_name.entry(name).or_default().push(index);
        }
    }
    open.extend(by_name.get("main").ok_or("there is no main")?);
    let mut needed = vec![false; declarations.len()];
    let mut seen = HashSet::new();
    while let Some(index) = open.pop() {
        if std::mem::replace(&mut needed[index], true) {
            continue;
        }
        for token in &declarations[index].text {
            if seen.insert(token.as_str()) {
                open.extend(by_name.get(token.as_str()).into_iter().flatten());
            }
        }
    }
    Ok(needed)
}

fn write(text: &[String], output: &mut String) {
    let mut brackets = 0;
    for token in text {
        let first = token.chars().next().unwrap();
        let last = output.chars().next_back().unwrap_or('\n');
        let is_operator = |c: char| "+-*/%&|^<>=!".contains(c);
        // As in `1.` and `.5`.
        let is_number = |a: char, b: char| a == '.' && b.is_ascii_digit();
        if (is_word(last) && is_word(first))
            || (is_operator(last) && is_operator(first))
            || is_number(last, first)
            || is_number(first, last)
        {
            output.push(' ');
        }
        *output += token;
        match token.as_str() {
            "(" => brackets += 1,
            ")" => brackets -= 1,
            _ => {}
        }
        if brackets == 0 && matches!(token.as_str(), ";" | "{" | "}") {
            output.push('\n');
        }
    }
}
