/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! Functions run in the realm that they were made in, whoever calls them: a page calls those of its frames.

use std::ptr;

use mozjs::context::JSContext;
use mozjs::jsapi::{GCReason, OnNewGlobalHookOption};
use mozjs::jsval::UndefinedValue;
use mozjs::realm::AutoRealm;
use mozjs::rooted;
use mozjs::rust::wrappers2::{JS_DefineProperty, JS_GC, JS_NewGlobalObject, JS_WrapValue};
use mozjs::rust::{evaluate_script, CompileOptionsWrapper, HandleObject, JSEngine, RealmOptions, Runtime, SIMPLE_GLOBAL_CLASS};

/// What the frame has. Both realms have a `name`, a `lexical` and a `where`, which say whose they are.
const FRAME: &str = r#"
var name = 'frame'; let lexical = 'frame'; const fixed = 'frame'; class Local {}
function where() { return name + lexical + fixed }
var arrow = () => name + lexical;
var object = { method() { return name + lexical }, get got() { return name + lexical }, set put(v) { this.was = v + name } };
function strict() { 'use strict'; return this === undefined ? name + lexical : 'this' }
function receiver() { return this === globalThis ? name : 'other' }
function Made() { this.by = name + lexical; }
class Base { constructor() { this.by = name } }
function nested() { return [1, 2].map(() => where()).join() }
function deep(n, f) { return n ? deep(n - 1, f) : f() }
function literal() { return [] }
function fails() { return missing }
function throws() { throw new Error(name) }
function change(v) { lexical = v; name = v }
function* generator() { while (true) yield name + lexical }
async function later(p) { const first = name; await p; log.push(first + name + lexical) }
var log = [];
var again = f => f() + name;
function apply(f, ...rest) { return f(...rest) + name }
function sum(n) { let s = 0; for (let i = 0; i < n; i++) s += name.length; return s }
var bound = where.bind(null);
globalThis
"#;

