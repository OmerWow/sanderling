// Warm a dense slice, then vary the bounds, receiver and result constructor.
(() => {
    "use strict";
    function check(actual, expected) {
        if (!Object.is(actual, expected)) throw Error(String(actual) + " != " + String(expected));
    }
    function cut(row, start, end) { return row.slice(start, end); }
    const token = {};
    const row = [0, token, -0, NaN, undefined, 5];
    for (let n = 0; n < 2048; ++n) {
        const copy = cut(row, 1, 5);
        check(copy.length, 4);
        check(copy[0], token);
        check(copy[1], -0);
        check(copy[2], NaN);
        check(3 in copy, true);
        check(copy[3], undefined);
        const inner = cut(copy, 1, -1);
        copy[0] = n;
        copy[1] = n;
        check(inner[0], -0);
        inner[1] = n;
        check(copy[2], NaN);
    }
    const nums = [1, 2, 3, 4];
    check(nums.slice().join(), "1,2,3,4");
    check(cut(nums, undefined, undefined).join(), "1,2,3,4");
    check(cut(nums, -2, undefined).join(), "3,4");
    check(cut(nums, -3.9, -1.1).join(), "2,3");
    check(cut(nums, NaN, Infinity).join(), "1,2,3,4");
    check(cut(nums, -Infinity, 2.8).join(), "1,2");
    check(cut(nums, Infinity, undefined).length, 0);
    check(cut(nums, 0, -Infinity).length, 0);
    check(cut(nums, 0, NaN).length, 0);
    check(cut(nums, 3, 1).length, 0);

    const sparse = [0, , , undefined];
    const proto = Object.create(Array.prototype);
    proto[1] = token;
    Object.setPrototypeOf(sparse, proto);
    const holes = cut(sparse, 1, undefined);
    check(holes.length, 3);
    check(holes[0], token);
    check(Object.prototype.hasOwnProperty.call(holes, 0), true);
    check(1 in holes, false);
    check(2 in holes, true);

    // Bounds use the original length. Copying observes changes made by coercion.
    const log = [];
    const start = { valueOf() {
        log.push("start");
        nums.push(5);
        check(cut(nums, -2, undefined).join(), "4,5");
        return -3;
    } };
    const end = { valueOf() {
        log.push("end");
        nums[1] = 20;
        delete nums[2];
        return Infinity;
    } };
    const changed = cut(nums, start, end);
    check(log.join(), "start,end");
    check(changed.join(), "20,,4");
    check(1 in changed, false);

    const source = [10, 11, 12];
    source.constructor = { get [Symbol.species]() { throw token; } };
    let caught;
    try { cut(source, 2, 1); } catch (error) { caught = error; }
    check(caught, token);
    function Result(size) {
        this.size = size;
        source[1] = 21;
    }
    source.constructor = { [Symbol.species]: Result };
    const result = cut(source, 1, 3);
    check(result instanceof Result, true);
    check(result.size, 2);
    check(result.length, 2);
    check(result[0], 21);
    check(result[1], 12);

    const keys = [];
    const wrapped = new Proxy([7, 8, 9], {
        get(target, key, receiver) {
            keys.push("get " + key);
            return Reflect.get(target, key, receiver);
        },
        has(target, key) {
            keys.push("has " + key);
            return key !== "1" && key in target;
        }
    });
    const seen = Array.prototype.slice.call(wrapped, 0, 3);
    check(keys.join(), "get length,get constructor,has 0,get 0,has 1,has 2,get 2");
    check(seen.join(), "7,,9");
    check(1 in seen, false);
    // Copy up to a leaf, across a leaf boundary and beyond a whole leaf.
    const records = [];
    for (let i = 0; i < 390; ++i) records.push({id: i});
    for (const count of [0, 1, 2, 3, 63, 127, 128, 129, 257]) {
        for (const offset of [0, 1, 125, 128]) {
            const copy = cut(records, offset, offset + count);
            const list = records.slice();
            const removed = list.splice(offset, count, token);
            check(copy.length, count);
            check(removed.length, count);
            check(list.length, records.length + 1 - count);
            check(list[offset], token);
            check(list[offset + 1], records[offset + count]);
            if (offset) check(list[offset - 1], records[offset - 1]);
            for (let i = 0; i < count; ++i) {
                check(copy[i], records[offset + i]);
                check(removed[i], records[offset + i]);
            }
            if (count) {
                copy[0] = 17;
                check(removed[0], records[offset]);
                removed[count - 1] = 23;
                check(records[offset + count - 1].id, offset + count - 1);
                check(list[offset], token);
            }
        }
    }
    const ring = [token, token, token, token];
    for (let i = 0; i < 2048; ++i) {
        const old = ring.splice(-3, 2, token, token);
        ring[1] = i;
        check(old[0], i ? i - 1 : token);
        check(old[1], token);
        old[1] = i;
        check(ring[2], token);
    }
    const mixed = [1, 2, 3, 4];
    const taken = mixed.splice({valueOf() {
        delete mixed[1];
        mixed[2] = token;
        return -3;
    }}, 2, 6, 7);
    check(0 in taken, false);
    check(taken[1], token);
    check(mixed.join(), "1,6,7,4");
    let failed;
    mixed.constructor = { get [Symbol.species]() { throw token; } };
    try { mixed.splice(1, 2); } catch (error) { failed = error; }
    check(failed, token);
    check(mixed.join(), "1,6,7,4");
    return "slice ok";
})()
