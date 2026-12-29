//! Binding patterns, assignment targets and destructuring.

use j8bytecode::{Op, Runtime};
use j8framework::Error;
use oxc_ast::ast::{
    ArrayAssignmentTarget, ArrayExpressionElement, ArrayPattern, AssignmentTarget, AssignmentTargetMaybeDefault, AssignmentTargetProperty, BindingIdentifier, BindingPattern, Expression, MemberExpression, PropertyKey,
    SimpleAssignmentTarget,
};
use oxc_span::GetSpan;

use super::{Compiler, Place};
use crate::emit::{Label, Reg};
use crate::scope::{Hidden, THIS};

/// The most elements that are taken from an array one by one without an iterator.
const PARTS: usize = 8;

/// An evaluated assignment target: the object and key registers stay live until `target_release`.
pub(super) enum Target<'a> {
    Name(&'a str, u32),
    /// A name whose place is found when the program runs, and that place.
    Reference { base: Reg, name: &'a str },
    Named { obj: Reg, name: &'a str },
    Keyed { obj: Reg, key: Reg },
    Private { obj: Reg, name: &'a str },
    SuperNamed { receiver: Reg, base: Reg, name: &'a str },
    SuperKeyed { receiver: Reg, key: Reg, base: Reg },
}

impl<'a> Compiler<'a, '_> {
    /// Binds the pattern to `value`; `init` initializes declarations rather than assigning.
    pub(super) fn bind_pattern(&mut self, p: &'a BindingPattern<'a>, value: Reg, init: bool) -> Result<(), Error> {
        self.bind_to(None, p, value, init)
    }

    /// As [`Self::bind_pattern`], with what [`Self::pre_binding`] gave for it.
    fn bind_to(&mut self, pre: Option<&Target<'a>>, p: &'a BindingPattern<'a>, value: Reg, init: bool) -> Result<(), Error> {
        match p {
            BindingPattern::BindingIdentifier(_) if let Some(place) = pre => self.target_store(place, value),
            BindingPattern::BindingIdentifier(id) => self.store(id.name.as_str(), init, value),
            BindingPattern::AssignmentPattern(a) => {
                let name = match &a.left {
                    BindingPattern::BindingIdentifier(id) => Some(id.name.as_str()),
                    _ => None,
                };
                let t = self.with_default(value, &a.right, name)?;
                self.bind_to(pre, &a.left, t, init)?;
                self.release(t);
            }
            BindingPattern::ObjectPattern(o) => {
                let n = u16::try_from(o.properties.len()).map_err(|_| self.unsupported(o.span, "too many properties"))?;
                if o.properties.is_empty() {
                    self.require_object(value);
                }
                // With a rest element: the source and the keys taken, for CopyDataPropertiesWithExcludedProperties.
                let list = o.rest.as_ref().map(|_| {
                    let l = self.temps(n + 1);
                    self.mov(l, value);
                    l
                });
                for (i, b) in (0u16..).zip(&o.properties) {
                    let t = self.temp();
                    let pre = match (self.static_name(&b.key, b.computed), list) {
                        (Some(name), None) => {
                            let pre = self.pre_binding(&b.value);
                            self.get_named(t, value, name);
                            pre
                        }
                        (_, l) => {
                            let k = l.map_or_else(|| self.temp(), |l| l.offset(i + 1));
                            self.property_key_into(&b.key, b.computed, k)?;
                            let pre = self.pre_binding(&b.value);
                            self.op(Op::GetKeyed, t, value, k);
                            pre
                        }
                    };
                    self.bind_to(pre.as_ref(), &b.value, t, init)?;
                    self.release(t);
                }
                if let (Some(r), Some(l)) = (&o.rest, list) {
                    self.runtime(Runtime::InlineCopyDataPropertiesWithExcludedPropertiesOnStack, l, n + 1);
                    self.bind_pattern(&r.argument, l, init)?;
                    self.release(l);
                }
            }
            BindingPattern::ArrayPattern(a) => {
                let mut end = Label::default();
                if self.binds_quietly(a) {
                    let base = self.take_elements(value, a.elements.len(), &mut end, |c, base| {
                        (0..).zip(&a.elements).filter_map(|(i, e)| Some((i, e.as_ref()?))).try_for_each(|(i, e)| c.bind_pattern(e, base.offset(i), init))
                    })?;
                    self.release(base);
                }
                let iter = self.iterate(value);
                self.close_iterator_on_abrupt(iter, |c| {
                    let t = c.temp();
                    for e in &a.elements {
                        let mark = c.mark();
                        let pre = e.as_ref().and_then(|e| c.pre_binding(e));
                        c.iterator_next(iter, t);
                        if let Some(e) = e {
                            c.bind_to(pre.as_ref(), e, t, init)?;
                        }
                        c.release_to(mark);
                    }
                    match &a.rest {
                        Some(r) => {
                            c.iterator_rest(iter, t);
                            c.bind_pattern(&r.argument, t, init)?;
                        }
                        None => c.iterator_close(iter),
                    }
                    c.release(t);
                    Ok(())
                })?;
                self.release(iter);
                self.bind(&mut end);
            }
        }
        Ok(())
    }

    /// A new temporary holding `value`, or the default when `value` is `undefined`.
    pub(super) fn with_default(&mut self, value: Reg, default: &'a Expression<'a>, name: Option<&'a str>) -> Result<Reg, Error> {
        let t = self.temp();
        self.mov(t, value);
        let mut skip = Label::default();
        self.branch_if(Op::JumpIfNotUndefined, t, &mut skip);
        match name {
            Some(n) => self.expr_named(default, n, t)?,
            None => self.expr(default, t)?,
        }
        self.bind(&mut skip);
        Ok(t)
    }

    /// `{} = value` throws for `undefined` and `null`.
    pub(super) fn require_object(&mut self, value: Reg) {
        let mut ok = Label::default();
        self.branch_if(Op::JumpIfNotNullish, value, &mut ok);
        let t = self.temp();
        self.runtime_with(Runtime::ThrowPatternAssignmentNonCoercible, &[value], t);
        self.release(t);
        self.bind(&mut ok);
    }

    /// `k = ` the property key.
    pub(super) fn property_key_into(&mut self, key: &'a PropertyKey<'a>, computed: bool, k: Reg) -> Result<(), Error> {
        match self.static_key(key, computed) {
            Some(c) => {
                let c = c?;
                self.load_const(k, c);
            }
            None => {
                self.expr(key.as_expression().ok_or_else(|| self.unsupported(key.span(), "property key"))?, k)?;
                self.op(Op::ToName, k, k, Reg(0));
            }
        }
        Ok(())
    }

    /// A name to give a value to. If anything may happen to where it is before it gets that, its place is looked for now.
    fn name_target(&mut self, name: &'a str, pos: u32) -> Target<'a> {
        let resolved = match self.lookup(name).0 {
            Place::Lookup(_) => true,
            // Strict code may not make a global variable, also not one that is there by the time it gets its value.
            Place::Global(_) => self.strict_here(),
            _ => false,
        };
        if !resolved {
            return Target::Name(name, pos);
        }
        let base = self.temps(2);
        self.at(pos);
        self.string(base, name);
        let ctx = self.context();
        self.mov(base.offset(1), ctx);
        self.runtime(Runtime::ResolveReference, base, 2);
        self.release(base.offset(1));
        Target::Reference { base, name }
    }

    /// Where the name that `p` binds is, if a script can tell when that is looked for.
    fn pre_binding(&mut self, p: &'a BindingPattern<'a>) -> Option<Target<'a>> {
        let id = match p {
            BindingPattern::BindingIdentifier(id) => id,
            BindingPattern::AssignmentPattern(a) => match &a.left {
                BindingPattern::BindingIdentifier(id) => id,
                _ => return None,
            },
            _ => return None,
        };
        self.binding_place(id)
    }

    /// As [`Self::pre_binding`], for a name.
    pub(super) fn binding_place(&mut self, id: &'a BindingIdentifier<'a>) -> Option<Target<'a>> {
        let name = id.name.as_str();
        matches!(self.lookup(name).0, Place::Lookup(_)).then(|| self.name_target(name, id.span.start))
    }

    /// Makes the key of a property that is read and then written one that no script is asked for again. `object` is what has the property, if it may have none.
    fn settle_key(&mut self, key: Reg, object: Reg, e: &Expression<'_>) {
        let primitive = match e.without_parentheses() {
            e if e.is_literal() => !matches!(e, Expression::RegExpLiteral(_)),
            Expression::BinaryExpression(_) | Expression::UnaryExpression(_) | Expression::UpdateExpression(_) | Expression::TemplateLiteral(_) => true,
            _ => false,
        };
        if !primitive {
            self.op(Op::ToName, key, key, object);
        }
    }

    /// [`Self::target`], for one whose value is asked for before it gets another.
    pub(super) fn target_for_update(&mut self, t: &'a SimpleAssignmentTarget<'a>) -> Result<Target<'a>, Error> {
        let target = self.target(t)?;
        if let Some(MemberExpression::ComputedMemberExpression(m)) = t.as_member_expression() {
            match target {
                Target::Keyed { obj, key } => self.settle_key(key, obj, &m.expression),
                Target::SuperKeyed { key, .. } => self.settle_key(key, Reg(0), &m.expression),
                _ => {}
            }
        }
        Ok(target)
    }

    /// What `super` stands for now.
    fn super_base(&mut self) -> Reg {
        let base = self.temp();
        self.load_home(base);
        self.runtime(Runtime::SuperBase, base, 1);
        base
    }

    /// Evaluates the object and key of a target.
    pub(super) fn target(&mut self, t: &'a SimpleAssignmentTarget<'a>) -> Result<Target<'a>, Error> {
        if let SimpleAssignmentTarget::AssignmentTargetIdentifier(id) = t {
            return Ok(self.name_target(id.name.as_str(), id.span.start));
        }
        if let SimpleAssignmentTarget::TSNonNullExpression(call) = t {
            // A call.
            let obj = self.temp();
            self.expr(&call.expression, obj)?;
            self.string(obj, "Invalid left-hand side in assignment");
            self.runtime(Runtime::ThrowReferenceError, obj, 1);
            return Ok(Target::Named { obj, name: "" });
        }
        match t.as_member_expression() {
            Some(MemberExpression::StaticMemberExpression(m)) if !matches!(m.object, Expression::Super(_)) => {
                let obj = self.temp();
                self.expr(&m.object, obj)?;
                Ok(Target::Named { obj, name: m.property.name.as_str() })
            }
            Some(MemberExpression::ComputedMemberExpression(m)) if !matches!(m.object, Expression::Super(_)) => {
                let obj = self.temp();
                self.expr(&m.object, obj)?;
                let key = self.temp();
                self.expr(&m.expression, key)?;
                Ok(Target::Keyed { obj, key })
            }
            Some(MemberExpression::StaticMemberExpression(m)) => {
                let receiver = self.temp();
                self.load(THIS, receiver);
                let base = self.super_base();
                Ok(Target::SuperNamed { receiver, base, name: m.property.name.as_str() })
            }
            Some(MemberExpression::ComputedMemberExpression(m)) => {
                let receiver = self.temp();
                self.load(THIS, receiver);
                let key = self.temp();
                self.expr(&m.expression, key)?;
                let base = self.super_base();
                Ok(Target::SuperKeyed { receiver, key, base })
            }
            Some(MemberExpression::PrivateFieldExpression(p)) => {
                let obj = self.temp();
                self.expr(&p.object, obj)?;
                Ok(Target::Private { obj, name: Hidden::private(self.alloc, &p.field) })
            }
            _ => Err(self.unsupported(t.span(), "assignment target")),
        }
    }

    /// `d = ` the target's current value.
    pub(super) fn target_load(&mut self, t: &Target<'a>, d: Reg) {
        match *t {
            Target::Name(n, pos) => self.load_at(n, pos, d),
            Target::Reference { base, name } => {
                let args = self.temps(3);
                self.mov(args, base);
                self.string(args.offset(1), name);
                self.boolean(args.offset(2), self.strict_here());
                self.runtime(Runtime::LoadReference, args, 3);
                self.mov(d, args);
                self.release(args);
            }
            Target::Named { obj, name } => self.get_named(d, obj, name),
            Target::Keyed { obj, key } => self.op(Op::GetKeyed, d, obj, key),
            Target::Private { obj, name } => self.private_get(obj, name, d),
            Target::SuperNamed { receiver, base, .. } | Target::SuperKeyed { receiver, base, .. } => {
                let args = self.temps(3);
                self.mov(args, receiver);
                self.mov(args.offset(1), base);
                match *t {
                    Target::SuperKeyed { key, .. } => self.mov(args.offset(2), key),
                    Target::SuperNamed { name, .. } => self.string(args.offset(2), name),
                    _ => {}
                }
                self.runtime(Runtime::LoadFromSuperBase, args, 3);
                self.mov(d, args);
                self.release(args);
            }
        }
    }

    /// The target `= v`.
    pub(super) fn target_store(&mut self, t: &Target<'a>, v: Reg) {
        match *t {
            Target::Name(n, pos) => self.store_at(n, false, pos, v),
            Target::Reference { base, name } => {
                let args = self.temps(4);
                self.mov(args, base);
                self.string(args.offset(1), name);
                self.mov(args.offset(2), v);
                self.boolean(args.offset(3), self.strict_here());
                self.runtime(Runtime::StoreReference, args, 4);
                self.release(args);
            }
            Target::Named { obj, name } => self.set_named(v, obj, name),
            Target::Keyed { obj, key } => self.set_keyed(v, obj, key),
            Target::Private { obj, name } => self.private_set(obj, name, v),
            Target::SuperNamed { receiver, base, name } => {
                let args = self.temps(5);
                self.mov(args, receiver);
                self.mov(args.offset(1), base);
                self.string(args.offset(2), name);
                self.mov(args.offset(3), v);
                self.boolean(args.offset(4), self.strict_here());
                self.runtime(Runtime::StoreToSuper, args, 5);
                self.release(args);
            }
            Target::SuperKeyed { receiver, key, base } => {
                let args = self.temps(5);
                self.mov(args, receiver);
                self.mov(args.offset(1), base);
                self.mov(args.offset(2), key);
                self.mov(args.offset(3), v);
                self.boolean(args.offset(4), self.strict_here());
                self.runtime(Runtime::StoreKeyedToSuper, args, 5);
                self.release(args);
            }
        }
    }

    pub(super) fn target_release(&mut self, t: &Target<'a>) {
        match *t {
            Target::Name(..) => {}
            Target::Reference { base, .. } => self.release(base),
            Target::Named { obj, .. } | Target::Keyed { obj, .. } | Target::Private { obj, .. } => self.release(obj),
            Target::SuperNamed { receiver, .. } | Target::SuperKeyed { receiver, .. } => self.release(receiver),
        }
    }

    /// Destructuring assignment: the target `= value`.
    pub(super) fn assign_target(&mut self, t: &'a AssignmentTarget<'a>, value: Reg) -> Result<(), Error> {
        match t {
            AssignmentTarget::ArrayAssignmentTarget(a) => self.assign_array(a, value)?,
            AssignmentTarget::ObjectAssignmentTarget(o) => {
                if o.properties.is_empty() {
                    self.require_object(value);
                }
                let n = u16::try_from(o.properties.len()).map_err(|_| self.unsupported(o.span, "too many properties"))?;
                let list = o.rest.as_ref().map(|_| {
                    let l = self.temps(n + 1);
                    self.mov(l, value);
                    l
                });
                for (i, p) in (0u16..).zip(&o.properties) {
                    match p {
                        AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(id) => {
                            let name = id.binding.name.as_str();
                            if let Some(l) = list {
                                self.string(l.offset(i + 1), name);
                            }
                            let mark = self.mark();
                            let target = self.name_target(name, id.binding.span.start);
                            let v = self.temp();
                            self.get_named(v, value, name);
                            let v2 = match &id.init {
                                Some(d) => self.with_default(v, d, Some(name))?,
                                None => v,
                            };
                            self.target_store(&target, v2);
                            self.release_to(mark);
                        }
                        AssignmentTargetProperty::AssignmentTargetPropertyProperty(pp) => {
                            let k = list.map_or_else(|| self.temp(), |l| l.offset(i + 1));
                            let mark = self.mark();
                            self.property_key_into(&pp.name, pp.computed, k)?;
                            let (binding, default, name) = self.with_or_without_default(&pp.binding)?;
                            let pre = self.pre_target(binding)?;
                            let v = self.temp();
                            self.op(Op::GetKeyed, v, value, k);
                            let v2 = match default {
                                Some(d) => self.with_default(v, d, name)?,
                                None => v,
                            };
                            self.put_target(pre.as_ref(), binding, v2)?;
                            self.release_to(mark);
                            if list.is_none() {
                                self.release(k);
                            }
                        }
                    }
                }
                if let (Some(r), Some(l)) = (&o.rest, list) {
                    let pre = self.pre_target(&r.target)?;
                    // The window ends before the target.
                    let args = if pre.is_some() { self.temps(n + 1) } else { l };
                    if pre.is_some() {
                        (0..=n).for_each(|i| self.mov(args.offset(i), l.offset(i)));
                    }
                    self.runtime(Runtime::InlineCopyDataPropertiesWithExcludedPropertiesOnStack, args, n + 1);
                    self.put_target(pre.as_ref(), &r.target, args)?;
                    self.release(l);
                }
            }
            t => {
                let s = t.as_simple_assignment_target().ok_or_else(|| self.unsupported(t.span(), "assignment target"))?;
                let target = self.target(s)?;
                self.target_store(&target, value);
                self.target_release(&target);
            }
        }
        Ok(())
    }

    fn assign_array(&mut self, a: &'a ArrayAssignmentTarget<'a>, value: Reg) -> Result<(), Error> {
        let mut end = Label::default();
        // Only names: anything else could change the array on the way.
        if let Some(parts) = self.plain_targets(a, false) {
            let base = self.take_elements(value, parts.len(), &mut end, |c, base| {
                for (i, t) in (0..).zip(&parts) {
                    if let SimpleAssignmentTarget::AssignmentTargetIdentifier(id) = t {
                        c.store_at(id.name.as_str(), false, id.span.start, base.offset(i));
                    }
                }
                Ok(())
            })?;
            self.release(base);
        }
        let iter = self.iterate(value);
        self.close_iterator_on_abrupt(iter, |c| {
            for e in &a.elements {
                let Some(e) = e else {
                    let t = c.temp();
                    c.iterator_next(iter, t);
                    c.release(t);
                    continue;
                };
                let (binding, default, name) = c.with_or_without_default(e)?;
                let mark = c.mark();
                let pre = c.pre_target(binding)?;
                let v = c.temp();
                c.iterator_next(iter, v);
                let v2 = match default {
                    Some(d) => c.with_default(v, d, name)?,
                    None => v,
                };
                c.put_target(pre.as_ref(), binding, v2)?;
                c.release_to(mark);
            }
            match &a.rest {
                Some(r) => {
                    let mark = c.mark();
                    let pre = c.pre_target(&r.target)?;
                    let v = c.temp();
                    c.iterator_rest(iter, v);
                    c.put_target(pre.as_ref(), &r.target, v)?;
                    c.release_to(mark);
                }
                None => c.iterator_close(iter),
            }
            Ok(())
        })?;
        self.release(iter);
        self.bind(&mut end);
        Ok(())
    }

    /// The expressions of an array literal without holes and spreads that is short.
    pub(super) fn array_parts(e: &'a Expression<'a>) -> Option<Vec<&'a Expression<'a>>> {
        let Expression::ArrayExpression(a) = e.without_parentheses() else { return None };
        if a.elements.len() > PARTS {
            return None;
        }
        a.elements.iter().map(ArrayExpressionElement::as_expression).collect()
    }

    /// The names that `p` binds, if it is an array pattern of only names that no script is asked for.
    pub(super) fn plain_names(&self, p: &'a BindingPattern<'a>) -> Option<Vec<&'a str>> {
        let BindingPattern::ArrayPattern(a) = p else { return None };
        if a.rest.is_some() || a.elements.is_empty() || a.elements.len() > PARTS {
            return None;
        }
        let name = |e: &'a Option<BindingPattern<'a>>| match e {
            Some(BindingPattern::BindingIdentifier(id)) => Some(id.name.as_str()).filter(|name| matches!(self.lookup(name).0, Place::Reg(_) | Place::Context { .. })),
            _ => None,
        };
        a.elements.iter().map(name).collect()
    }

    /// Whether `a` only makes variables, of which some may have a default whose evaluation does nothing else: anything else could change the array
    /// on the way.
    fn binds_quietly(&self, a: &'a ArrayPattern<'a>) -> bool {
        let place = |p: &BindingPattern<'a>| matches!(p, BindingPattern::BindingIdentifier(id) if matches!(self.lookup(id.name.as_str()).0, Place::Reg(_) | Place::Context { .. }));
        let quiet = |e: &Expression<'a>| e.is_literal() && !matches!(e, Expression::RegExpLiteral(_));
        let part = |e: &Option<BindingPattern<'a>>| match e {
            None => true,
            Some(BindingPattern::AssignmentPattern(d)) => place(&d.left) && quiet(&d.right),
            Some(p) => place(p),
        };
        a.rest.is_none() && !a.elements.is_empty() && a.elements.len() <= PARTS && a.elements.iter().all(part)
    }

    /// The targets of `a`, if they are only variables in registers and, with `members`, properties that can be found twice.
    pub(super) fn plain_targets(&self, a: &'a ArrayAssignmentTarget<'a>, members: bool) -> Option<Vec<&'a SimpleAssignmentTarget<'a>>> {
        if a.rest.is_some() || a.elements.is_empty() || a.elements.len() > PARTS {
            return None;
        }
        let plain = |t: &'a SimpleAssignmentTarget<'a>| match t {
            SimpleAssignmentTarget::AssignmentTargetIdentifier(id) => {
                let name = id.name.as_str();
                self.register_of(name, id.span.start).is_some() && !self.lookup(name).1 && !self.is_self_name(name)
            }
            SimpleAssignmentTarget::StaticMemberExpression(m) => members && Self::cannot_assign(&m.object),
            SimpleAssignmentTarget::ComputedMemberExpression(m) => members && Self::cannot_assign(&m.object) && Self::cannot_assign(&m.expression),
            _ => false,
        };
        let target = |e: &'a Option<AssignmentTargetMaybeDefault<'a>>| e.as_ref()?.as_assignment_target()?.as_simple_assignment_target().filter(|t| plain(t));
        a.elements.iter().map(target).collect()
    }

    /// If the first `count` elements of `value` can be had without an iterator, puts them after the register it gives, lets `store` use them,
    /// and goes to `end`.
    fn take_elements(&mut self, value: Reg, count: usize, end: &mut Label, store: impl FnOnce(&mut Self, Reg) -> Result<(), Error>) -> Result<Reg, Error> {
        let count = u16::try_from(count).expect("only a few");
        let base = self.temps(count + 1);
        self.mov(base, value);
        self.runtime(Runtime::TakeElements, base, count + 1);
        let mut slow = Label::default();
        self.branch_if(Op::JumpIfFalse, base, &mut slow);
        store(self, base.offset(1))?;
        self.jump(end);
        self.bind(&mut slow);
        Ok(base)
    }

    /// Evaluates `values`, and goes to `slow` with an array of them if something could show that none was made. Else the register it gives has
    /// `Array.prototype`, and the values come after it.
    fn parts(&mut self, values: &[&'a Expression<'a>], slow: &mut Label) -> Result<Reg, Error> {
        let count = u16::try_from(values.len()).expect("only a few");
        let base = self.temps(count + 1);
        for (i, e) in (1..).zip(values) {
            self.expr(e, base.offset(i))?;
        }
        self.runtime(Runtime::ArraysArePlain, base, 0);
        self.branch_if(Op::JumpIfUndefined, base, slow);
        Ok(base)
    }

    /// An array of what [`Self::parts`] evaluated.
    pub(super) fn array_of_parts(&mut self, base: Reg, count: usize) {
        let index = self.temp();
        self.e().wide(Op::NewArrayEmpty, base, 0);
        for i in (0..).take(count) {
            self.int(index, i);
            self.op(Op::SetInArrayLiteral, base.offset(u16::try_from(i).unwrap_or(0) + 1), base, index);
        }
        self.release(index);
    }

    /// `let [a, b] = [x, y]`, for which nobody needs the array.
    pub(super) fn bind_parts(&mut self, p: &'a BindingPattern<'a>, names: &[&'a str], values: &[&'a Expression<'a>]) -> Result<(), Error> {
        let (mut slow, mut end) = (Label::default(), Label::default());
        let base = self.parts(values, &mut slow)?;
        for (i, name) in (1..).zip(names) {
            self.store(name, true, base.offset(i));
        }
        self.jump(&mut end);
        self.bind(&mut slow);
        self.array_of_parts(base, values.len());
        self.bind_pattern(p, base, true)?;
        self.bind(&mut end);
        self.release(base);
        Ok(())
    }

    /// `[a, b] = [b, a]`, whose value is not used.
    pub(super) fn assign_parts(&mut self, to: &'a ArrayAssignmentTarget<'a>, targets: &[&'a SimpleAssignmentTarget<'a>], values: &[&'a Expression<'a>]) -> Result<(), Error> {
        let (mut slow, mut end) = (Label::default(), Label::default());
        let base = self.parts(values, &mut slow)?;
        let store = |c: &mut Self| {
            for (i, t) in (1..).zip(targets) {
                let t = c.target(t)?;
                c.target_store(&t, base.offset(i));
                c.target_release(&t);
            }
            Ok(())
        };
        if targets.iter().all(|t| matches!(t, SimpleAssignmentTarget::AssignmentTargetIdentifier(_))) {
            store(self)?;
        } else {
            // A property can run a script, and that can give iterators a `return` that has to be called in the end: a record stands for the
            // iterator there would be, which only gets made then.
            let iter = self.temps(4);
            self.mov(iter, base);
            self.undefined(iter.offset(1));
            self.boolean(iter.offset(2), false);
            self.int(iter.offset(3), i32::try_from(targets.len()).unwrap_or(0));
            self.close_iterator_on_abrupt(iter, |c| {
                store(c)?;
                c.iterator_close(iter);
                Ok(())
            })?;
            self.release(iter);
        }
        self.jump(&mut end);
        self.bind(&mut slow);
        self.array_of_parts(base, values.len());
        self.assign_array(to, base)?;
        self.bind(&mut end);
        self.release(base);
        Ok(())
    }

    /// A simple target is evaluated before the iterator steps; a nested pattern after.
    fn pre_target(&mut self, t: &'a AssignmentTarget<'a>) -> Result<Option<Target<'a>>, Error> {
        match t.as_simple_assignment_target() {
            Some(s) => Ok(Some(self.target(s)?)),
            None => Ok(None),
        }
    }

    fn put_target(&mut self, pre: Option<&Target<'a>>, t: &'a AssignmentTarget<'a>, v: Reg) -> Result<(), Error> {
        match pre {
            Some(target) => {
                self.target_store(target, v);
                Ok(())
            }
            None => self.assign_target(t, v),
        }
    }

    /// The target, its default and the name that takes.
    #[expect(clippy::type_complexity, reason = "the three parts of a target")]
    fn with_or_without_default(&self, e: &'a AssignmentTargetMaybeDefault<'a>) -> Result<(&'a AssignmentTarget<'a>, Option<&'a Expression<'a>>, Option<&'a str>), Error> {
        Ok(match e {
            AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) => (&d.binding, Some(&d.init), Self::identifier_ref(d.span.start, &d.binding)),
            t => (t.as_assignment_target().ok_or_else(|| self.unsupported(t.span(), "assignment target"))?, None, None),
        })
    }
}
