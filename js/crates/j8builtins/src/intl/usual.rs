use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::RefCell;

use j8framework::{Error, Scope, Value};

use crate::Args;

/// How many of each kind are kept.
const KEPT: usize = 4;

/// The last formatters that were made, each behind all that it depends on. To make one takes far longer than to use it, and programs make the
/// same few again and again. A formatter never changes, so that several objects can share one.
pub(crate) struct Recent<K, F>(RefCell<Vec<(K, Arc<F>)>>);

impl<K: PartialEq, F> Recent<K, F> {
    pub(crate) const fn new() -> Self {
        Self(RefCell::new(Vec::new()))
    }

    pub(crate) fn find(&self, key: &K) -> Option<Arc<F>> {
        self.0.borrow().iter().find(|(of, _)| of == key).map(|(_, f)| Arc::clone(f))
    }

    pub(crate) fn keep(&self, key: K, f: Arc<F>) {
        let mut kept = self.0.borrow_mut();
        if kept.len() == KEPT {
            kept.remove(0);
        }
        kept.push((key, f));
    }
}

/// What a formatter without options depends on.
#[derive(Clone, PartialEq)]
struct Asked<K> {
    /// The language that the script names, if any.
    locale: Option<String>,
    host: Option<String>,
    zone: Option<String>,
    kind: K,
}

/// The formatters that were made last without options, by `toLocaleString` and its like or by a constructor. Tables ask for one for each cell.
pub(crate) struct Usual<K, F>(Recent<Asked<K>, F>);

impl<K: PartialEq, F> Usual<K, F> {
    pub(crate) const fn new() -> Self {
        Self(Recent::new())
    }

    /// The formatter for the arguments `args`, made with `make` unless it is there. Nothing that a script could notice is left out: without
    /// options, and with a language that is text or missing, no code of a script runs.
    pub(crate) fn get<'scope, 'p>(&self, a: &mut Scope<'scope, 'p>, kind: K, args: &[Value<'scope>], make: impl FnOnce(&mut Scope<'scope, 'p>) -> Result<Arc<F>, Error>) -> Result<Arc<F>, Error> {
        let locale = args.at(0);
        let named = locale.as_string();
        if args.at(1) != Value::Undefined || (named.is_none() && locale != Value::Undefined) {
            return make(a);
        }
        let asked = Asked { locale: named.map(|name| String::from(name.as_str())), host: a.platform.locale(), zone: a.platform.time_zone(), kind };
        if let Some(found) = self.0.find(&asked) {
            return Ok(found);
        }
        let made = make(a)?;
        self.0.keep(asked, Arc::clone(&made));
        Ok(made)
    }
}
