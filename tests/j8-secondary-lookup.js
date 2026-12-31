// Exercise the same site first with one shape, then with several live shapes.
(() => {
    "use strict";
    function check(actual, expected) {
        if (!Object.is(actual, expected)) throw Error(String(actual) + " != " + String(expected));
    }
    function property(row) { return row.value; }
    function method(row) { return row.measure(3); }
    function calculate(x) { return this.value + x; }
    const first = { value: 5, measure: calculate };
    const second = { before: 1, measure: calculate, value: 7 };
    const parent = { value: 9, measure: calculate };
    const third = Object.create(parent);
    third.index = 2;
    const fourth = { a: 0, b: 1, c: 2, d: 3, e: 4, value: 11, measure: calculate };
    function repeat(rows, count) {
        let sum = 0;
        for (let i = 0; i < count; ++i) {
            const row = rows[i & 3];
            sum += property(row) + method(row);
        }
        return sum;
    }
    check(repeat([first, first, first, first], 8192), 13 * 8192);
    const rows = [first, second, third, fourth];
    check(repeat(rows, 32768), 19 * 32768);
    parent.value = 13;
    check(repeat(rows, 8192), 21 * 8192);
    delete parent.value;
    check(property(third), undefined);
    Object.setPrototypeOf(third, { value: 4, measure: calculate });
    check(method(third), 7);
    let count = 0;
    Object.defineProperty(second, "value", {
        configurable: true, get() {
            ++count;
            delete this.value;
            this.measure = function (x) { return first.value - x; };
            return property(fourth);
        }
    });
    check(property(second), 11);
    check(method(second), 2);
    check(property(second), undefined);
    check(count, 1);
    const writeOnly = Object.defineProperty({}, "value", { set(v) { ++count; } });
    check(property(writeOnly), undefined);
    check(count, 1);
    const keys = [];
    const wrapped = new Proxy(first, { get(target, key, receiver) {
        keys.push(key);
        return Reflect.get(target, key, receiver);
    } });
    check(method(wrapped), 8);
    check(keys.join(), "measure,value");
    const token = {};
    Object.defineProperty(fourth, "measure", { get() { throw token; } });
    let caught;
    try { method(fourth); } catch (error) { caught = error; }
    check(caught, token);
    check(property({value: -0}), -0);
    check(property({value: NaN}), NaN);
    check(property({value: token}), token);

    // Warm both a missing lookup and a lookup through two prototypes.
    // Same-shaped holders still have their own live values.
    function distance(o) { return o.distance; }
    function invoke(o) { return o.step(2); }
    function plus(n) { return this.offset + n; }
    function minus(n) { return this.offset - n; }
    const left = { distance: 4, step: plus };
    const right = { distance: 8, step: minus };
    const absent = Object.create(null);
    const mid = Object.create(left);
    const near = Object.create(mid);
    const far = Object.create(Object.create(right));
    absent.missing = true;
    near.offset = 11;
    far.offset = 17;
    far.extra = 1;
    for (let i = 0; i < 8192; ++i) {
        const item = i & 1 ? near : far;
        check(distance(item), i & 1 ? 4 : 8);
        check(invoke(item), i & 1 ? 13 : 15);
        check(distance(absent), undefined);
    }
    right.distance = -0;
    check(distance(far), -0);
    Object.setPrototypeOf(mid, right);
    check(distance(near), -0);
    check(invoke(near), 9);
    Object.setPrototypeOf(absent, mid);
    check(distance(absent), -0);
    let reads = 0;
    Object.defineProperty(mid, "distance", {
        configurable: true,
        get() { ++reads; return this.offset; }
    });
    check(distance(near), 11);
    check(distance(far), -0);
    check(distance(absent), undefined);
    check(reads, 2);
    delete mid.distance;
    delete right.distance;
    check(distance(near), undefined);
    const trap = new Proxy({}, { get(target, key, receiver) {
        check(receiver, near);
        check(key, "distance");
        ++reads;
        throw token;
    } });
    Object.setPrototypeOf(mid, trap);
    caught = null;
    try { distance(near); } catch (error) { caught = error; }
    check(caught, token);
    check(reads, 3);
    Object.setPrototypeOf(mid, null);
    check(distance(near), undefined);

    // Pass the same call site from one target through several to saturation.
    function run(fn, n) { return fn(n); }
    function adder(delta) { return n => n + delta; }
    const targets = [adder(1), n => n + 2, n => n + 3, n => n + 4, n => n + 5, adder(6)];
    for (let width = 1; width <= targets.length; ++width) {
        for (let n = 0; n < 4096; ++n) {
            const which = n % width;
            check(run(targets[which], n), n + which + 1);
        }
    }
    check(run(Math.floor, 2.25), 2);
    check(run(plus.bind(near), 3), 14);
    check(run(function () { return arguments.length; }, 1), 1);
    caught = null;
    try { run(() => { throw token; }, 1); } catch (error) { caught = error; }
    check(caught, token);
    check(run(targets[0], 2), 3);
    return "secondary ok";
})()
