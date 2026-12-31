// Exercise identity through both a method call and a saved function.
(() => {
    "use strict";
    function method(a, b) { return Object.is(a, b); }
    function invoke(fn, a, b) { return fn(a, b); }
    function check(ok, message) { if (!ok) throw new Error(message); }
    const same = Object.is;
    const marker = {};
    const sym = Symbol("token");
    const cases = [
        [NaN, 0/0, true], [NaN, -NaN, true], [NaN, 0, false],
        [0, -0, false], [-0, -0, true], [Infinity, Infinity, true],
        [1, true, false], [false, null, false], [undefined, undefined, true],
        [null, undefined, false], [null, null, true],
        [marker, marker, true], [marker, {}, false], [sym, sym, true],
        [sym, Symbol("token"), false], [Symbol.for("a"), Symbol.for("a"), true],
        ["a".repeat(64), Array(65).join("a"), true], ["x", "y", false],
        [12345678901234567890123n, BigInt("12345678901234567890123"), true],
        [1n, 1, false], [1n, 2n, false], [-1n, -1n, true],
        [new Number(0), new Number(0), false], [document.all, undefined, false],
        [document.all, document.all, true]
    ];
    for (let i = 0; i < 16000; ++i) {
        check(method(i, i), "warm true");
        check(!invoke(same, i, i + 1), "warm false");
    }
    for (let n = 0; n < 160; ++n) {
        for (const [a, b, result] of cases) {
            check(method(a,b) === result, "method");
            check(method(b,a) === result, "swapped");
            check(invoke(same,a,b) === result, "indirect");
            check(invoke(same,b,a) === result, "indirect swapped");
        }
    }
    check(Object.is() && Object.is(undefined) && !Object.is(null), "arity");
    let extra = 0;
    check(Object.is(0,0,++extra) && extra === 1, "extra argument");
    const original = Object.getOwnPropertyDescriptor(Object, "is");
    let calls = 0;
    try {
        Object.is = function(x, y) { calls++; return this === Object && x === y ? marker : false; };
        check(method(1,1) === marker && calls === 1, "replaced");
        check(invoke((x,y) => x + y,1,2) === 3, "different callee");
        Object.defineProperty(Object, "is", {get() { throw marker; }, configurable:true});
        let caught;
        try { method(1,1); } catch (e) { caught = e; }
        check(caught === marker, "getter");
    } finally {
        Object.defineProperty(Object, "is", original);
    }
    const other = new Proxy(same, {apply(target, that, args) {
        calls++;
        return target(...args) ? "proxy" : 42;
    }});
    check(invoke(other, NaN, NaN) === "proxy" && calls === 2, "proxy");
    check(method(NaN,NaN) && !method(0,-0), "restored");
    return "same value ok";
})()
