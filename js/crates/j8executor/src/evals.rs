//! The scripts that `eval` and `Function` made last, for a page that makes the same ones from the same text again: templates do.

use j8framework::{CodeKind, FuncId, Scope};

use crate::Executor;

/// What a script is found by, all but its text. Addresses are good until the next collection, and so is what is kept.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    /// See [`j8framework::Mutation::generation`].
    generation: u64,
    /// The global object of the realm: what the code keeps about objects is for one realm.
    global: usize,
    /// The script that asked. An embedder may want to know it.
    by: Option<u32>,
    hidden: bool,
    function: bool,
}

#[derive(Default)]
pub(crate) struct Evals {
    kept: Vec<(Key, alloc::boxed::Box<str>, FuncId)>,
    /// Which one goes next once there are [`Self::MOST`].
    next: usize,
}

impl Evals {
    const MOST: usize = 32;
    /// Longer texts are not kept.
    const LONGEST: usize = 1 << 14;
}

impl Executor<'_> {
    /// Where to keep the script with this text, if it may run a second time. One with a tagged template may not: each evaluation of the text has a template
    /// object of its own.
    fn eval_key<'scope>(&self, a: &Scope<'scope, '_>, src: &str, kind: CodeKind, hidden: bool) -> Option<Key> {
        let plain = matches!(kind, CodeKind::Eval | CodeKind::Function) && src.len() <= Evals::LONGEST && !src.contains('`') && self.debug.is_none() && !a.profiler.is_enabled();
        plain.then(|| Key { generation: a.mc.generation(), global: a.context.global.as_ptr().expose_provenance(), by: self.running_script(), hidden, function: kind == CodeKind::Function })
    }

    /// The script that this text was compiled to since the last collection, for the same realm and caller.
    pub(crate) fn known_eval<'scope>(&self, a: &Scope<'scope, '_>, src: &str, kind: CodeKind, hidden: bool) -> Option<FuncId> {
        let key = self.eval_key(a, src, kind, hidden)?;
        let evals = self.evals.borrow();
        let main = evals.kept.iter().find(|(k, text, _)| *k == key && **text == *src).map(|&(_, _, main)| main)?;
        self.live_function(main).map(|_| main)
    }

    pub(crate) fn keep_eval<'scope>(&self, a: &Scope<'scope, '_>, src: &str, kind: CodeKind, hidden: bool, main: FuncId) {
        let Some(key) = self.eval_key(a, src, kind, hidden) else { return };
        let mut evals = self.evals.borrow_mut();
        if evals.kept.first().is_some_and(|(k, ..)| k.generation != key.generation) {
            evals.kept.clear();
        }
        let new = (key, src.into(), main);
        if evals.kept.len() < Evals::MOST {
            evals.kept.push(new);
        } else {
            let at = evals.next % Evals::MOST;
            evals.kept[at] = new;
            evals.next = at + 1;
        }
    }
}