/// What the page asks: each is to be true, however often it was asked.
const CHECKS: &[(&str, &str)] = &[
    ("function", "frame.where() === 'frameframeframe'"),
    ("arrow", "frame.arrow() === 'frameframe'"),
    ("method", "frame.object.method() === 'frameframe'"),
    ("getter", "frame.object.got === 'frameframe'"),
    ("setter", "(frame.object.put = 'x', frame.object.was === 'xframe')"),
    ("strict", "(0, frame.strict)() === 'frameframe'"),
    ("receiver", "(0, frame.receiver)() === 'frame' && frame.receiver.call(null) === 'frame' && frame.receiver.call({}) === 'other'"),
    ("constructor", "new frame.Made().by === 'frameframe' && new frame.Made() instanceof frame.Made"),
    ("class", "new (frame.eval('Base'))().by === 'frame'"),
    ("extended", "(() => { class Mine extends frame.Made { constructor() { super(); this.mine = name } } const m = new Mine(); return m.by === 'frameframe' && m.mine === 'page' && m instanceof Mine })()"),
    ("extended, nothing of its own", "(() => { class Mine extends frame.Made {} const m = new Mine(); return m.by === 'frameframe' && m instanceof Mine })()"),
    ("Reflect.construct", "Reflect.construct(frame.Made, [], Array).by === 'frameframe'"),
    ("nested", "frame.nested() === 'frameframeframe,frameframeframe'"),
    ("deep", "frame.deep(20, frame.where) === 'frameframeframe'"),
    ("there and back", "frame.deep(3, () => name + frame.deep(3, () => name + frame.where())) === 'pagepageframeframeframe'"),
    ("bound", "frame.bound() === 'frameframeframe' && frame.where.bind({})() === 'frameframeframe'"),
    ("call and apply", "frame.where.call(1) === 'frameframeframe' && frame.where.apply(null, [1]) === 'frameframeframe' && Reflect.apply(frame.where, null, []) === 'frameframeframe'"),
    ("spread", "frame.where(...[1, 2]) === 'frameframeframe'"),
    ("callback of the page", "frame.again(() => name) === 'pageframe' && frame.apply((a, b) => a + b + name, 1, 2) === '3pageframe'"),
    ("callback of the frame", "[1, 2, 3].map(frame.where).join('') === 'frameframeframe'.repeat(3) && [3, 1, 2].sort((a, b) => a - b)[0] === 1"),
    ("many callbacks", "(() => { let n = 0; for (const v of Array.from({ length: 40 }, frame.arrow)) n += v === 'frameframe'; return n === 40 })()"),
    ("sort", "(() => { frame.order = frame.eval('(a, b) => name === \"frame\" ? b - a : a - b'); return [1, 3, 2].sort(frame.order).join() === '3,2,1' })()"),
    ("replace", "'aXbX'.replace(/X/g, frame.arrow) === 'aframeframebframeframe'"),
    ("proxy", "new Proxy({}, { get: frame.eval('(t, k) => name + k') }).x === 'framex'"),
    ("generator", "(() => { const g = frame.generator(); return g.next().value === 'frameframe' && Object.getPrototypeOf(g.next()) !== null && g.next().value === 'frameframe' })()"),
    ("generator in a loop", "(() => { let n = 0; for (const v of frame.generator()) if (v !== 'frameframe') return false; else if (++n > 5) return true })()"),
    ("literal", "frame.literal() instanceof frame.Array && !(frame.literal() instanceof Array) && Array.isArray(frame.literal())"),
    ("errors", "(() => { try { frame.fails() } catch (e) { return e instanceof frame.ReferenceError && !(e instanceof ReferenceError) && name === 'page' } })()"),
    ("thrown", "(() => { try { frame.throws() } catch (e) { return e.message === 'frame' && where() === 'pagepage' } })()"),
    ("thrown through", "(() => { try { frame.again(() => { throw 1 }) } catch (e) { return e === 1 && where() === 'pagepage' } })()"),
    ("eval", "frame.eval('name + lexical') === 'frameframe' && (0, eval)('name') === 'page'"),
    ("Function", "new frame.Function('return name')() === 'frame' && frame.Function('return name')() === 'frame'"),
    ("built-ins", "new frame.Array(3) instanceof frame.Array && frame.Array(1, 2) instanceof frame.Array && frame.Object.create(null) !== null"),
    ("built-in errors", "(() => { try { frame.JSON.parse('{') } catch (e) { return e instanceof frame.SyntaxError } })()"),
    ("loops", "frame.sum(50) === 250"),
    ("the page again", "where() === 'pagepage' && [] instanceof Array && name === 'page'"),
];

fn eval(cx: &mut JSContext, global: HandleObject, script: &str, out: mozjs::rust::MutableHandleValue) -> bool {
    let mut cx = AutoRealm::new_from_handle(cx, global);
    let options = CompileOptionsWrapper::new(&cx, c"test".to_owned(), 1);
    evaluate_script(&mut cx, global, script, out, options).is_ok()
}

