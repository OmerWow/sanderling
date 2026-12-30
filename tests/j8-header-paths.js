// Repeated guards must still observe the effects that took place between them.
(function () {
    "use strict";
    function check(got, wanted) {
        if (!Object.is(got, wanted)) throw new Error(String(got) + " != " + String(wanted));
    }

    function sum(o) { return o.a + o.b + o.c + o.d + o.e + o.f + o.g + o.h; }
    function around(o, change) {
        const v = o.a;
        change(o);
        return v + o.a;
    }
    function extend(a, b, i) {
        const before = a.length;
        b[i] = 9;
        return a.length - before;
    }
    function choose(o, flag) {
        if (o.a < 0) {
            if (flag) o.a = 4;
            return o.a < 0 ? 7 : 9;
        }
        if (flag) o.a = -1;
        return o.a < 0 ? 1 : 3;
    }
    function pair(a, b) { return a.x + b.y + a.x; }
    function keep(o) { o.a += 1; }
    const row = {a:1, b:2, c:3, d:4, e:5, f:6, g:7, h:8};
    const arr = [1, 2, 3], point = {x:2, y:3};
    for (let i = 0; i < 16384; ++i) {
        row.a = 1;
        check(sum(row), 36);
        check(around(row, keep), 3);
        row.a = i & 1 ? -1 : 2;
        check(choose(row, !!(i & 2)), [3, 7, 1, 9][i & 3]);
        check(extend(arr, arr, i % 3), 0);
        check(pair(point, point), 7);
    }
    check(extend(arr, arr, 7), 5);
    check(extend(arr, [], 10), 0);
    row.a = 1;
    check(around(row, o => { delete o.a; Object.setPrototypeOf(o, {a: 12}); }), 13);
    check(sum(row), 47);
    check(around(row, o => Object.defineProperty(o, "a", {get() { return 17; }})), 29);
    check(sum(row), 52);
    let hits = 0;
    const getter = { get y() { ++hits; delete point.x; point.x = 10; return 3; } };
    check(pair(point, getter), 15);
    check(hits, 1);
    const seen = [];
    const proxy = new Proxy({x:5,y:7}, {get(t, k) { seen.push(k); return t[k]; }});
    check(pair(proxy, proxy), 17);
    check(seen.join(""), "xyx");
    const alternating = {get a() { return hits++ & 1 ? -1 : 1; }};
    check(choose(alternating, false), 9);
    check(hits, 3);
    check(choose({a: NaN}, false), 3);
    check(choose({a: -0}, false), 3);
    function method(o, n) { return o.work(n); }
    const base = { work(n) { return this.k + n; } };
    const task = Object.create(base);
    task.k = 21;
    for (let i = 0; i < 8192; ++i) check(method(task, i), 21 + i);
    task.work = function (n) { return this.k - n; };
    check(method(task, 4), 17);
    delete task.work;
    check(method(task, 4), 25);
    let gets = 0;
    Object.defineProperty(base, "work", {get() {
        ++gets;
        this.k = -9;
        return function (n) { return this.k * n; };
    }});
    check(method(task, 4), -36);
    check(gets, 1);
    const marker = {};
    let thrown;
    try { method({get work() { throw marker; }}, 0); } catch (e) { thrown = e; }
    check(thrown, marker);
    check(method({k: 8, work: function(n) { return this.k + n; }}, 7), 15);
    return "paths ok";
})()
