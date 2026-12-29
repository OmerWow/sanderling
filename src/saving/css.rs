//! Finds the addresses in CSS, so that what is there can be put in their place.

use std::collections::HashSet;

use url::Url;

/// How deep style sheets can import each other.
const DEEPEST: usize = 8;

/// Where the files are that CSS asks for.
pub trait Files {
    /// The text of a style sheet and its address after redirects. None if it is not there.
    fn sheet(&mut self, url: &Url) -> Option<(String, Url)>;
    /// The address to use for a file, which is empty if it is not there.
    fn file(&mut self, url: &Url) -> String;
}

/// Returns the CSS with everything in it that it asks for. `letters` are those of the page: fonts
/// come in many parts for different ones, and only those that it needs are taken.
pub fn put_together(
    css: &str,
    base: &Url,
    letters: &HashSet<char>,
    files: &mut dyn Files,
) -> String {
    let mut writer = Writer {
        letters,
        files,
        around: Vec::new(),
    };
    writer.sheet(css, base)
}

struct Writer<'a> {
    letters: &'a HashSet<char>,
    files: &'a mut dyn Files,
    /// The sheets that this one is imported from.
    around: Vec<Url>,
}

impl Writer<'_> {
    fn sheet(&mut self, css: &str, base: &Url) -> String {
        let mut out = String::with_capacity(css.len());
        let mut rest = css.trim_start_matches('\u{feff}');
        // Sheets are imported before anything else.
        let mut is_start = true;
        // Within the block of a font, once it has the smallest kind of file.
        let mut has_small_font = false;
        while let Some(first) = rest.chars().next() {
            let mut length = first.len_utf8();
            let is_after_name = out.chars().next_back().is_some_and(is_name);
            match first {
                '/' if rest.starts_with("/*") => {
                    length = rest[2..].find("*/").map_or(rest.len(), |end| end + 4);
                    rest = &rest[length..];
                    // What was apart stays apart.
                    out.push(' ');
                    continue;
                }
                '"' | '\'' => length = string_end(rest),
                '\\' => length += rest[1..].chars().next().map_or(0, char::len_utf8),
                '@' if starts_with(rest, "@charset") => {
                    rest = &rest[statement_end(rest)..];
                    continue;
                }
                '@' if starts_with(rest, "@import") => {
                    let end = statement_end(rest);
                    if is_start {
                        out.push_str(&self.import(&rest["@import".len()..end], base));
                    }
                    rest = &rest[end..];
                    continue;
                }
                // Its addresses are only names.
                '@' if starts_with(rest, "@namespace") => length = statement_end(rest),
                '@' if starts_with(rest, "@layer") => {
                    let end = statement_end(rest);
                    is_start &= !rest[..end].contains('{');
                    if is_start {
                        length = end;
                    }
                }
                '@' if starts_with(rest, "@font-face") => {
                    is_start = false;
                    has_small_font = false;
                    let end = rest.find('}').map_or(rest.len(), |end| end + 1);
                    if !is_needed(&rest[..end], self.letters) {
                        rest = &rest[end..];
                        continue;
                    }
                }
                'u' | 'U' if !is_after_name && starts_with(rest, "url(") => {
                    is_start = false;
                    if let Some((address, end)) = url_function(rest) {
                        out.push_str(&self.address(&address, base, &mut has_small_font));
                        rest = &rest[end..];
                        continue;
                    }
                }
                '}' => has_small_font = false,
                _ if first.is_whitespace() || first == ';' => {}
                _ => is_start = false,
            }
            out.push_str(&rest[..length]);
            rest = &rest[length..];
        }
        out
    }

    fn address(&mut self, address: &str, base: &Url, has_small_font: &mut bool) -> String {
        if address.is_empty() || address.starts_with('#') || starts_with(address, "data:") {
            return format!("url({})", quoted(address));
        }
        let Ok(url) = base.join(address) else {
            return "url(\"\")".into();
        };
        let path = url.path().to_ascii_lowercase();
        let is_old_font = [".eot", ".woff", ".ttf", ".otf"]
            .iter()
            .any(|ending| path.ends_with(ending));
        // The first one that is known is used, so one is enough.
        let address = if path.ends_with(".eot") || (is_old_font && *has_small_font) {
            String::new()
        } else {
            self.files.file(&url)
        };
        *has_small_font |= path.ends_with(".woff2") && !address.is_empty();
        match address.is_empty() {
            // Nothing that is asked for again when the file is opened.
            true => "url(\"data:,\")".into(),
            false => format!("url({})", quoted(&address)),
        }
    }

    /// `rule` is what comes after `@import`.
    fn import(&mut self, rule: &str, base: &Url) -> String {
        let rule = rule.trim_start();
        let found = match rule.chars().next() {
            Some('"' | '\'') => {
                let end = string_end(rule);
                Some((unquoted(&rule[..end]), end))
            }
            _ if starts_with(rule, "url(") => url_function(rule),
            _ => None,
        };
        let Some((address, end)) = found else {
            return String::new();
        };
        let Ok(url) = base.join(&address) else {
            return String::new();
        };
        if self.around.len() >= DEEPEST || self.around.contains(&url) {
            return String::new();
        }
        let Some((css, base)) = self.files.sheet(&url) else {
            return String::new();
        };
        self.around.push(url);
        let mut css = self.sheet(&css, &base);
        self.around.pop();

        let mut conditions = rule[end..].trim_end_matches(';').trim();
        let mut layer = None;
        if starts_with(conditions, "layer(") {
            let end = parenthesis_end(conditions);
            layer = Some(conditions["layer(".len()..end].trim_end_matches(')').trim());
            conditions = conditions[end..].trim();
        } else if starts_with(conditions, "layer")
            && !conditions["layer".len()..].starts_with(is_name)
        {
            layer = Some("");
            conditions = conditions["layer".len()..].trim();
        }
        let mut supports = None;
        if starts_with(conditions, "supports(") {
            let end = parenthesis_end(conditions);
            supports = Some(&conditions["supports".len()..end]);
            conditions = conditions[end..].trim();
        }
        // The first is the innermost.
        if let Some(layer) = layer {
            css = format!("@layer {layer} {{\n{css}\n}}");
        }
        if !conditions.is_empty() {
            css = format!("@media {conditions} {{\n{css}\n}}");
        }
        if let Some(supports) = supports {
            css = format!("@supports {supports} {{\n{css}\n}}");
        }
        css.push('\n');
        css
    }
}

