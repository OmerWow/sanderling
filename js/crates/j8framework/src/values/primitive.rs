//! Heap primitives and regular expressions.

use crate::{Collect, ScopeLocal};
use alloc::boxed::Box;

pub type JsString<'scope> = ScopeLocal<'scope, crate::JsStr<'scope>>;

#[derive(Debug, Collect)]
#[collect(require_static)]
pub struct SymbolData {
    pub description: Option<Box<str>>,
    /// It is the name of a private field, method or accessor: the description is [`Self::label`] with something behind it then that no other text has, so that
    /// the field can be among the properties of an object. No script gets to see that.
    pub private: bool,
}

impl SymbolData {
    /// What stands between the name in the source and what makes it like no other.
    pub(crate) const APART: char = '\0';

    /// The description for scripts.
    pub fn label(&self) -> Option<&str> {
        let text = self.description.as_deref()?;
        if self.private { text.split(Self::APART).next() } else { Some(text) }
    }
}

pub type JsSymbol<'scope> = ScopeLocal<'scope, SymbolData>;

/// A BigInt and what the heap counts for its digits.
#[derive(Debug, Collect)]
#[collect(require_static)]
pub struct BigIntData(pub num_bigint::BigInt, #[expect(dead_code, reason = "held for what dropping it gives back")] pub(crate) Option<crate::ExternalCharge>);

pub type JsBigInt<'scope> = ScopeLocal<'scope, BigIntData>;

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub struct RegExpData<'scope> {
    pub source: JsString<'scope>,
    pub flags: JsString<'scope>,
    pub compiled: ScopeLocal<'scope, crate::Static<Box<dyn core::any::Any + Send + Sync>>>,
    pub legacy: bool,
}
