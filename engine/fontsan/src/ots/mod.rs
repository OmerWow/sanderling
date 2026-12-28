//! The checks of the OpenType Sanitizer (<https://github.com/khaledhosny/ots>), in Rust.
//!
//! A table is read completely before any of it is used. What a table says about another one is
//! checked against that one, and most tables are written again from what was read, so that the
//! programs that draw fonts, among them those of Windows and macOS, only see valid ones.

mod cff;
mod charstring;
mod cmap;
mod colr;
mod container;
mod cpal;
mod device;
mod facts;
mod gdef;
mod glyf;
mod gpos;
mod gsub;
mod kern;
mod layout;
mod math;
mod metrics;
mod name;
mod post;
mod reader;
mod stat;
#[cfg(test)]
mod tests;
mod variable;
mod variations;
mod writer;

pub(crate) use container::process;
use facts::Facts;
use reader::{Reader, Refused, Work};

/// What a table that is not valid means for the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    /// The font cannot be used.
    Font,
    /// The font can be used without this table.
    Table,
    /// The font can be used, but not as a variable one.
    Variations,
}

impl From<Refused> for Failure {
    fn from(_: Refused) -> Self {
        Self::Font
    }
}

/// Whether all four letters of a tag can be printed.
fn is_printable(tag: u32) -> bool {
    tag.to_be_bytes().iter().all(|byte| (32..=126).contains(byte))
}

/// The largest `x` with 2 to the power of `x` not above `count`, which must not be zero.
fn log2(count: u16) -> u16 {
    count.ilog2() as u16
}