/// Without regard to upper and lower case.
fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|text| text.eq_ignore_ascii_case(start))
}

fn is_name(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '-' | '_') || !letter.is_ascii()
}

/// Where the string ends that the text starts with, after its quote.
fn string_end(text: &str) -> usize {
    let quote = text.chars().next().unwrap_or('"');
    let mut is_escaped = false;
    for (index, letter) in text.char_indices().skip(1) {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            // A mistake, which ends it too.
            '\n' => return index,
            _ if letter == quote => return index + letter.len_utf8(),
            _ => {}
        }
    }
    text.len()
}

/// Where the rule ends that the text starts with, after its semicolon. One with a block ends there.
fn statement_end(text: &str) -> usize {
    let mut index = 0;
    let mut depth = 0;
    while let Some(letter) = text[index..].chars().next() {
        match letter {
            '"' | '\'' => {
                index += string_end(&text[index..]);
                continue;
            }
            '(' => {
                // An address can have a semicolon in it.
                let start = &text[..index + 1];
                let is_url = start.len() >= 4 && starts_with(start.get(index - 3..).unwrap_or(""), "url(");
                if is_url && let Some((_, end)) = url_function(&text[index - 3..]) {
                    index = index - 3 + end;
                    continue;
                }
                depth += 1;
            }
            ')' => depth -= 1,
            ';' if depth <= 0 => return index + 1,
            '{' if depth <= 0 => return index + 1,
            _ => {}
        }
        index += letter.len_utf8();
    }
    text.len()
}

/// Where the first pair of parentheses ends.
fn parenthesis_end(text: &str) -> usize {
    let mut depth = 0;
    for (index, letter) in text.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' if depth == 1 => return index + 1,
            ')' => depth -= 1,
            _ => {}
        }
    }
    text.len()
}

/// The address in the `url(` that the text starts with, and where that ends.
fn url_function(text: &str) -> Option<(String, usize)> {
    let start = "url(".len();
    let inner = text[start..].trim_start();
    let start = text.len() - inner.len();
    if inner.starts_with(['"', '\'']) {
        let end = string_end(inner);
        let after = &inner[end..];
        let close = after.find(')')?;
        // Anything in between is a modifier, which nobody has yet.
        return Some((unquoted(&inner[..end]), start + end + close + 1));
    }
    let mut is_escaped = false;
    for (index, letter) in inner.char_indices() {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            ')' => return Some((unescaped(inner[..index].trim()), start + index + 1)),
            _ => {}
        }
    }
    None
}

fn unquoted(text: &str) -> String {
    let Some(quote) = text.chars().next() else {
        return String::new();
    };
    let inner = &text[1..];
    unescaped(inner.strip_suffix(quote).unwrap_or(inner))
}

fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        let mut number = String::new();
        while number.len() < 6
            && let Some(digit) = letters.next_if(char::is_ascii_hexdigit)
        {
            number.push(digit);
        }
        if number.is_empty() {
            out.extend(letters.next().filter(|letter| *letter != '\n'));
        } else {
            letters.next_if(|letter| letter.is_whitespace());
            let code = u32::from_str_radix(&number, 16).ok();
            out.push(code.and_then(char::from_u32).unwrap_or('\u{fffd}'));
        }
    }
    out
}

fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' | '\\' => out.extend(['\\', letter]),
            '\n' => out.push_str("\\a "),
            _ => out.push(letter),
        }
    }
    out.push('"');
    out
}

