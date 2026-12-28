// Copyright 2015 The Servo Project Developers.
//
// Use of this source code is governed by a BSD-style license
// that can be found in the LICENSE file.
//! fontsan - a sanitizer for untrusted font files.
//!
//! It does what the [OpenType Sanitizer](https://github.com/khaledhosny/ots) does. The published
//! crate builds that from C++, and this one is written in Rust.

#![forbid(unsafe_code)]

use std::{convert, fmt, io};

mod ots;

/// Errors that can occur when sanitising a font.
#[derive(Debug)]
pub enum Error {
    /// The font data is invalid and cannot safely be sanitised.
    InvalidFont,

    /// An error occurred while writing the sanitised output.
    IoError(io::Error),
}

impl fmt::Display for Error {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        <Self as fmt::Debug>::fmt(self, f)
    }
}

impl convert::From<io::Error> for Error {
    #[inline]
    fn from(e: io::Error) -> Error {
        Error::IoError(e)
    }
}

/// Sanitise a font file, writing the result to `output`.
#[inline]
pub fn process_and_write<W>(output: &mut W, font_data: &[u8]) -> Result<(), Error>
where
    W: io::Write,
{
    output.write_all(&process(font_data)?)?;
    Ok(())
}

/// Sanitise a font file, keeping the result in memory.
#[inline]
pub fn process(font_data: &[u8]) -> Result<Vec<u8>, Error> {
    ots::process(font_data).map_err(|_| Error::InvalidFont)
}
