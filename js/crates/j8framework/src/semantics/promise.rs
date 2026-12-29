use crate::ValueKind;
use alloc::boxed::Box;

use crate::ScopeLocal;

use crate::{Capability, Coroutine, Error, ErrorKind, HostReaction, Job, JsObject, Key, ObjectData, ObjectKind, Reaction, Request, Resume, Scope, Settled, Slot, Static, Step, Value, Waiters};

impl<'scope> Scope<'scope, '_> {
    pub fn new_promise(&self) -> JsObject<'scope> {
        self.new_promise_of(Waiters::Nobody)
    }

    /// The promise of a call of async function `f`. It is also what the function's code knows as its generator object.
    pub fn new_async_promise(&self, f: Value<'scope>) -> JsObject<'scope> {
        self.new_promise_of(Waiters::Starts(f))
    }

    /// `promise` is that of an async function, which is about to wait: it gets something to keep its place in, if it has none yet.
    pub fn prepare_to_wait(&self, promise: JsObject<'scope>) {
        if promise.on_coroutine(|_| ()).is_some() {
            return;
        }
        if let ObjectKind::Promise { waiters, body, .. } = &mut promise.borrow_mut(self.mc).kind {
            let Waiters::Starts(f) = core::mem::take(waiters) else { unreachable!("an async function that is over") };
            *body = Some(Box::new(Coroutine::new(f, Some(promise), false)));
        }
    }

    /// The async function whose promise this is is over, if it is one.
    pub fn done_waiting(&self, promise: JsObject<'scope>) {
        if let ObjectKind::Promise { body, .. } = &mut promise.borrow_mut(self.mc).kind {
            *body = None;
        }
    }

    fn new_promise_of(&self, waiters: Waiters<'scope>) -> JsObject<'scope> {
        ObjectData { kind: ObjectKind::Promise { state: Settled::Pending, waiters, body: None, handled: false }, proto: Some(self.context.promise_proto), ..ObjectData::default() }.alloc(self.mc)
    }

    pub fn is_promise(v: Value<'scope>) -> bool {
        matches!(v.kind(), ValueKind::Object(o) if matches!(o.borrow().kind, ObjectKind::Promise { .. }))
    }

    pub fn promise_state(v: Value<'scope>) -> Option<Settled<'scope>> {
        match &v.as_object()?.borrow().kind {
            ObjectKind::Promise { state, .. } => Some(*state),
            _ => None,
        }
    }

    pub fn promise_resolvers(&self, promise: JsObject<'scope>) -> (JsObject<'scope>, JsObject<'scope>) {
        let done = self.mc.alloc(core::sync::atomic::AtomicBool::new(false));
        let make = |reject| {
            let f = ObjectData { kind: ObjectKind::Resolver { promise, reject, done }, proto: Some(self.context.function_proto), ..ObjectData::default() }.alloc(self.mc);
            self.context.name_function(self.mc, f, "", Some(1));
            f
        };
        (make(false), make(true))
    }

    pub fn run_resolver(&mut self, f: JsObject<'scope>, value: Value<'scope>) -> Result<Value<'scope>, Error> {
        let ObjectKind::Resolver { promise, reject, done } = f.borrow().kind else { unreachable!("a resolver function") };
        if !done.swap(true, core::sync::atomic::Ordering::AcqRel) {
            if reject {
                self.reject_promise(promise, value);
            } else {
                self.resolve_promise(promise, value)?;
            }
        }
        Ok(Value::Undefined)
    }

    /// Resolves the promise of `cap` with a value or rejects it with a reason, for the only time.
    pub fn settle_capability(&mut self, cap: &Capability<'scope>, outcome: Result<Value<'scope>, Value<'scope>>) -> Result<(), Error> {
        match (cap.promise.as_object().filter(|_| cap.is_plain()), outcome) {
            (Some(p), Ok(v)) => self.resolve_promise(p, v),
            (Some(p), Err(reason)) => {
                self.reject_promise(p, reason);
                Ok(())
            }
            (None, Ok(v)) => self.call(cap.resolve, Value::Undefined, &[v]).map(drop),
            (None, Err(reason)) => self.call(cap.reject, Value::Undefined, &[reason]).map(drop),
        }
    }

    pub fn enqueue_job(&self, job: Job<'scope>) {
        if let Some(job) = self.platform.take_job(self, job) {
            self.context.jobs.get().push(self.mc, job);
        }
    }

    fn settle(&mut self, promise: JsObject<'scope>, value: Value<'scope>, rejected: bool) {
        let (waiters, handled) = {
            let mut d = promise.borrow_mut(self.mc);
            let ObjectKind::Promise { state, waiters, handled, .. } = &mut d.kind else { return };
            if !matches!(state, Settled::Pending) {
                return;
            }
            *state = if rejected { Settled::Rejected(value) } else { Settled::Fulfilled(value) };
            (core::mem::take(waiters), *handled)
        };
        if rejected && !handled && !self.platform.rejection(self, promise, false) {
            self.context.rejections.get().push(self.mc, promise);
        }
        waiters.each(|reaction| self.enqueue_job(Job::Reaction { reaction, value, rejected }));
    }

    pub fn set_promise_handled(&self, promise: JsObject<'scope>, handled: bool) {
        if let ObjectKind::Promise { handled: h, .. } = &mut promise.borrow_mut(self.mc).kind {
            *h = handled;
        }
    }

    pub fn reject_promise(&mut self, promise: JsObject<'scope>, reason: Value<'scope>) {
        self.settle(promise, reason, true);
    }

    pub fn resolve_promise(&mut self, promise: JsObject<'scope>, value: Value<'scope>) -> Result<(), Error> {
        if let Some(o) = value.as_object() {
            if ScopeLocal::ptr_eq(o, promise) {
                let e = self.error(ErrorKind::Type, "Chaining cycle detected for promise");
                self.reject_promise(promise, e.into());
                return Ok(());
            }
            let then = match self.get_named(value, "then") {
                Ok(t) => t,
                Err(Error::Exception) => {
                    let reason = self.take_exception();
                    self.reject_promise(promise, reason);
                    return Ok(());
                }
                Err(e) => return Err(e),
            };
            if self.is_callable(then) {
                self.enqueue_job(Job::Thenable { promise, thenable: value, then });
                return Ok(());
            }
        }
        self.settle(promise, value, false);
        Ok(())
    }

    pub fn perform_then(&mut self, promise: JsObject<'scope>, reaction: Reaction<'scope>) {
        let mut handled_late = false;
        let settled = {
            let mut d = promise.borrow_mut(self.mc);
            let ObjectKind::Promise { state, waiters, handled, .. } = &mut d.kind else { return };
            let late = !core::mem::replace(handled, true) && matches!(state, Settled::Rejected(_));
            if late {
                handled_late = true;
            }
            match *state {
                Settled::Pending => {
                    waiters.push(reaction);
                    None
                }
                Settled::Fulfilled(v) => Some((v, false)),
                Settled::Rejected(v) => Some((v, true)),
            }
        };
        if handled_late {
            self.platform.rejection(self, promise, true);
        }
        if let Some((value, rejected)) = settled {
            self.enqueue_job(Job::Reaction { reaction, value, rejected });
        }
    }

    pub fn on_settled(&mut self, v: Value<'scope>, reaction: HostReaction) -> Result<(), Error> {
        let p = self.promise_resolve(v)?;
        let hook = self.mc.alloc(Static(j8lockfree::AtomicRefCell::new(Some(reaction))));
        self.perform_then(p, Reaction::Host { hook });
        Ok(())
    }

    pub fn promise_resolve(&mut self, v: Value<'scope>) -> Result<JsObject<'scope>, Error> {
        if let Some(o) = v.as_object()
            && Self::is_promise(v)
            && matches!((self.get_named(v, "constructor")?).kind(), ValueKind::Object(c) if ScopeLocal::ptr_eq(c, self.context.promise_ctor))
        {
            return Ok(o);
        }
        let p = self.new_promise();
        self.resolve_promise(p, v)?;
        Ok(p)
    }

    /// `coroutine` waits for `v`.
    #[inline]
    pub fn await_value(&mut self, v: Value<'scope>, coroutine: JsObject<'scope>) -> Result<(), Error> {
        let reaction = Reaction::Await { coroutine };
        if v.as_object().is_none() {
            // The promise for it would be fulfilled at once, and nobody else sees it.
            self.enqueue_job(Job::Reaction { reaction, value: v, rejected: false });
            return Ok(());
        }
        let p = self.promise_resolve(v)?;
        self.perform_then(p, reaction);
        Ok(())
    }

    /// The async function with this promise waits for `v`, if finding out how runs no script: false, and nothing is done, if it might.
    pub fn await_quietly(&mut self, v: Value<'scope>, promise: JsObject<'scope>) -> bool {
        let reaction = Reaction::Await { coroutine: promise };
        let Some(o) = v.as_object() else {
            self.prepare_to_wait(promise);
            self.enqueue_job(Job::Reaction { reaction, value: v, rejected: false });
            return true;
        };
        let own = Self::is_promise(v)
            && matches!(self.find_slot(o, Key::Str("constructor")), Some(Some(Slot::Data(c))) if c.as_object().is_some_and(|c| ScopeLocal::ptr_eq(c, self.context.promise_ctor)));
        if own {
            self.prepare_to_wait(promise);
            self.perform_then(o, reaction);
        }
        own
    }

    /// As [`Self::resolve_promise`], if that runs no script: false, and nothing is done, if it might.
    pub fn resolve_quietly(&mut self, promise: JsObject<'scope>, value: Value<'scope>) -> bool {
        if let Some(o) = value.as_object() {
            let then = match self.find_slot(o, Key::Str("then")) {
                Some(None) => Value::Undefined,
                Some(Some(Slot::Data(then))) => then,
                _ => return false,
            };
            if ScopeLocal::ptr_eq(o, promise) {
                return false;
            }
            if self.is_callable(then) {
                self.enqueue_job(Job::Thenable { promise, thenable: value, then });
                return true;
            }
        }
        self.settle(promise, value, false);
        true
    }

    pub fn drive(&mut self, coroutine: JsObject<'scope>, mode: Resume, value: Value<'scope>) -> Result<(), Error> {
        self.drive_in(coroutine, mode, value, false)
    }

    fn drive_in(&mut self, coroutine: JsObject<'scope>, mode: Resume, value: Value<'scope>, safe: bool) -> Result<(), Error> {
        let (promise, async_generator) = coroutine.on_coroutine(|c| (c.promise, c.requests.is_some())).unwrap_or_default();
        if async_generator {
            return self.drive_async_generator_in(coroutine, mode, value, safe);
        }
        let mut held = [promise.map_or(Value::Undefined, Value::Object)];
        let step = self.reenter(safe, &mut held, |a| a.resume(coroutine, mode, value));
        self.driven(held[0].as_object(), step)
    }

    fn reenter<R>(&mut self, safe: bool, held: &mut [Value<'scope>], f: impl FnOnce(&mut Self) -> R) -> R {
        if safe { self.holding(held, f).0 } else { f(self) }
    }

    pub fn driven(&mut self, promise: Option<JsObject<'scope>>, step: Result<Step<'scope>, Error>) -> Result<(), Error> {
        match step {
            Ok(_) => Ok(()),
            Err(Error::Exception) => {
                let reason = self.take_exception();
                if let Some(p) = promise {
                    self.reject_promise(p, reason);
                }
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    pub fn async_generator_enqueue(&mut self, coroutine: JsObject<'scope>, mode: Resume, value: Value<'scope>) -> Result<JsObject<'scope>, Error> {
        let promise = self.new_promise();
        let idle = {
            let mut d = coroutine.borrow_mut(self.mc);
            let ObjectKind::Coroutine(c) = &mut d.kind else { unreachable!("an async generator") };
            let Some(q) = &mut c.requests else { unreachable!("an async generator") };
            q.push_back(Request { mode, value, promise });
            q.len() == 1
        };
        if idle {
            self.drive_async_generator_in(coroutine, mode, value, false)?;
        }
        Ok(promise)
    }

    fn settle_request(&mut self, coroutine: JsObject<'scope>, outcome: Result<(Value<'scope>, bool), Value<'scope>>, safe: bool) -> Result<(), Error> {
        let (done_req, next) = {
            let mut d = coroutine.borrow_mut(self.mc);
            let ObjectKind::Coroutine(c) = &mut d.kind else { unreachable!("an async generator") };
            let Some(q) = &mut c.requests else { unreachable!("an async generator") };
            (q.pop_front(), q.front().copied())
        };
        if let Some(req) = done_req {
            match outcome {
                Ok((v, done)) => {
                    let r = self.iter_result(v, done);
                    self.resolve_promise(req.promise, r.into())?;
                }
                Err(reason) => self.reject_promise(req.promise, reason),
            }
        }
        match next {
            Some(n) => self.drive_async_generator_in(coroutine, n.mode, n.value, safe),
            None => Ok(()),
        }
    }

    fn drive_async_generator_in(&mut self, coroutine: JsObject<'scope>, mode: Resume, value: Value<'scope>, safe: bool) -> Result<(), Error> {
        let mut held = [Value::Object(coroutine)];
        let step = self.reenter(safe, &mut held, |a| a.resume(coroutine, mode, value));
        let Some(coroutine) = held[0].as_object() else { unreachable!("an async generator") };
        match step {
            Ok(Step::Await(v)) => match self.await_value(v, coroutine) {
                Ok(()) => Ok(()),
                Err(Error::Exception) => {
                    let reason = self.take_exception();
                    self.drive_async_generator_in(coroutine, Resume::Throw, reason, safe)
                }
                Err(e) => Err(e),
            },
            Ok(Step::Yield(v)) => self.settle_request(coroutine, Ok((v, false)), safe),
            Ok(Step::Done(v)) => self.settle_request(coroutine, Ok((v, true)), safe),
            Err(Error::Exception) => {
                let reason = self.take_exception();
                self.settle_request(coroutine, Err(reason), safe)
            }
            Err(e) => Err(e),
        }
    }

    pub(crate) fn run_job(&mut self, job: Job<'scope>) -> Result<(), Error> {
        self.run_job_in(job, false)
    }

    pub fn run_job_safe(&mut self, job: Job<'scope>) -> Result<(), Error> {
        self.run_job_in(job, true)
    }

    fn run_job_in(&mut self, job: Job<'scope>, safe: bool) -> Result<(), Error> {
        match job {
            Job::Reaction { reaction: Reaction::Await { coroutine }, value, rejected } => self.drive_in(coroutine, if rejected { Resume::Throw } else { Resume::Next }, value, safe),
            Job::Reaction { reaction: Reaction::Host { hook }, value, rejected } => match hook.0.try_borrow_mut().and_then(|mut h| h.take()) {
                Some(reaction) => (reaction.0)(self, value, rejected),
                None => Ok(()),
            },
            Job::Reaction { reaction: Reaction::Module { module, home }, value, rejected } => self.at_home_of(home, |a| {
                let mut evaluation = a.module_settled(module, value, rejected)?;
                a.run_evaluation(&mut evaluation)
            }),
            Job::Reaction { reaction: Reaction::Then { on_fulfilled, on_rejected, capability }, value, rejected } => {
                let handler = if rejected { on_rejected } else { on_fulfilled };
                let mut held = capability.map_or([Value::Undefined; 3], |c| [c.promise, c.resolve, c.reject]);
                let outcome = if self.is_callable(handler) {
                    self.reenter(safe, &mut held, |a| a.call(handler, Value::Undefined, &[value]))
                } else if rejected {
                    Err(self.throw_value(value))
                } else {
                    Ok(value)
                };
                let capability = capability.map(|_| Capability { promise: held[0], resolve: held[1], reject: held[2] });
                self.reacted_in(capability, outcome, safe)
            }
            Job::Import { module, promise, deferred: true } => self.at_home_of(promise, |a| a.start_deferred_import(module, promise)),
            Job::Import { module, promise, deferred: false } => self.at_home_of(promise, |a| {
                let mut evaluation = a.start_import(module, promise);
                a.run_evaluation(&mut evaluation)
            }),
            Job::Cleanup { registry, held } => {
                let cleanup = match &registry.borrow().kind {
                    ObjectKind::FinalizationRegistry { cleanup, .. } => *cleanup,
                    _ => return Ok(()),
                };
                self.reenter(safe, &mut [], |a| a.call(cleanup, Value::Undefined, &[held])).map(drop)
            }
            Job::Thenable { promise, thenable, then } => {
                let (resolve, reject) = self.promise_resolvers(promise);
                let mut held = [Value::Object(reject)];
                match self.reenter(safe, &mut held, |a| a.call(then, thenable, &[resolve.into(), reject.into()])) {
                    Ok(_) => Ok(()),
                    Err(Error::Exception) => {
                        let reason = self.take_exception();
                        let Some(reject) = held[0].as_object() else { unreachable!("a promise's reject function") };
                        self.run_resolver(reject, reason).map(drop)
                    }
                    Err(e) => Err(e),
                }
            }
        }
    }

    pub fn reacted(&mut self, capability: Option<Capability<'scope>>, outcome: Result<Value<'scope>, Error>) -> Result<(), Error> {
        self.reacted_in(capability, outcome, false)
    }

    fn reacted_in(&mut self, capability: Option<Capability<'scope>>, outcome: Result<Value<'scope>, Error>, safe: bool) -> Result<(), Error> {
        let outcome = match outcome {
            Ok(r) => Ok(r),
            Err(Error::Exception) => Err(self.take_exception()),
            Err(e) => return Err(e),
        };
        let Some(cap) = capability else { return Ok(()) };
        if cap.is_plain() {
            return match self.settle_capability(&cap, outcome) {
                Err(Error::Exception) => {
                    self.take_exception();
                    Ok(())
                }
                r => r,
            };
        }
        let r = match outcome {
            Ok(r) => self.reenter(safe, &mut [], |a| a.call(cap.resolve, Value::Undefined, &[r])),
            Err(reason) => self.reenter(safe, &mut [], |a| a.call(cap.reject, Value::Undefined, &[reason])),
        };
        match r {
            Ok(_) => Ok(()),
            Err(Error::Exception) => {
                self.take_exception();
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// Whether a microtask or the report of a rejection waits.
    pub fn has_jobs(&self) -> bool {
        !self.context.jobs.get().is_empty() || !self.context.rejections.get().is_empty()
    }

    pub fn next_job(&mut self) -> Option<Job<'scope>> {
        loop {
            if let Some(job) = self.context.jobs.get().pop(self.mc) {
                return Some(job);
            }
            if !self.report_rejections() && !self.finalization_due() {
                return None;
            }
        }
    }

    pub fn run_jobs(&mut self) -> Result<(), Error> {
        while let Some(job) = self.next_job() {
            self.run_job(job)?;
        }
        Ok(())
    }

    pub fn run_jobs_safe(&mut self) -> Result<(), Error> {
        while let Some(job) = self.next_job() {
            self.run_job_safe(job)?;
        }
        Ok(())
    }

    fn report_rejections(&mut self) -> bool {
        let mut reported = false;
        let platform = self.platform;
        while let Some(promise) = self.context.rejections.get().pop(self.mc) {
            let ObjectKind::Promise { state: Settled::Rejected(reason), handled: false, .. } = promise.borrow().kind else { continue };
            platform.unhandled_rejection(self, promise, reason);
            reported = true;
        }
        reported
    }
}
