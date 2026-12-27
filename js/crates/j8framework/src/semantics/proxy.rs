use crate::ValueKind;
use alloc::vec::Vec;

use super::property::validate;
use crate::{Descriptor, Error, ErrorKind, JsObject, Key, ObjectKind, Property, PropertyKey, Scope, ScopeLocal, Slot, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    GetPrototypeOf,
    SetPrototypeOf,
    IsExtensible,
    PreventExtensions,
    GetOwnPropertyDescriptor,
    DefineProperty,
    Has,
    Get,
    Set,
    DeleteProperty,
    OwnKeys,
    Apply,
    Construct,
}

impl Trap {
    pub fn name(self) -> &'static str {
        match self {
            Trap::GetPrototypeOf => "getPrototypeOf",
            Trap::SetPrototypeOf => "setPrototypeOf",
            Trap::IsExtensible => "isExtensible",
            Trap::PreventExtensions => "preventExtensions",
            Trap::GetOwnPropertyDescriptor => "getOwnPropertyDescriptor",
            Trap::DefineProperty => "defineProperty",
            Trap::Has => "has",
            Trap::Get => "get",
            Trap::Set => "set",
            Trap::DeleteProperty => "deleteProperty",
            Trap::OwnKeys => "ownKeys",
            Trap::Apply => "apply",
            Trap::Construct => "construct",
        }
    }
}

/// The functions that end what a script does in place of [`Scope::proxy_get`] and [`Scope::proxy_set`]: they are given the target, the key, the value, what the
/// trap returned if that is something else, and the proxy.
pub struct ProxyChecks;

impl ProxyChecks {
    /// After reading, and after writing in strict code and in other.
    pub fn all() -> [crate::Native; 3] {
        let native = |f, quick| crate::Native { quick: Some(quick), ..crate::Native::function(f) };
        [native(Self::got, Self::quickly_got), native(Self::set::<true>, Self::quickly_set), native(Self::set::<false>, Self::quickly_set)]
    }

    fn quickly_got<'scope>(_: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Option<Value<'scope>> {
        let &[target, ref key, v, ..] = args else { return None };
        Scope::is_free(target.as_object()?, Scope::key_of(key)?).then_some(v)
    }

    fn got<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let &[target, ref key, v, ..] = args else { unreachable!("nobody else has it") };
        let (target, key) = target.as_object().zip(Scope::key_of(key)).expect("nobody else has it");
        a.may_give(target, key, v)
    }

    fn quickly_set<'scope>(_: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Option<Value<'scope>> {
        let &[target, ref key, _, done, ..] = args else { return None };
        (done == Value::Bool(true) && Scope::is_free(target.as_object()?, Scope::key_of(key)?)).then_some(Value::Undefined)
    }

    fn set<'scope, const STRICT: bool>(a: &mut Scope<'scope, '_>, _: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        let &[target, ref name, value, done, proxy, ..] = args else { unreachable!("nobody else has it") };
        let (target, key) = target.as_object().zip(Scope::key_of(name)).expect("nobody else has it");
        let done = a.to_boolean(done);
        if a.may_set(target, key, value, done)? || !STRICT {
            return Ok(Value::Undefined);
        }
        Err(match key {
            Key::Str(key) => a.set_failure(proxy, key),
            Key::Sym(_) => {
                let key = a.key_text(key);
                a.read_only(&key)
            }
        })
    }
}

