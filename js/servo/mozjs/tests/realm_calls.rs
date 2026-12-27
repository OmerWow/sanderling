/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! A function runs in the realm it was made in, whoever calls it: a page and its frames of the same origin call each other's functions.

use std::ptr;

use mozjs::context::JSContext;
use mozjs::jsapi::OnNewGlobalHookOption;
use mozjs::jsval::{ObjectValue, UndefinedValue};
use mozjs::realm::AutoRealm;
use mozjs::rooted;
use mozjs::rust::wrappers2::{JS_DefineProperty, JS_NewGlobalObject};
use mozjs::rust::{
    evaluate_script, CompileOptionsWrapper, HandleObject, JSEngine, RealmOptions, Runtime,
    SIMPLE_GLOBAL_CLASS,
};

/// What both realms have, each its own.
const BOTH: &str = "
    let word = who;
    const Ours = Array, OurObject = Object, OurError = TypeError;
    // Of the realm that this function is in, whichever calls it: nothing if all is as it should be.
    function notify(...given) {
        if (word !== who || globalThis.who !== who) return 'variables';
        if ([].constructor !== Ours || given.constructor !== Ours) return 'array';
        if (({}).constructor !== OurObject) return 'object';
        if ((() => 1).constructor !== notify.constructor) return 'function';
        if (/a/.exec('a').constructor !== Ours) return 'match';
        if (Array.from('ab').constructor !== Ours || [1].map(x => x).constructor !== Ours) return 'list';
        try { null.x } catch (e) { if (!(e instanceof OurError)) return 'error'; }
        return who;
    }
    function sloppy() { return this === globalThis ? who : 'this'; }
    function fails() { undefined.x; }
    function count(n) { return n + (word === who ? 1 : NaN); }
    class Made {
        constructor(x) { this.x = x; this.from = notify(); this.list = []; }
        get got() { return notify(); }
        set got(v) { this.set = notify() + v; }
        plus(n) { return count(n); }
        static { this.first = notify(); }
    }
    function Old(x) { this.x = x; this.from = notify(); }
    const thing = {
        get got() { return notify(); },
        set got(v) { thing.set = notify() + v; },
        [Symbol.toPrimitive]() { return notify(); },
        toJSON() { return notify(); },
        *[Symbol.iterator]() { yield notify(); yield [].constructor === Ours; return 3; },
    };
    function* steps() { let given = yield notify(); while (true) given = yield notify() + given; }
    async function waits(p) { await p; return notify(); }
    var api = { notify, sloppy, fails, count, Made, Old, thing, steps, waits, bound: notify.bind(null), Array, TypeError, Object, Promise, Map, Function, globalThis };
";

/// Whether all is in order in the realm that runs this with the other one's functions as `other`. The value is what is wrong.
const ASKS: &str = "
    function ask(other, name) {
        const wrong = [];
        const is = (what, a, b) => { if (!Object.is(a, b)) wrong.push(what + ': ' + String(a)); };
        const { notify, sloppy, fails, count, Made, Old, thing, steps, bound } = other;
        const here = () => notify !== globalThis.notify && word === who && [].constructor === Array;
        is('call', notify(1), name);
        is('method', other.notify(), name);
        is('receiver', sloppy(), name);
        is('bound', bound(), name);
        is('of call', notify.call(null, 1), name);
        is('of apply', notify.apply(null, [1, 2]), name);
        is('spread', notify(...[1, 2]), name);
        is('Reflect.apply', Reflect.apply(notify, null, [1]), name);
        is('Reflect.construct', Reflect.construct(Old, [4]).from, name);
        const made = new Made(3);
        is('class', made.from + made.x + Made.first, name + 3 + name);
        is('field of a class', made.list.constructor, other.Array);
        is('new', new Old(5).from, name);
        is('getter', made.got + thing.got, name + name);
        made.got = 1; thing.got = 2;
        is('setter', made.set + thing.set, name + 1 + name + 2);
        class Mine extends Made { constructor() { super(7); this.mine = []; } }
        const mine = new Mine();
        is('super', mine.from + mine.x + mine.got, name + 7 + name);
        is('field of a class here', mine.mine.constructor, Array);
        class Plain extends Made {}
        is('parent of a class without a constructor', new Plain(8).from + new Plain(8).x, name + 8);
        is('text', `${thing}`, name);
        is('JSON', JSON.stringify([thing]), JSON.stringify([name]));
        is('for of', [...thing].join(), name + ',true');
        const run = steps();
        is('generator', run.next().value + run.next('a').value, name + name + 'a');
        is('result of a generator', Object.getPrototypeOf(run.next()), other.Object.prototype);
        for (const f of [fails, () => fails(), () => [1].map(fails), () => new other.Array(-1)]) {
            let error;
            try { f() } catch (e) { error = e }
            if (![other.TypeError, other.globalThis.RangeError].some(E => error instanceof E)) wrong.push('error ' + f);
        }
        is('callback of ours', [1].map(notify)[0], name);
        is('sort', [2, 1].sort((a, b) => (notify() === name ? a - b : 0)).join(), '1,2');
        is('replace', 'a'.replace(/a/, notify), name);
        is('list of ours', [1].map(notify).constructor, Array);
        is('function of the engine', other.Array(3).constructor, other.Array);
        is('constructor of the engine', new other.Array(3).constructor, other.Array);
        is('method of the engine', other.Array.prototype.map.call([1], x => x).constructor, other.Array);
        is('list of the other', other.Array.of(1).map(x => x).constructor, other.Array);
        is('ours with a list of the other', [].map.call(other.Array.of(1), x => x).constructor, Array);
        is('keys', other.Object.keys({ a: 1 }).constructor, other.Array);
        is('keys through call', other.Object.keys.call(null, { a: 1 }).constructor, other.Array);
        is('code', other.Function('return who')(), name);
        is('code of eval', (0, other.globalThis.eval)('word'), name);
        is('proxy', new Proxy({}, { get: notify }).x, name);
        is('reduce', new other.Map([[1, 2]]).size, 1);
        is('here', here(), true);
        return wrong.join('; ');
    }
    // So often that it is compiled, and what it calls too.
    function often(other, name) {
        const { count, notify, Made } = other;
        let n = 0, wrong = 0;
        const made = new Made(1), each = [1, 2, 3];
        for (let i = 0; i < 60000; i++) {
            n = count(n);
            n = made.plus(n);
            each.forEach(() => { n = count(n); });
            if (i % 16 === 0) {
                if (made.got !== name || notify(i) !== name || new Made(i).from !== name) wrong++;
                if (globalThis.notify() !== who || word !== who || [].constructor !== Array) wrong++;
            }
        }
        return n === 300000 ? wrong : NaN;
    }
    // Now this one's functions, now the other's, at the same places.
    function turns(other, name) {
        const all = [api, other], names = [who, name];
        let wrong = 0;
        for (let i = 0; i < 60000; i++) {
            const { notify, count, Made, thing } = all[i & 1], is = names[i & 1];
            if (count(i) !== i + 1) wrong++;
            if (i % 8 < 2 && (notify() !== is || new Made(i).from !== is || thing.got !== is || [i].map(notify)[0] !== is)) wrong++;
        }
        return wrong;
    }
    // Each calls the other, back and forth.
    function pingpong(other, n) { return word !== who ? 'lost' : n === 0 ? who : other.pingpong(api, n - 1); }
    api.pingpong = pingpong;
