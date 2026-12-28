/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! `collect_early` drops garbage, keeps what is in use, and does nothing while a script runs.

use std::ptr;

use mozjs::context::JSContext;
use mozjs::jsapi::{CallArgs, JSContext as RawJSContext, JSGCParamKey, OnNewGlobalHookOption, Value};
use mozjs::jsval::{BooleanValue, UndefinedValue};
use mozjs::realm::AutoRealm;
use mozjs::rooted;
use mozjs::rust::wrappers2::{JS_DefineFunction, JS_GetGCParameter, JS_NewGlobalObject};
use mozjs::rust::{
    collect_early, evaluate_script, is_collection_nearly_due, CompileOptionsWrapper, JSEngine, RealmOptions, Runtime,
    SIMPLE_GLOBAL_CLASS,
};

unsafe extern "C" fn collect(cx: *mut RawJSContext, argc: u32, vp: *mut Value) -> bool {
    let mut cx = JSContext::from_ptr(ptr::NonNull::new(cx).unwrap());
    let args = CallArgs::from_vp(vp, argc);
    args.rval().set(BooleanValue(collect_early(&mut cx)));
    true
}

#[test]
fn early() {
    let engine = JSEngine::init().unwrap();
    let mut runtime = Runtime::new(engine.handle());
    let context = runtime.cx();
    unsafe {
        rooted!(&in(context) let global = JS_NewGlobalObject(context, &SIMPLE_GLOBAL_CLASS, ptr::null_mut(), OnNewGlobalHookOption::FireOnNewGlobalHook, &*RealmOptions::default()));
        let mut realm = AutoRealm::new_from_handle(context, global.handle());
        let (global, context) = realm.global_and_reborrow();
        assert!(!JS_DefineFunction(context, global, c"collect".as_ptr(), Some(collect), 0, 0).is_null());
        assert!(!is_collection_nearly_due(context));

        let options = CompileOptionsWrapper::new(context, c"early.js".to_owned(), 1);
        rooted!(&in(context) let mut rval = UndefinedValue());
        let first = "var kept = Array.from({ length: 1000 }, (_, i) => ({ i, text: `number ${i}` })); if (collect()) throw 1; 1";
        evaluate_script(context, global, first, rval.handle_mut(), options).unwrap();
        let make_garbage = |context: &mut JSContext| {
            let options = CompileOptionsWrapper::new(context, c"early.js".to_owned(), 1);
            rooted!(&in(context) let mut rval = UndefinedValue());
            evaluate_script(context, global, "for (let i = 0; i < 2000; i++) globalThis.last = { i }; 1", rval.handle_mut(), options).unwrap();
        };
        // Little at a time: what makes a collection due would start it within the script.
        let mut rounds = 0;
        while !is_collection_nearly_due(context) {
            make_garbage(context);
            rounds += 1;
            assert!(rounds < 10000);
        }
        let before = JS_GetGCParameter(context, JSGCParamKey::JSGC_BYTES);
        assert!(collect_early(context));
        assert!(!is_collection_nearly_due(context));
        // The room is kept, and as much garbage again fits into it.
        for _ in 0..rounds - 1 {
            make_garbage(context);
        }
        assert!(!is_collection_nearly_due(context));
        let after = JS_GetGCParameter(context, JSGCParamKey::JSGC_BYTES);
        assert!(after < before + before / 4, "{before} {after} after {rounds} rounds");

        let options = CompileOptionsWrapper::new(context, c"early.js".to_owned(), 1);
        rooted!(&in(context) let mut rval = UndefinedValue());
        evaluate_script(context, global, "if (kept.some((o, i) => o.i !== i || o.text !== `number ${i}`)) throw 1; 1", rval.handle_mut(), options).unwrap();
    }
}
