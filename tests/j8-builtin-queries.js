// The same hot call sites must respect new methods, keys and receivers.
(function () {
    "use strict";
    function check(value, expected) {
        if (!Object.is(value, expected)) throw new Error("expected " + String(expected) + ", got " + String(value));
    }
    function forwarded(f, row, key) { return f.call(row, key); }
    function own(row, key) { return row.hasOwnProperty(key); }
    function staticOwn(f, row, key) { return f(row, key); }
    function count(row) {
        let total = 0;
        for (const name in row)
            if (Object.prototype.hasOwnProperty.call(row, name)) total += row[name];
        return total;
    }
    function lookup(map, key) { return map.has(key) ? map.get(key) : -1; }
    function member(set, key) { return set.has(key); }
    function array(f, value) { return f(value); }

    const f = Object.prototype.hasOwnProperty;
    const base = { inherited: 7 };
    const row = Object.create(base);
    row.a = 3;
    row.b = 5;
    const map = new Map([[NaN, 3], [-0, 5]]);
    const set = new Set([row, NaN, -0]);
    const list = [1, 2];
    for (let i = 0; i < 16384; ++i) {
        const key = i & 1 ? "a" : "b";
        check(forwarded(f, row, key), true);
        check(own(row, "inherited"), false);
        check(staticOwn(Object.hasOwn, row, key), true);
        check(count(row), 8);
        check(lookup(map, i & 1 ? NaN : 0), i & 1 ? 3 : 5);
        check(member(set, row), true);
        check(array(Array.isArray, list), true);
    }
    delete row.b;
    check(forwarded(f, row, "b"), false);
    check(count(row), 3);
    Object.defineProperty(row, "inherited", {value: 9, enumerable: true});
    check(own(row, "inherited"), true);
    check(count(row), 12);
    const symbol = Symbol();
    row[symbol] = undefined;
    check(staticOwn(Object.hasOwn, row, symbol), true);
    check(forwarded(f, [1,,3], 1), false);
    check(forwarded(f, list, "length"), true);
    check(forwarded(f, "abc", 1), true);
    let log = "";
    const key = { toString() { log += "k"; return "a"; } };
    const proxy = new Proxy(row, {
        getOwnPropertyDescriptor(o, name) {
            log += "p";
            return Object.getOwnPropertyDescriptor(o, name);
        }
    });
    check(forwarded(f, proxy, key), true);
    check(log, "kp");
    let intercepted = 0;
    Object.defineProperty(f, "call", {
        configurable: true,
        get() { ++intercepted; return function (o, k) { return this === f ? o[k] : 0; }; }
    });
    try { check(forwarded(f, row, "a"), 3); }
    finally { delete f.call; }
    check(intercepted, 1);
    check(forwarded(f, row, "a"), true);
    check(forwarded(function (k) { return this[k]; }, row, "a"), 3);
    row.hasOwnProperty = function (k) { return this[k]; };
    check(own(row, "a"), 3);
    check(staticOwn((o, k) => o[k], row, "a"), 3);
    const sentinel = {};
    try { forwarded(f, row, {toString() { throw sentinel; }}); throw new Error("missing exception"); }
    catch (err) { check(err, sentinel); }
    set.delete(row);
    check(member(set, row), false);
    check(member(set, NaN), true);
    check(member(set, 0), true);
    map.delete(NaN);
    check(lookup(map, NaN), -1);
    map.set(0, -0);
    check(lookup(map, -0), -0);
    map.get = () => 17;
    check(lookup(map, 0), 17);
    check(lookup({has() { return true; }, get() { return 12; }}, 0), 12);
    set.has = () => "changed";
    check(member(set, 0), "changed");
    check(array(Array.isArray, new Proxy(list, {})), true);
    check(array(Array.isArray, {}), false);
    check(array(() => 19, list), 19);
    return "queries ok";
}());