";

fn text(cx: &mut JSContext, global: HandleObject, script: &str) -> String {
    let mut cx = AutoRealm::new_from_handle(cx, global);
    let script = format!("String({script})");
    rooted!(&in(cx) let mut value = UndefinedValue());
    let options = CompileOptionsWrapper::new(&cx, c"test".to_owned(), 1);
    evaluate_script(&mut cx, global, &script, value.handle_mut(), options).expect(&script);
    unsafe {
        let text = ptr::NonNull::new(value.to_string()).unwrap();
        mozjs::conversions::jsstr_to_string(&cx, text)
    }
}

#[test]
fn a_function_runs_in_its_own_realm() {
    let engine = JSEngine::init().unwrap();
    let mut runtime = Runtime::new(engine.handle());
    let cx = runtime.cx();
    let hook = OnNewGlobalHookOption::FireOnNewGlobalHook;
    let class = &SIMPLE_GLOBAL_CLASS;
    let options = RealmOptions::default();
    unsafe {
        rooted!(&in(cx) let page =
            JS_NewGlobalObject(cx, class, ptr::null_mut(), hook, &*options));
        rooted!(&in(cx) let frame =
            JS_NewGlobalObject(cx, class, ptr::null_mut(), hook, &*options));
        for (own, other, name) in [(&page, &frame, "page"), (&frame, &page, "frame")] {
            let mut cx = AutoRealm::new_from_handle(cx, own.handle());
            rooted!(&in(cx) let value = ObjectValue(other.get()));
            assert!(JS_DefineProperty(&mut cx, own.handle(), c"across".as_ptr(), value.handle(), 0));
            for script in [&format!("var who = '{name}'"), BOTH, ASKS] {
                rooted!(&in(cx) let mut value = UndefinedValue());
                let options = CompileOptionsWrapper::new(&cx, c"test".to_owned(), 1);
                evaluate_script(&mut cx, own.handle(), script, value.handle_mut(), options).unwrap();
            }
        }
        for (own, name) in [(&page, "frame"), (&frame, "page")] {
            let own = own.handle();
            let ask = format!("ask(across.api, '{name}')");
            assert_eq!(text(cx, own, &ask), "", "from the {name}'s other");
            for what in ["often", "turns"] {
                assert_eq!(text(cx, own, &format!("{what}(across.api, '{name}')")), "0", "{what}");
            }
            // Once more with what was noted and compiled since.
            for _ in 0..20 {
                assert_eq!(text(cx, own, &ask), "", "again");
            }
            assert_eq!(text(cx, own, "pingpong(across.api, 101)"), name);
            assert_eq!(text(cx, own, "pingpong(across.api, 100) === who"), "true");
            // It ends as any other call without an end does.
            let deep = "(() => { try { return pingpong(across.api, 1e9) } catch (e) { return e.name } })()";
            assert_eq!(text(cx, own, deep), "RangeError");
            assert_eq!(text(cx, own, "notify() === who"), "true");
        }
    }
}
