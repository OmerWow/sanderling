//! `%AbstractModuleSource%`: what the objects for the sources of modules have in common. No global names it; a host gets it from here.
use j8framework::{Error, ErrorKind, JsObject, ObjectKind, Property, Scope, Slot, Value};

struct Sources;

impl Sources {
    fn construct<'scope>(a: &mut Scope<'scope, '_>, _: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Err(a.throw(ErrorKind::Type, "Abstract class AbstractModuleSource not directly constructable"))
    }

    /// The kind of source `this` is, which only the host that made it knows.
    fn tag<'scope>(_: &mut Scope<'scope, '_>, _: Value<'scope>, _: &[Value<'scope>]) -> Result<Value<'scope>, Error> {
        Ok(Value::Undefined)
    }
}

/// `%AbstractModuleSource%` of the running realm.
pub fn abstract_module_source<'scope>(a: &mut Scope<'scope, '_>) -> JsObject<'scope> {
    if let Some(ctor) = *a.context.module_source_ctor.get() {
        return ctor;
    }
    let r = a.context;
    let ctor = r.named_native(a.mc, Sources::construct, "AbstractModuleSource", 0);
    if let ObjectKind::Native(n) = &mut ctor.borrow_mut(a.mc).kind {
        n.constructor = true;
    }
    let proto = a.object();
    ctor.define(a.mc, "prototype", Property { slot: Slot::Data(proto.into()), enumerable: false, writable: false, configurable: false });
    proto.define(a.mc, "constructor", Property::hidden(ctor.into()));
    let tag = r.named_native(a.mc, Sources::tag, "get [Symbol.toStringTag]", 0);
    proto.borrow_mut(a.mc).define_symbol(r.symbols.to_string_tag, Property { slot: Slot::Accessor { get: Some(tag), set: None }, enumerable: false, writable: false, configurable: true });
    r.module_source_ctor.set(a.mc, Some(ctor));
    ctor
}