#[test]
fn realms() {
    let engine = JSEngine::init().unwrap();
    let mut runtime = Runtime::new(engine.handle());
    let cx = runtime.cx();
    let hook = OnNewGlobalHookOption::FireOnNewGlobalHook;
    let options = RealmOptions::default();
    rooted!(&in(cx) let page = unsafe { JS_NewGlobalObject(cx, &SIMPLE_GLOBAL_CLASS, ptr::null_mut(), hook, &*options) });
    rooted!(&in(cx) let frame = unsafe { JS_NewGlobalObject(cx, &SIMPLE_GLOBAL_CLASS, ptr::null_mut(), hook, &*options) });
    rooted!(&in(cx) let mut value = UndefinedValue());
    assert!(eval(cx, frame.handle(), FRAME, value.handle_mut()));
    unsafe {
        let mut cx = AutoRealm::new_from_handle(cx, page.handle());
        assert!(JS_WrapValue(&mut cx, value.handle_mut()));
        assert!(JS_DefineProperty(&mut cx, page.handle(), c"frame".as_ptr(), value.handle(), 0));
    }
    assert!(eval(cx, page.handle(), "var name = 'page'; let lexical = 'page'; function where() { return name + lexical }", value.handle_mut()));

    // Once, then in functions that are called often enough for all kinds of machine code, which is made meanwhile.
    let mut wrong = Vec::new();
    for (what, check) in CHECKS {
        rooted!(&in(cx) let mut value = UndefinedValue());
        if !eval(cx, page.handle(), check, value.handle_mut()) || !value.is_boolean() || !value.to_boolean() {
            wrong.push(format!("{what}, once"));
        }
        let often = format!("(() => {{ const check = () => {check}; let n = 0; const end = Date.now() + 250; while (n < 300 || (n < 20000 && Date.now() < end)) {{ if (check() !== true) return false; n++ }} return true }})()");
        if !eval(cx, page.handle(), &often, value.handle_mut()) || !value.is_boolean() || !value.to_boolean() {
            wrong.push(format!("{what}, often"));
        }
    }
    // One place that calls functions of both, in all orders: what machine code keeps of the last calls is not for the other.
    let both = "(() => {
        const here = () => name, there = frame.eval('() => name'), all = [here, there, here, here, there, there, frame.where, where];
        const of = ['page', 'frame', 'page', 'page', 'frame', 'frame', 'frameframeframe', 'pagepage'];
        const call = f => f(), get = o => o.got, make = C => new C().by;
        const mine = { get got() { return name } }, Mine = function () { this.by = name };
        for (let i = 0; i < 200000; i++) {
            const k = (i * 7 + (i >> 9)) & 7;
            if (call(all[k]) !== of[k]) return false;
            if (get(k & 1 ? mine : frame.object) !== (k & 1 ? 'page' : 'frameframe')) return false;
            if (make(k & 2 ? Mine : frame.Made) !== (k & 2 ? 'page' : 'frameframe')) return false;
        }
        return frame.eval('(f, n) => { for (let i = 0; i < n; i++) { if (f() !== \"page\" || arrow() !== \"frameframe\") return false } return true }')(here, 50000);
    })()";
    if !eval(cx, page.handle(), both, value.handle_mut()) || !value.is_boolean() || !value.to_boolean() {
        wrong.push("both".into());
    }
    assert!(wrong.is_empty(), "in the wrong realm: {wrong:#?}");
    kept(cx, page.handle());
}

/// A function that is kept keeps its realm, when nothing else does.
fn kept(cx: &mut JSContext, page: HandleObject) {
    let hook = OnNewGlobalHookOption::FireOnNewGlobalHook;
    let options = RealmOptions::default();
    rooted!(&in(cx) let mut value = UndefinedValue());
    for (name, make) in [(c"arrow", "var name = 'frame'; (() => name)"), (c"plain", "let inner = 'frame'; (function () { return inner })")] {
        rooted!(&in(cx) let frame = unsafe { JS_NewGlobalObject(cx, &SIMPLE_GLOBAL_CLASS, ptr::null_mut(), hook, &*options) });
        assert!(eval(cx, frame.handle(), make, value.handle_mut()));
        let mut cx = AutoRealm::new_from_handle(cx, page);
        assert!(unsafe { JS_DefineProperty(&mut cx, page, name.as_ptr(), value.handle(), 0) });
    }
    value.set(UndefinedValue());
    for _ in 0..3 {
        unsafe { JS_GC(cx, GCReason::API) };
        assert!(eval(cx, page, "arrow() === 'frame' && plain() === 'frame'", value.handle_mut()));
        assert!(value.to_boolean(), "the realm of a function that is there is gone");
    }
}
