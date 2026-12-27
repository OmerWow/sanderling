//! Lexical environments.

use super::object::JsObject;
use crate::{Collect, Erased, Mutation, ScopeLocal, ValueCell};
use crate::{SmallStr, Store, Value};
use alloc::boxed::Box;
use alloc::vec::Vec;

pub type JsEnv<'scope> = ScopeLocal<'scope, Env<'scope>>;

#[derive(Debug, Collect)]
#[collect(no_drop, owns = has_box)]
pub struct Env<'scope> {
    slots: EnvSlots<'scope>,
    pub parent: Option<JsEnv<'scope>>,
    #[collect(require_static)]
    pub shape: Option<ShapeId>,
    pub extension: Option<JsObject<'scope>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeId(pub u32);

const INLINE_SLOTS: usize = 4;
/// The most variables of a context that has them in another object of the heap.
const KEPT_SLOTS: usize = 64;

#[derive(Debug, Collect)]
#[collect(no_drop)]
#[repr(C, u8)]
enum EnvSlots<'scope> {
    Inline { len: u8, cells: [ValueCell<'scope>; INLINE_SLOTS] },
    /// The memory of a leaf of a [`Store`], whose cells come after its first word.
    Kept { cells: ScopeLocal<'scope, Erased>, len: u8 },
    /// As many as there are, after one that is never used: so machine code finds them where it does in the others.
    Boxed(Box<[ValueCell<'scope>]>),
}

impl<'scope> EnvSlots<'scope> {
    fn new(mc: &Mutation<'scope>, n: usize, init: Value<'scope>) -> Self {
        match u8::try_from(n) {
            Ok(len) if n <= INLINE_SLOTS => Self::Inline { len, cells: core::array::from_fn(|i| ValueCell::new(if i < n { init } else { Value::Undefined })) },
            Ok(len) if n <= KEPT_SLOTS => Self::Kept { len, cells: Store::leaf(mc, n, &[init; KEPT_SLOTS][..n]).memory() },
            _ => Self::Boxed((0..=n).map(|_| ValueCell::new(init)).collect()),
        }
    }

    #[inline]
    fn cells(&self) -> &[ValueCell<'scope>] {
        match self {
            Self::Inline { len, cells } => &cells[..usize::from(*len)],
            Self::Kept { len, cells } => Store::leaf_cells(*cells, usize::from(*len)),
            Self::Boxed(b) => &b[1..],
        }
    }
}

#[derive(Debug, Default)]
pub struct ContextShape {
    pub kind: ContextKind,
    pub names: Box<[ContextName]>,
}

#[derive(Debug)]
pub struct ContextName {
    pub name: SmallStr,
    pub constant: bool,
    pub lexical: bool,
    pub parameter: Option<u16>,
    pub function_name: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContextKind {
    #[default]
    Function,
    Block,
    Catch,
    With,
    Script,
    Eval,
    Module,
}

impl ContextShape {
    pub fn slot(&self, name: &str) -> Option<(usize, &ContextName)> {
        self.names.iter().enumerate().find(|(_, n)| *n.name == *name)
    }
}

impl<'scope> Env<'scope> {
    pub(crate) const INLINE_SLOTS: usize = INLINE_SLOTS;
    pub(crate) const SLOTS_OFFSET: usize = core::mem::offset_of!(Env<'static>, slots);
    pub(crate) const PARENT_OFFSET: usize = core::mem::offset_of!(Env<'static>, parent);

    /// Whether there is anything to give back when it goes. Most have none, and one goes with nearly every call.
    fn has_box(&self) -> bool {
        matches!(self.slots, EnvSlots::Boxed(_))
    }

    pub fn context(mc: &Mutation<'scope>, n: usize, init: Value<'scope>, parent: Option<JsEnv<'scope>>, shape: Option<ShapeId>, extension: Option<JsObject<'scope>>) -> Self {
        Self { slots: EnvSlots::new(mc, n, init), parent, shape, extension }
    }

    pub fn len(&self) -> usize {
        self.slots.cells().len()
    }

    /// The other object of the heap that has the variables, if that is so: none in the inner option if they are in the context's own memory.
    pub(crate) fn kept(&self) -> Option<Option<ScopeLocal<'scope, Erased>>> {
        match self.slots {
            EnvSlots::Inline { .. } => Some(None),
            EnvSlots::Kept { cells, .. } => Some(Some(cells)),
            EnvSlots::Boxed(_) => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.cells().is_empty()
    }

    pub fn alloc(self, mc: &Mutation<'scope>) -> JsEnv<'scope> {
        mc.alloc(self)
    }

    #[inline]
    pub fn load(&self, i: usize) -> Value<'scope> {
        self.slots.cells()[i].get()
    }

    /// Where the value of slot `i` is.
    pub fn place(&self, i: usize) -> *const () {
        core::ptr::from_ref(&self.slots.cells()[i]).cast()
    }

    pub fn values(&self) -> Vec<Value<'scope>> {
        self.slots.cells().iter().map(ValueCell::get).collect()
    }

    #[inline]
    pub fn set(env: JsEnv<'scope>, mc: &Mutation<'scope>, i: usize, v: Value<'scope>) {
        env.get().slots.cells()[i].set(mc, v);
    }
}
