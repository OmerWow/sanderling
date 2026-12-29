//! Coroutines, promise reactions and jobs.

use super::env::JsEnv;
use super::object::JsObject;
use crate::Value;
use crate::{Collect, ScopeLocal};
use alloc::boxed::Box;
use alloc::vec::Vec;

#[derive(Debug, Collect)]
#[collect(no_drop)]
pub struct Suspended<'scope> {
    pub closure: Value<'scope>,
    pub params: Vec<Value<'scope>>,
    pub regs: Vec<Value<'scope>>,
    pub context: Option<JsEnv<'scope>>,
    pub continuation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Collect)]
#[collect(require_static)]
pub enum CoroutineState {
    Suspended,
    Running,
    Completed,
}

#[derive(Debug, Collect)]
#[collect(no_drop)]
pub struct Coroutine<'scope> {
    pub state: CoroutineState,
    pub frame: Suspended<'scope>,
    pub mode: crate::Resume,
    pub input: Value<'scope>,
    pub waiting: Waiting<'scope>,
    pub settlement: Settlement<'scope>,
    /// Who resumes a generator for its next value only and has no use for a result object says so here, see [`Plainly`].
    pub plainly: Plainly,
    pub promise: Option<JsObject<'scope>>,
    pub requests: Option<alloc::collections::VecDeque<Request<'scope>>>,
}

impl<'scope> Coroutine<'scope> {
    pub fn new(closure: Value<'scope>, promise: Option<JsObject<'scope>>, async_generator: bool) -> Self {
        Self {
            state: CoroutineState::Running,
            frame: Suspended { closure, params: Vec::new(), regs: Vec::new(), context: None, continuation: 0 },
            mode: crate::Resume::Next,
            input: Value::Undefined,
            waiting: Waiting::Nothing,
            settlement: Settlement::Nothing,
            plainly: Plainly::No,
            promise,
            requests: async_generator.then(alloc::collections::VecDeque::new),
        }
    }
}

/// Whether a generator gives its values without an object around them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Collect)]
#[collect(no_drop)]
pub enum Plainly {
    #[default]
    No,
    /// It may, where the object would be its own. What `yield*` passes on is another's.
    Asked,
    /// It did.
    Given,
}

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub enum Waiting<'scope> {
    Nothing,
    Await(Value<'scope>),
    Yield(Value<'scope>),
    Return,
    Rethrow,
}

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub enum Settlement<'scope> {
    Nothing,
    Resolved(Value<'scope>),
    Rejected(Value<'scope>),
}

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub struct Request<'scope> {
    pub mode: crate::Resume,
    pub value: Value<'scope>,
    pub promise: JsObject<'scope>,
}

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub enum Settled<'scope> {
    Pending,
    Fulfilled(Value<'scope>),
    Rejected(Value<'scope>),
}

/// What waits for a promise. Most have one that does, and an async function that waits needs no memory for it.
#[derive(Debug, Default, Collect)]
#[collect(no_drop)]
pub enum Waiters<'scope> {
    #[default]
    Nobody,
    /// Nobody yet: the promise is that of this async function, which has not waited so far, and nobody else has seen it.
    Starts(Value<'scope>),
    /// [`Reaction::Await`]
    Await(JsObject<'scope>),
    One(Box<Reaction<'scope>>),
    #[expect(clippy::box_collection, reason = "boxed to be a single pointer (a Vec itself is three words)")]
    Many(Box<Vec<Reaction<'scope>>>),
}

impl<'scope> Waiters<'scope> {
    pub(crate) fn push(&mut self, next: Reaction<'scope>) {
        *self = match core::mem::take(self) {
            Self::Nobody | Self::Starts(_) => match next {
                Reaction::Await { coroutine } => Self::Await(coroutine),
                next => Self::One(Box::new(next)),
            },
            Self::Await(coroutine) => Self::Many(Box::new(alloc::vec![Reaction::Await { coroutine }, next])),
            Self::One(first) => Self::Many(Box::new(alloc::vec![*first, next])),
            Self::Many(mut all) => {
                all.push(next);
                Self::Many(all)
            }
        }
    }

    pub(crate) fn each(self, mut f: impl FnMut(Reaction<'scope>)) {
        match self {
            Self::Nobody | Self::Starts(_) => {}
            Self::Await(coroutine) => f(Reaction::Await { coroutine }),
            Self::One(one) => f(*one),
            Self::Many(all) => all.into_iter().for_each(f),
        }
    }

    /// Whether there is anything to give back when it goes.
    pub(crate) fn has_memory(&self) -> bool {
        matches!(self, Self::One(_) | Self::Many(_))
    }
}

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub enum Reaction<'scope> {
    Then {
        on_fulfilled: Value<'scope>,
        on_rejected: Value<'scope>,
        capability: Option<Capability<'scope>>,
    },
    Await {
        coroutine: JsObject<'scope>,
    },
    Host {
        hook: HostHook<'scope>,
    },
    /// The body of module `module` is an async function: goes on with the modules that wait for it.
    Module {
        module: u32,
        /// An object of the realm that the module is in.
        home: JsObject<'scope>,
    },
}

pub struct HostReaction(pub Box<HostReactionFn>);

pub type HostReactionFn = dyn for<'g, 'x> FnOnce(&mut crate::Scope<'g, 'x>, Value<'g>, bool) -> Result<(), crate::Error> + Send + Sync;

impl HostReaction {
    pub fn new(f: impl for<'g, 'x> FnOnce(&mut crate::Scope<'g, 'x>, Value<'g>, bool) -> Result<(), crate::Error> + Send + Sync + 'static) -> Self {
        Self(Box::new(f))
    }
}

impl core::fmt::Debug for HostReaction {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("HostReaction")
    }
}

pub type HostHook<'scope> = ScopeLocal<'scope, crate::Static<j8lockfree::AtomicRefCell<Option<HostReaction>>>>;

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub struct Capability<'scope> {
    pub promise: Value<'scope>,
    /// Both functions are undefined for a [plain](Self::is_plain) one.
    pub resolve: Value<'scope>,
    pub reject: Value<'scope>,
}

impl<'scope> Capability<'scope> {
    /// For a promise of the engine that is settled where no script gets the functions for it, and once at most: it goes without them.
    pub fn plain(promise: JsObject<'scope>) -> Self {
        Self { promise: promise.into(), resolve: Value::Undefined, reject: Value::Undefined }
    }

    pub fn is_plain(&self) -> bool {
        self.resolve == Value::Undefined
    }
}

#[derive(Clone, Copy, Debug, Collect)]
#[collect(no_drop)]
pub enum Job<'scope> {
    Reaction {
        reaction: Reaction<'scope>,
        value: Value<'scope>,
        rejected: bool,
    },
    Thenable {
        promise: JsObject<'scope>,
        thenable: Value<'scope>,
        then: Value<'scope>,
    },
    Import {
        #[collect(require_static)]
        module: u32,
        promise: JsObject<'scope>,
        #[collect(require_static)]
        deferred: bool,
    },
    Cleanup {
        registry: JsObject<'scope>,
        held: Value<'scope>,
    },
}
