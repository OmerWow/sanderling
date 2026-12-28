//! What a page can read with `getShaderInfoLog`.

use std::fmt::Write;

/// Longer words of a page are cut in messages.
const LONGEST_TOKEN: usize = 200;
/// Warnings after this many are dropped, so that a page cannot make the log grow without end.
const MOST_WARNINGS: u32 = 100;

/// Why a shader is refused, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// None if it is about the whole shader.
    pub place: Option<Place>,
    /// The part of the shader that is wrong.
    pub token: String,
    pub reason: String,
}

/// The number of the file and the line, both of which `#line` can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub file: i32,
    pub line: i32,
}

pub type Result<T> = std::result::Result<T, Box<Error>>;

/// Makes an error out of what is wrong at a place.
pub fn error<T>(place: Place, token: impl Into<String>, reason: impl Into<String>) -> Result<T> {
    Err(Box::new(Error {
        place: Some(place),
        token: token.into(),
        reason: reason.into(),
    }))
}

/// Makes an error that is about the whole shader.
pub fn whole_error<T>(reason: impl Into<String>) -> Result<T> {
    Err(Box::new(Error {
        place: None,
        token: String::new(),
        reason: reason.into(),
    }))
}

/// The messages in the form that ANGLE gave them, which pages have learned to read: three.js
/// looks for `ERROR: 0:LINE`.
#[derive(Debug, Default)]
pub struct Log {
    pub text: String,
    warnings: u32,
}

impl Log {
    pub fn warn(&mut self, place: Place, token: &str, reason: &str) {
        self.warnings += 1;
        if self.warnings <= MOST_WARNINGS {
            self.write("WARNING", Some(place), token, reason);
        }
    }

    pub fn fail(&mut self, error: &Error) {
        self.write("ERROR", error.place, &error.token, &error.reason);
    }

    fn write(&mut self, kind: &str, place: Option<Place>, token: &str, reason: &str) {
        let token = match token.char_indices().nth(LONGEST_TOKEN) {
            Some((end, _)) => &token[..end],
            None => token,
        };
        // Writing to a string cannot fail.
        let _ = match place {
            Some(Place { file, line }) => {
                writeln!(self.text, "{kind}: {file}:{line}: '{token}' : {reason}")
            }
            None => writeln!(self.text, "{kind}: {reason}"),
        };
    }
}
