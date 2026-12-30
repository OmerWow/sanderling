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
    return "secondary ok";
})()
