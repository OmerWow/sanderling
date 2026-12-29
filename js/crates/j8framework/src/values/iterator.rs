//! The state of built-in iterators and iterator helpers.

use super::primitive::JsString;
use crate::Collect;
use crate::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Collect)]
#[collect(require_static)]
pub enum IterKind {
    Values,
    Keys,
    Entries,
}

#[derive(Debug, Collect)]
#[collect(no_drop)]
pub enum IteratorState<'scope> {
    Array { target: Option<Value<'scope>>, index: usize, kind: IterKind },
    String { s: JsString<'scope>, pos: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Collect)]
#[collect(require_static)]
pub enum HelperKind {
    Map,
    Filter,
    Take,
    Drop,
    FlatMap,
    /// `f` is the list of what is still to come: each time a method and the object it is called on.
    Concat,
    /// `f` is the list of the values that wait, `remaining` the size.
    Chunks,
    Windows {
        partial: bool,
    },
    /// `f` is a list with four values for each iterator: itself (null once it ended), its `next`, what stands for it after its end and its name in the results.
    Zip {
        mode: ZipMode,
        keyed: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Collect)]
#[collect(require_static)]
pub enum ZipMode {
    Shortest,
    Longest,
    Strict,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Collect)]
#[collect(require_static)]
pub enum HelperState {
    Start,
    Suspended,
    Running,
    Done,
}

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub struct IteratorHelper<'scope> {
    pub kind: HelperKind,
    pub state: HelperState,
    pub underlying: crate::IterRecord<'scope>,
    pub f: Value<'scope>,
    pub remaining: f64,
    pub counter: f64,
    pub inner: Option<crate::IterRecord<'scope>>,
}