/// Whether the page has letters that a font is for. `rule` is all of an `@font-face`.
fn is_needed(rule: &str, letters: &HashSet<char>) -> bool {
    const NAME: &str = "unicode-range";
    let Some(start) = rule.to_ascii_lowercase().find(NAME) else {
        return true;
    };
    let ranges = rule[start + NAME.len()..].trim_start().trim_start_matches(':');
    let ranges = ranges.split([';', '}']).next().unwrap_or_default();
    let ranges: Option<Vec<_>> = ranges.split(',').map(|range| range_of(range.trim())).collect();
    ranges.is_none_or(|ranges| {
        letters
            .iter()
            .any(|letter| ranges.iter().any(|(from, to)| (*from..=*to).contains(&u32::from(*letter))))
    })
}

/// Such as `U+0-7F` and `U+4??`.
fn range_of(text: &str) -> Option<(u32, u32)> {
    let text = text.strip_prefix(['U', 'u'])?.strip_prefix('+')?;
    let (from, to) = match text.split_once('-') {
        Some((from, to)) => (from.to_owned(), to.to_owned()),
        None => (text.replace('?', "0"), text.replace('?', "F")),
    };
    let number = |text: &str| u32::from_str_radix(text, 16).ok();
    Some((number(&from)?, number(&to)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Known;

    impl Files for Known {
        fn sheet(&mut self, url: &Url) -> Option<(String, Url)> {
            let css = match url.path() {
                "/css/more.css" => "b { background: url(b.png) }",
                "/css/round.css" => "@import 'round.css'; @import \"/other/deep.css\"; i {}",
                "/other/deep.css" => "u { background: URL( 'c.png' ) }",
                _ => return None,
            };
            Some((css.into(), url.clone()))
        }

        fn file(&mut self, url: &Url) -> String {
            match url.path().contains("missing") {
                true => String::new(),
                false => format!("[{}]", url.path()),
            }
        }
    }

    fn written(css: &str) -> String {
        let base = Url::parse("https://a.example/css/main.css").unwrap();
        let letters = "abc é".chars().collect();
        put_together(css, &base, &letters, &mut Known)
    }

    #[test]
    fn addresses() {
        for (css, expected) in [
            ("a { background: url(a.png) }", r#"a { background: url("[/css/a.png]") }"#),
            ("a{b:url( \"/x y.png\" )}", r#"a{b:url("[/x%20y.png]")}"#),
            (r"a{b:url(a\)b.png)}", r#"a{b:url("[/css/a)b.png]")}"#),
            (r"a{b:url('\61 .png')}", r#"a{b:url("[/css/a.png]")}"#),
            ("a{b:url(missing.png)}", r#"a{b:url("data:,")}"#),
            ("a{b:url(data:image/png;base64,AA==)}", r#"a{b:url("data:image/png;base64,AA==")}"#),
            ("a{b:url(#c)}", r##"a{b:url("#c")}"##),
            ("a{b:my-url(c)}", "a{b:my-url(c)}"),
            ("a{content:'url(c)'}", "a{content:'url(c)'}"),
            ("a{b:/* url(c) */c}", "a{b: c}"),
            ("@namespace url(http://b.example/);", "@namespace url(http://b.example/);"),
            ("a{b:url(c", "a{b:url(c"),
            ("a{b:'c", "a{b:'c"),
            ("é{b:url(é)}\\", "é{b:url(\"[/css/%C3%A9]\")}\\"),
        ] {
            assert_eq!(written(css), expected, "{css}");
        }
    }

    #[test]
    fn imports() {
        let more = r#"b { background: url("[/css/b.png]") }"#;
        for (css, expected) in [
            ("@import 'more.css';", format!("{more}\n")),
            ("@charset \"utf-8\";@import url(more.css) print;", format!("@media print {{\n{more}\n}}\n")),
            (
                "@layer a, b; @import url(\"more.css\") layer(a) supports(display: grid) (width > 1px);",
                format!("@layer a, b; @supports (display: grid) {{\n@media (width > 1px) {{\n@layer a {{\n{more}\n}}\n}}\n}}\n"),
            ),
            ("@import 'none.css';a{}", "a{}".into()),
            // Too late, and others leave it out too.
            ("a{} @import 'more.css';", "a{} ".into()),
            ("@import 'round.css';", "  u { background: url(\"[/other/c.png]\") }\n i {}\n".into()),
        ] {
            assert_eq!(written(css).trim_start(), expected.trim_start(), "{css}");
        }
    }

    #[test]
    fn fonts() {
        let latin = "@font-face{src:url(a.woff2);unicode-range:U+0000-00FF, U+0131}";
        assert!(written(latin).contains("[/css/a.woff2]"));
        assert_eq!(written("@font-face{src:url(a.woff2);unicode-range:U+0460-052F}b{}"), "b{}");
        assert_eq!(range_of("U+4??"), Some((0x400, 0x4ff)));
        assert_eq!(range_of("U+26"), Some((0x26, 0x26)));
        let many = "@font-face{src:url(a.eot);src:url(a.woff2),url(a.woff)}@font-face{src:url(b.ttf)}";
        assert_eq!(
            written(many),
            "@font-face{src:url(\"data:,\");src:url(\"[/css/a.woff2]\"),url(\"data:,\")}@font-face{src:url(\"[/css/b.ttf]\")}"
        );
    }
}
