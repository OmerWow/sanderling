//! Objects like those of a page, whose handlers look at their prototype: what is found by a short way is what the handler gives.

use ::std::ptr;
use mozjs::glue::{CreateProxyHandler, GetProxyPrivate, NewProxyObject, ProxyTraps, SetProxyPrivate};
use mozjs::jsapi as j;
use mozjs::jsapi::js::GetStaticPrototype;
use mozjs::jsapi::{CallArgs, JSContext as Raw, JSObject, OnNewGlobalHookOption, Value};
use mozjs::jsval::{Int32Value, ObjectValue, UndefinedValue};
use mozjs::realm::AutoRealm;
use mozjs::rooted;
use mozjs::rust::wrappers2 as w;
use mozjs::rust::{evaluate_script, CompileOptionsWrapper, JSEngine, RealmOptions, Runtime, SIMPLE_GLOBAL_CLASS};

type O = j::Handle<*mut JSObject>;
type I = j::Handle<j::jsid>;

unsafe fn expando(proxy: O) -> *mut JSObject {
    let mut v = UndefinedValue();
    GetProxyPrivate(*proxy.ptr, &mut v);
    if v.is_undefined() { ptr::null_mut() } else { v.to_object() }
}
unsafe fn h<T>(v: &T) -> j::Handle<T> {
    j::Handle::from_marked_location(v)
}
fn index(id: I) -> Option<i32> {
    let id = unsafe { *id.ptr };
    id.is_int().then(|| id.to_int())
}
unsafe extern "C" fn get(cx: *mut Raw, proxy: O, receiver: j::Handle<Value>, id: I, vp: j::MutableHandle<Value>) -> bool {
    if let Some(i) = index(id) {
        vp.ptr.write(if i < 5 { Int32Value(i * 100) } else { UndefinedValue() });
        if i < 5 { return true; }
    } else {
        let e = expando(proxy);
        if !e.is_null() {
            let mut has = false;
            if !j::JS_HasPropertyById(cx, h(&e), id, &mut has) { return false; }
            if has { return j::JS_ForwardGetPropertyTo(cx, h(&e), id, receiver, vp); }
        }
    }
    let proto = GetStaticPrototype(*proxy.ptr);
    if !proto.is_null() {
        let mut has = false;
        if !j::JS_HasPropertyById(cx, h(&proto), id, &mut has) { return false; }
        if has { return j::JS_ForwardGetPropertyTo(cx, h(&proto), id, receiver, vp); }
    }
    // What has such a name.
    let id = *id.ptr;
    vp.ptr.write(if id.is_symbol() { UndefinedValue() } else { Int32Value(-7) });
    true
}
unsafe extern "C" fn descriptor(cx: *mut Raw, proxy: O, id: I, desc: j::MutableHandle<j::PropertyDescriptor>, none: *mut bool) -> bool {
    *none = true;
    let e = expando(proxy);
    e.is_null() || j::JS_GetOwnPropertyDescriptorById(cx, h(&e), id, desc, none)
}
unsafe extern "C" fn define(cx: *mut Raw, proxy: O, id: I, desc: j::Handle<j::PropertyDescriptor>, r: *mut j::ObjectOpResult) -> bool {
    let mut e = expando(proxy);
    if e.is_null() {
        let null = ptr::null_mut();
        e = j::JS_NewObjectWithGivenProto(cx, ptr::null(), h(&null));
        SetProxyPrivate(*proxy.ptr, &ObjectValue(e));
    }
    j::JS_DefinePropertyById(cx, h(&e), id, desc, r)
}
unsafe extern "C" fn delete(cx: *mut Raw, proxy: O, id: I, r: *mut j::ObjectOpResult) -> bool {
    (*r).code_ = 0;
    let e = expando(proxy);
    e.is_null() || j::JS_DeletePropertyById(cx, h(&e), id, r)
}
unsafe extern "C" fn keys(_: *mut Raw, _: O, _: j::MutableHandleIdVector) -> bool {
    true
}
unsafe extern "C" fn ordinary(_: *mut Raw, proxy: O, is: *mut bool, proto: j::MutableHandle<*mut JSObject>) -> bool {
    *is = true;
    proto.ptr.write(GetStaticPrototype(*proxy.ptr));
    true
}
unsafe extern "C" fn asked(_: *mut Raw, proxy: O, proto: j::MutableHandle<*mut JSObject>) -> bool {
    proto.ptr.write(GetStaticPrototype(*proxy.ptr));
    true
}
unsafe extern "C" fn prevent(_: *mut Raw, _: O, r: *mut j::ObjectOpResult) -> bool {
    (*r).code_ = 1;
    true
}
unsafe extern "C" fn extensible(_: *mut Raw, _: O, is: *mut bool) -> bool {
    *is = true;
    true
}