impl<'scope> Scope<'scope, '_> {
    #[inline]
    pub(crate) fn proxy_parts(&self, o: JsObject<'scope>) -> Option<Result<(JsObject<'scope>, JsObject<'scope>), Error>> {
        if o.is_plain() { None } else { self.parts_if_proxy(o) }
    }

    #[inline(never)]
    fn parts_if_proxy(&self, o: JsObject<'scope>) -> Option<Result<(JsObject<'scope>, JsObject<'scope>), Error>> {
        match o.borrow().kind {
            ObjectKind::Proxy(p) => Some(match (p.target, p.handler) {
                (Some(t), Some(h)) => Ok((t, h)),
                _ => Err(self.throw(ErrorKind::Type, "Cannot perform operation on a revoked proxy")),
            }),
            _ => None,
        }
    }

    fn trap(&mut self, handler: JsObject<'scope>, trap: Trap) -> Result<Option<Value<'scope>>, Error> {
        self.check_stack()?;
        // Prototypes can lead in a circle through a proxy: somebody has to be able to stop that.
        self.work(1)?;
        match (self.get_named(handler.into(), trap.name())?).kind() {
            ValueKind::Undefined | ValueKind::Null => Ok(None),
            f if self.is_callable(f.into()) => Ok(Some(f.into())),
            _ => Err(self.throw(ErrorKind::Type, &alloc::format!("proxy trap '{}' is not a function", trap.name()))),
        }
    }

    pub(crate) fn key_value(&self, key: Key<'_, 'scope>) -> Value<'scope> {
        match key {
            // The same one each time, by which it is quickly known what it names.
            Key::Str(s) => self.name_text(s).into(),
            Key::Sym(s) => s.into(),
        }
    }

    /// The target and the handler of `o`, if it is a proxy that was not revoked.
    #[inline]
    pub fn proxy_of(o: JsObject<'scope>) -> Option<(JsObject<'scope>, JsObject<'scope>)> {
        if o.is_plain() {
            return None;
        }
        match o.borrow().kind {
            ObjectKind::Proxy(p) => p.target.zip(p.handler),
            _ => None,
        }
    }

    /// What a trap gets for the property that `key` names, if that takes no conversion.
    #[inline]
    pub fn trap_key(&self, key: Value<'scope>) -> Option<Value<'scope>> {
        match key.kind() {
            ValueKind::String(_) => Some(key),
            ValueKind::Symbol(_) if Self::private_key(key).is_none() => Some(key),
            ValueKind::Number(x) => crate::index_of_number(x).map(|i| self.name_text(crate::IndexText::new(i).as_str()).into()),
            _ => None,
        }
    }

    fn key_of<'k>(key: &'k Value<'scope>) -> Option<Key<'k, 'scope>>
    where
        'scope: 'k,
    {
        match key.kind() {
            ValueKind::String(s) => Some(Key::Str(ScopeLocal::get(s))),
            ValueKind::Symbol(s) => Some(Key::Sym(s)),
            _ => None,
        }
    }

    /// Whether what a trap says about the property is all right whatever it is.
    #[inline]
    fn is_free(target: JsObject<'scope>, key: Key<'_, 'scope>) -> bool {
        let named = match key {
            Key::Str(name) => !target.is_array() || name != "length",
            Key::Sym(_) => !target.has_symbols(),
        };
        named && target.is_open()
    }

    /// The property of a proxy's target that its trap has to say the truth about, if it is not configurable.
    #[inline]
    fn fixed(&mut self, target: JsObject<'scope>, key: Key<'_, 'scope>) -> Result<Option<Property<'scope>>, Error> {
        if Self::is_free(target, key) {
            return Ok(None);
        }
        Ok(self.get_own_property(target, key)?.filter(|property| !property.configurable))
    }

    fn invariant(&self, what: &str) -> Error {
        self.throw(ErrorKind::Type, &alloc::format!("proxy invariant violated: {what}"))
    }

    pub(crate) fn proxy_get_prototype_of(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>) -> Result<Option<JsObject<'scope>>, Error> {
        let Some(trap) = self.trap(handler, Trap::GetPrototypeOf)? else { return self.get_prototype_of(target) };
        let proto = match (self.call(trap, handler.into(), &[target.into()])?).kind() {
            ValueKind::Object(p) => Some(p),
            ValueKind::Null => None,
            _ => return Err(self.throw(ErrorKind::Type, "getPrototypeOf trap returned neither an object nor null")),
        };
        if self.is_extensible(target)? {
            return Ok(proto);
        }
        let target_proto = self.get_prototype_of(target)?;
        if Value::from_proto(proto) != Value::from_proto(target_proto) {
            return Err(self.invariant("getPrototypeOf of a non-extensible target must report its prototype"));
        }
        Ok(proto)
    }

    pub(crate) fn proxy_set_prototype_of(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>, proto: Option<JsObject<'scope>>) -> Result<bool, Error> {
        let Some(trap) = self.trap(handler, Trap::SetPrototypeOf)? else { return self.set_prototype_of(target, proto) };
        let r = self.call(trap, handler.into(), &[target.into(), Value::from_proto(proto)])?;
        if !self.to_boolean(r) {
            return Ok(false);
        }
        if self.is_extensible(target)? {
            return Ok(true);
        }
        let target_proto = self.get_prototype_of(target)?;
        if Value::from_proto(proto) != Value::from_proto(target_proto) {
            return Err(self.invariant("setPrototypeOf on a non-extensible target must not change its prototype"));
        }
        Ok(true)
    }

    pub(crate) fn proxy_is_extensible(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>) -> Result<bool, Error> {
        let Some(trap) = self.trap(handler, Trap::IsExtensible)? else { return self.is_extensible(target) };
        let r = self.call(trap, handler.into(), &[target.into()])?;
        let r = self.to_boolean(r);
        if r != self.is_extensible(target)? {
            return Err(self.invariant("isExtensible must report the target's extensibility"));
        }
        Ok(r)
    }

    pub(crate) fn proxy_prevent_extensions(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>) -> Result<bool, Error> {
        let Some(trap) = self.trap(handler, Trap::PreventExtensions)? else { return self.prevent_extensions(target) };
        let r = self.call(trap, handler.into(), &[target.into()])?;
        let r = self.to_boolean(r);
        if r && self.is_extensible(target)? {
            return Err(self.invariant("preventExtensions returned true but the target is still extensible"));
        }
        Ok(r)
    }

    pub(crate) fn proxy_get_own_property(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>, key: Key<'_, 'scope>) -> Result<Option<Property<'scope>>, Error> {
        let Some(trap) = self.trap(handler, Trap::GetOwnPropertyDescriptor)? else { return self.get_own_property(target, key) };
        let k = self.key_value(key);
        let result = self.call(trap, handler.into(), &[target.into(), k])?;
        if !matches!(result.kind(), ValueKind::Object(_) | ValueKind::Undefined) {
            return Err(self.throw(ErrorKind::Type, "getOwnPropertyDescriptor trap returned neither an object nor undefined"));
        }
        let target_desc = self.get_own_property(target, key)?;
        if result == Value::Undefined {
            let Some(td) = target_desc else { return Ok(None) };
            if !td.configurable {
                return Err(self.invariant("cannot report a non-configurable property as non-existent"));
            }
            if !self.is_extensible(target)? {
                return Err(self.invariant("cannot report an existing property of a non-extensible target as non-existent"));
            }
            return Ok(None);
        }
        let extensible = self.is_extensible(target)?;
        let desc = self.to_property_descriptor(result)?;
        let full = desc.complete();
        if validate(extensible, &full.into(), target_desc).is_none() {
            return Err(self.invariant("getOwnPropertyDescriptor reported an incompatible descriptor"));
        }
        if !full.configurable {
            match target_desc {
                None | Some(Property { configurable: true, .. }) => return Err(self.invariant("cannot report a configurable or missing property as non-configurable")),
                Some(td) if desc.writable == Some(false) && td.writable && matches!(td.slot, Slot::Data(_)) => {
                    return Err(self.invariant("cannot report a writable property as non-configurable and non-writable"));
                }
                _ => {}
            }
        }
        Ok(Some(full))
    }

    pub(crate) fn partial_descriptor_object(&mut self, d: &Descriptor<'scope>) -> Value<'scope> {
        let o = self.object();
        let data = o.borrow_mut(self.mc);
        if let Some(v) = d.value {
            o.set(self.mc, "value", v);
        }
        if let Some(w) = d.writable {
            o.set(self.mc, "writable", w.into());
        }
        if let Some(g) = d.get {
            o.set(self.mc, "get", g.map_or(Value::Undefined, Value::Object));
        }
        if let Some(s) = d.set {
            o.set(self.mc, "set", s.map_or(Value::Undefined, Value::Object));
        }
        if let Some(e) = d.enumerable {
            o.set(self.mc, "enumerable", e.into());
        }
        if let Some(c) = d.configurable {
            o.set(self.mc, "configurable", c.into());
        }
        drop(data);
        o.into()
    }

    pub(crate) fn proxy_define_own_property(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>, key: Key<'_, 'scope>, desc: Descriptor<'scope>) -> Result<bool, Error> {
        let Some(trap) = self.trap(handler, Trap::DefineProperty)? else { return self.define_own_property(target, key, desc) };
        let k = self.key_value(key);
        let d = self.partial_descriptor_object(&desc);
        let r = self.call(trap, handler.into(), &[target.into(), k, d])?;
        if !self.to_boolean(r) {
            return Ok(false);
        }
        let target_desc = self.get_own_property(target, key)?;
        let extensible = self.is_extensible(target)?;
        let setting_config_false = desc.configurable == Some(false);
        match target_desc {
            None => {
                if !extensible {
                    return Err(self.invariant("cannot add a property to a non-extensible target"));
                }
                if setting_config_false {
                    return Err(self.invariant("cannot define a non-configurable property that does not exist on the target"));
                }
            }
            Some(td) => {
                if validate(extensible, &desc, Some(td)).is_none() {
                    return Err(self.invariant("defineProperty is incompatible with the target's property"));
                }
                if setting_config_false && td.configurable {
                    return Err(self.invariant("cannot define a configurable target property as non-configurable"));
                }
                if matches!(td.slot, Slot::Data(_)) && !td.configurable && td.writable && desc.writable == Some(false) {
                    return Err(self.invariant("cannot make a non-configurable writable property non-writable"));
                }
            }
        }
        Ok(true)
    }

    pub(crate) fn proxy_has(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>, key: Key<'_, 'scope>) -> Result<bool, Error> {
        let Some(trap) = self.trap(handler, Trap::Has)? else { return self.has_key(target, key) };
        let k = self.key_value(key);
        let r = self.call(trap, handler.into(), &[target.into(), k])?;
        let r = self.to_boolean(r);
        if !r && let Some(td) = self.get_own_property(target, key)? {
            if !td.configurable {
                return Err(self.invariant("cannot report a non-configurable property as non-existent"));
            }
            if !self.is_extensible(target)? {
                return Err(self.invariant("cannot report a property of a non-extensible target as non-existent"));
            }
        }
        Ok(r)
    }

    pub(crate) fn proxy_get(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>, key: Key<'_, 'scope>, receiver: Value<'scope>) -> Result<Value<'scope>, Error> {
        let Some(trap) = self.trap(handler, Trap::Get)? else { return self.object_get(target, key, receiver) };
        let k = self.key_value(key);
        let v = self.call(trap, handler.into(), &[target.into(), k, receiver])?;
        self.may_give(target, key, v)
    }

    /// What a trap gave for a property of `target`, unless it may not.
    fn may_give(&mut self, target: JsObject<'scope>, key: Key<'_, 'scope>, v: Value<'scope>) -> Result<Value<'scope>, Error> {
        if let Some(td) = self.fixed(target, key)? {
            match td.slot {
                Slot::Data(x) if !td.writable && !v.same_value(x) => return Err(self.invariant("get must report the value of a non-writable, non-configurable property")),
                Slot::Accessor { get: None, .. } if v != Value::Undefined => return Err(self.invariant("get must report undefined for a non-configurable accessor without a getter")),
                _ => {}
            }
        }
        Ok(v)
    }

    pub(crate) fn proxy_set(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>, key: Key<'_, 'scope>, value: Value<'scope>, receiver: Value<'scope>) -> Result<bool, Error> {
        let Some(trap) = self.trap(handler, Trap::Set)? else { return self.object_set(target, key, value, receiver) };
        let k = self.key_value(key);
        let r = self.call(trap, handler.into(), &[target.into(), k, value, receiver])?;
        let done = self.to_boolean(r);
        self.may_set(target, key, value, done)
    }

    /// Whether a trap set a property of `target`, which is an error if it could not be.
    fn may_set(&mut self, target: JsObject<'scope>, key: Key<'_, 'scope>, value: Value<'scope>, done: bool) -> Result<bool, Error> {
        if !done {
            return Ok(false);
        }
        if let Some(td) = self.fixed(target, key)? {
            match td.slot {
                Slot::Data(x) if !td.writable && !value.same_value(x) => return Err(self.invariant("cannot change a non-writable, non-configurable property")),
                Slot::Accessor { set: None, .. } => return Err(self.invariant("cannot set a non-configurable accessor without a setter")),
                _ => {}
            }
        }
        Ok(true)
    }

    pub(crate) fn proxy_delete(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>, key: Key<'_, 'scope>) -> Result<bool, Error> {
        let Some(trap) = self.trap(handler, Trap::DeleteProperty)? else { return self.delete_property(target, key) };
        let k = self.key_value(key);
        let r = self.call(trap, handler.into(), &[target.into(), k])?;
        if !self.to_boolean(r) {
            return Ok(false);
        }
        let Some(td) = self.get_own_property(target, key)? else { return Ok(true) };
        if !td.configurable {
            return Err(self.invariant("cannot delete a non-configurable property"));
        }
        if !self.is_extensible(target)? {
            return Err(self.invariant("cannot delete a property of a non-extensible target"));
        }
        Ok(true)
    }

    pub(crate) fn proxy_own_keys(&mut self, target: JsObject<'scope>, handler: JsObject<'scope>) -> Result<Vec<PropertyKey<'scope>>, Error> {
        let Some(trap) = self.trap(handler, Trap::OwnKeys)? else { return self.own_property_keys(target) };
        let arr = self.call(trap, handler.into(), &[target.into()])?;
        if arr.as_object().is_none() {
            return Err(self.throw(ErrorKind::Type, "ownKeys trap result must be an object"));
        }
        /// So many are quickly compared with each other.
        const FEW: usize = 16;
        let list = self.list_from_array_like(arr)?;
        let mut seen = hashbrown::HashSet::new();
        let many = list.len() > FEW;
        let mut keys: Vec<PropertyKey<'scope>> = Vec::with_capacity(list.len());
        for &v in &list {
            let k = match v.kind() {
                ValueKind::String(s) => PropertyKey::String(s),
                ValueKind::Symbol(s) => PropertyKey::Symbol(s),
                _ => return Err(self.throw(ErrorKind::Type, "ownKeys trap result must contain only strings and symbols")),
            };
            let again = match (many, v.kind()) {
                (true, ValueKind::String(s)) => !seen.insert(ScopeLocal::get(s)),
                _ => keys.iter().any(|x| Self::same_key(x, &k)),
            };
            if again {
                return Err(self.throw(ErrorKind::Type, "ownKeys trap result contains duplicate entries"));
            }
            keys.push(k);
        }
        let extensible = self.is_extensible(target)?;
        if extensible && target.is_open() && !target.has_symbols() && (!target.is_array() || keys.iter().any(|k| matches!(k, PropertyKey::String(s) if &***s == "length"))) {
            return Ok(keys);
        }
        let target_keys = self.own_property_keys(target)?;
        let (mut configurable, mut fixed) = (Vec::new(), Vec::new());
        for k in target_keys {
            match self.get_own_property(target, k.key())? {
                Some(p) if !p.configurable => fixed.push(k),
                _ => configurable.push(k),
            }
        }
        if extensible && fixed.is_empty() {
            return Ok(keys);
        }
        let mut unchecked: Vec<PropertyKey<'scope>> = keys.clone();
        for k in &fixed {
            match unchecked.iter().position(|x| Self::same_key(x, k)) {
                Some(i) => _ = unchecked.remove(i),
                None => return Err(self.invariant("ownKeys must report every non-configurable key of the target")),
            }
        }
        if extensible {
            return Ok(keys);
        }
        for k in &configurable {
            match unchecked.iter().position(|x| Self::same_key(x, k)) {
                Some(i) => _ = unchecked.remove(i),
                None => return Err(self.invariant("ownKeys must report every key of a non-extensible target")),
            }
        }
        if !unchecked.is_empty() {
            return Err(self.invariant("ownKeys cannot report extra keys for a non-extensible target"));
        }
        Ok(keys)
    }

    fn same_key(a: &PropertyKey<'scope>, b: &PropertyKey<'scope>) -> bool {
        match (a, b) {
            (PropertyKey::String(x), PropertyKey::String(y)) => ***x == ***y,
            (PropertyKey::Symbol(x), PropertyKey::Symbol(y)) => crate::ScopeLocal::ptr_eq(*x, *y),
            _ => false,
        }
    }

    pub fn proxy_call(&mut self, o: JsObject<'scope>, this: Value<'scope>, args: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        if let Some(by) = o.exotic() {
            self.check_stack()?;
            return by.call(self, o, this, args);
        }
        let (target, handler) = self.proxy_parts(o).expect("a proxy")?;
        let Some(trap) = self.trap(handler, Trap::Apply)? else { return self.call(target.into(), this, args) };
        let list = self.array(args.to_vec());
        self.call(trap, handler.into(), &[target.into(), this, list.into()])
    }

    pub fn proxy_construct(&mut self, o: JsObject<'scope>, args: &[Value<'scope>], new_target: Value<'scope>) -> Result<Value<'scope>, Error> {
        if let Some(by) = o.exotic() {
            self.check_stack()?;
            return by.construct(self, o, args, new_target);
        }
        let (target, handler) = self.proxy_parts(o).expect("a proxy")?;
        let Some(trap) = self.trap(handler, Trap::Construct)? else { return self.construct(target.into(), args, new_target) };
        let list = self.array(args.to_vec());
        match (self.call(trap, handler.into(), &[target.into(), list.into(), new_target])?).kind() {
            v @ ValueKind::Object(_) => Ok(v.into()),
            _ => Err(self.throw(ErrorKind::Type, "proxy [[Construct]] must return an object")),
        }
    }
}
