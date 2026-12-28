/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this file,
 * You can obtain one at http://mozilla.org/MPL/2.0/. */
//! `document.all`: falsy, but not `undefined`.

use std::ptr;
use std::ptr::NonNull;

use mozjs::context::{JSContext, RawJSContext};
use mozjs::jsapi::{CallArgs, OnNewGlobalHookOption, Value};
use mozjs::jsval::UndefinedValue;
use mozjs::realm::AutoRealm;
use mozjs::rooted;
use mozjs::rust::wrappers2::{JS_DefineFunction, JS_NewGlobalObject};
use mozjs::rust::{
    document_all_value, evaluate_script, CompileOptionsWrapper, HandleObject, JSEngine,
    RealmOptions, Runtime, SIMPLE_GLOBAL_CLASS,
};

/// Every check runs often enough for each of the engine's tiers, with other values in between.
const SCRIPT: &str = r#"
const all = documentAll({ length: 3, 0: "html", item(i) { return this.length + i; } });
const checks = {
    truth: x => x ? 1 : 2,
    not: x => !x,
    and: x => (x && 1) === x,
    or: x => x || "other",
    type: x => typeof x,
    typeIs: x => typeof x === "undefined",
    looseNull: x => x == null,
    looseUndefined: x => undefined == x,
    looseNot: x => x != null,
    strictUndefined: x => x === undefined,
    strictVoid: x => void 0 === x,
    strictNull: x => x === null,
    strictAll: x => x === all,
    strictNotAll: x => x !== all,
    resin: x => x || x === all ? "blocked" : x,
    coalesce: x => (x ?? "none") === "none",
    chain: x => x?.length === 3,
    byDefault: x => ((y = 5) => y === 5)(x),
    destructured: x => { const { y = 7 } = { y: x }; return y === 7; },
    includes: x => [undefined, null].includes(x),
    same: x => Object.is(x, undefined),
    map: x => new Map([[undefined, 1]]).has(x),
};
const values = [undefined, null, 0, 1, "", "a", {}, false, true, NaN, () => 1, 2.5];
const expected = {
    truth: 2, not: true, and: true, or: "other", type: "undefined", typeIs: true,
    looseNull: true, looseUndefined: true, looseNot: false,
    strictUndefined: false, strictVoid: false, strictNull: false, strictAll: true, strictNotAll: false,
    resin: "blocked", coalesce: false, chain: true, byDefault: false, destructured: false,
    includes: false, same: false, map: false,
};
const wrong = [];
for (const [name, check] of Object.entries(checks)) {
    const first = values.map(check);
    for (let i = 0; i < 20000; i++) {
        const got = check(all);
        if (got !== expected[name]) { wrong.push(name + " gives " + String(got) + " at " + i); break; }
        const k = i % values.length, other = check(values[k]);
        if (!Object.is(other, first[k])) { wrong.push(name + " changed for value " + k + " at " + i); break; }
    }
}
if (checks.resin(undefined) !== undefined) wrong.push("undefined is taken for document.all");
const reads = { length: all.length === 3, index: all[0] === "html", method: all.item(1) === 4, keys: Object.keys(all).length === 3, native: isObject.call(all) };
for (const name in reads) if (!reads[name]) wrong.push("read " + name);
for (let i = 0; i < 20000; i++) if (all.item(i) !== 3 + i) { wrong.push("method at " + i); break; }
all.added = 1;
if (all.added !== 1) wrong.push("write");
if (wrong.length) throw new Error(wrong.join("; "));
"#;

#[test]
fn document_all() {
    let engine = JSEngine::init().unwrap();
    let mut runtime = Runtime::new(engine.handle());
    let context = runtime.cx();
    let options = RealmOptions::default();
    unsafe {
        rooted!(&in(context) let global = JS_NewGlobalObject(
            context,
            &SIMPLE_GLOBAL_CLASS,
            ptr::null_mut(),
            OnNewGlobalHookOption::FireOnNewGlobalHook,
            &*options,
        ));
        let mut realm = AutoRealm::new_from_handle(context, global.handle());
        let (global, context) = realm.global_and_reborrow();
        JS_DefineFunction(context, global, c"documentAll".as_ptr(), Some(make), 1, 0);
        JS_DefineFunction(context, global, c"isObject".as_ptr(), Some(is_object), 0, 0);
        rooted!(&in(context) let mut rval = UndefinedValue());
        let options = CompileOptionsWrapper::new(&context, c"test.js".to_owned(), 0);
        if evaluate_script(context, global, SCRIPT, rval.handle_mut(), options).is_err() {
            rooted!(&in(context) let mut error = UndefinedValue());
            mozjs::rust::wrappers2::JS_GetPendingException(context, error.handle_mut());
            mozjs::rust::wrappers2::JS_ClearPendingException(context);
            let text = mozjs::rust::ToString(context, error.handle());
            let text = mozjs::conversions::jsstr_to_string(context, NonNull::new(text).unwrap());
            panic!("{text}");
        }
    }
}

unsafe extern "C" fn make(context: *mut RawJSContext, argc: u32, vp: *mut Value) -> bool {
    let mut context = JSContext::from_ptr(NonNull::new(context).unwrap());
    let args = CallArgs::from_vp(vp, argc);
    rooted!(&in(context) let object = args.get(0).to_object());
    let object: HandleObject = object.handle();
    args.rval().set(document_all_value(&mut context, object));
    true
}

unsafe extern "C" fn is_object(_: *mut RawJSContext, argc: u32, vp: *mut Value) -> bool {
    let args = CallArgs::from_vp(vp, argc);
    let is = args.thisv().is_object();
    args.rval().set(mozjs::jsval::BooleanValue(is));
    true
}