/// `make(proto, slow)`: a slow one names no prototype to the engine.
unsafe extern "C" fn make(cx: *mut Raw, argc: u32, vp: *mut Value) -> bool {
    static HANDLERS: ::std::sync::OnceLock<[usize; 2]> = ::std::sync::OnceLock::new();
    let handlers = HANDLERS.get_or_init(|| {
        [false, true].map(|slow| {
            let mut t: ProxyTraps = ::std::mem::zeroed();
            t.get = Some(get);
            t.getOwnPropertyDescriptor = Some(descriptor);
            t.defineProperty = Some(define);
            t.delete_ = Some(delete);
            t.ownPropertyKeys = Some(keys);
            t.getPrototypeIfOrdinary = Some(ordinary);
            t.getPrototype = slow.then_some(asked as _);
            t.preventExtensions = Some(prevent);
            t.isExtensible = Some(extensible);
            CreateProxyHandler(&t, ptr::null()) as usize
        })
    });
    let args = CallArgs::from_vp(vp, argc);
    let slow = args.get(1).to_boolean();
    let nothing = UndefinedValue();
    let o = NewProxyObject(cx, handlers[usize::from(slow)] as *const _, h(&nothing), args.get(0).to_object(), ptr::null(), false);
    args.rval().set(ObjectValue(o));
    true
}
/// A getter of the page: the number that `this` has.
unsafe extern "C" fn number(cx: *mut Raw, argc: u32, vp: *mut Value) -> bool {
    let args = CallArgs::from_vp(vp, argc);
    let this = args.thisv();
    if !this.is_object() {
        args.rval().set(Int32Value(-1));
        return true;
    }
    let o = this.to_object();
    j::JS_GetProperty(cx, h(&o), c"id".as_ptr(), args.rval())
}

#[test]
fn a_short_way_gives_the_same() {
    let engine = JSEngine::init().unwrap();
    let mut runtime = Runtime::new(engine.handle());
    let cx = runtime.cx();
    let seeds = ::std::env::var("SEEDS").unwrap_or_else(|_| "1,20".into());
    unsafe {
        let options = RealmOptions::default();
        rooted!(&in(cx) let global = w::JS_NewGlobalObject(cx, &SIMPLE_GLOBAL_CLASS, ptr::null_mut(), OnNewGlobalHookOption::FireOnNewGlobalHook, &*options));
        let mut realm = AutoRealm::new_from_handle(cx, global.handle());
        let cx = &mut realm;
        for (name, f) in [(c"make", make as unsafe extern "C" fn(*mut Raw, u32, *mut Value) -> bool), (c"number", number)] {
            w::JS_DefineFunction(cx, global.handle(), name.as_ptr(), Some(f), 0, 0);
        }
        let (from, to) = seeds.split_once(',').unwrap();
        for seed in from.parse::<u32>().unwrap()..to.parse().unwrap() {
            rooted!(&in(cx) let mut v = UndefinedValue());
            let options = CompileOptionsWrapper::new(cx, c"front.js".to_owned(), 1);
            let source = if seed % 2 == 0 { include_str!("front.js") } else { include_str!("front_hot.js") }.replace("SEED", &seed.to_string());
            assert!(evaluate_script(cx, global.handle(), &source, v.handle_mut(), options).is_ok(), "{seed}");
            assert!(v.is_int32() || v.is_double(), "seed {seed}: {}", if v.is_string() { mozjs::conversions::jsstr_to_string(cx, ptr::NonNull::new(v.to_string()).unwrap()) } else { "?".into() });
            if seed % 3 == 0 {
                w::JS_GC(cx, j::GCReason::API);
            }
        }
    }
}
