// Run in fresh realms and then change the receivers after the loop is hot.
(function () {
    "use strict";
    function check(value, expected) {
        if (!Object.is(value, expected)) {
            throw new Error("got " + String(value) + ", expected " + String(expected));
        }
    }

    function makeReader(bias) {
        return function read(item) {
            return this.scale * (item.price + bias);
        };
    }

    function total(reader, items, count) {
        let sum = 0;
        for (let i = 0; i < count; ++i)
            sum += reader.read(items[i & 3]);
        return sum;
    }

    function withCleanup(reader, items, stats) {
        try {
            return total(reader, items, 32);
        } finally {
            stats.exits++;
        }
    }

    const reader = { scale: 2, read: makeReader(1) };
    window.checkTiers = function () {
        const base = { price: 3 };
        const rows = [{ price: 1 }, { price: 2 }, Object.create(base), { price: 4 }];
        const stats = { exits: 0 };
        reader.scale = 2;
        reader.read = makeReader(1);
        check(total(reader, rows, 131072), 7 * 131072);
        check(withCleanup(reader, rows, stats), 224);

        base.price = 5;
        check(total(reader, rows, 4096), 8 * 4096);
        let reads = 0;
        Object.defineProperty(rows[1], "price", {
            get() { ++reads; return 6; },
            configurable: true
        });
        check(total(reader, rows, 4096), 10 * 4096);
        check(reads, 1024);
        reader.read = makeReader(-1);
        reader.scale = 3;
        check(total(reader, rows, 4096), 9 * 4096);
        check(reads, 2048);

        const sentinel = {};
        Object.defineProperty(rows[1], "price", { get() { throw sentinel; } });
        let caught;
        try { withCleanup(reader, rows, stats); }
        catch (error) { caught = error; }
        check(caught, sentinel);
        check(stats.exits, 2);
        const numbers = new Float64Array([0, NaN]);
        reader.scale = -1;
        reader.read = makeReader(0);
        check(reader.read({ price: numbers[0] }), -0);
        check(reader.read({ price: numbers[1] }), NaN);
        return "tiers ok";
    };
    // The executable script stays identical across loads. The very first
    // invocation must use this realm's closure and watch for a replaced
    // target, even when an earlier visit ran the other branch thousands of times.
    const visit = Number(location.pathname.slice(-1));
    const plus = i => i + visit;
    const minus = i => i - visit;
    let transform = visit & 1 ? minus : plus;
    function accumulate(count) {
        let result = 0;
        for (let i = 0; i < count; ++i) result += transform(i);
        return result;
    }
    const offset = visit & 1 ? -visit : visit;
    for (let i = 0; i < 64; ++i)
        check(accumulate(2048), 2096128 + 2048 * offset);
    transform = visit & 1 ? plus : minus;
    check(accumulate(4), 6 - 4 * offset);
    let calls = 0;
    const error = {};
    transform = i => {
        ++calls;
        if (i === 2) throw error;
        return i;
    };
    let thrown;
    try { accumulate(8); } catch (ex) { thrown = ex; }
    check(thrown, error);
    check(calls, 3);

    document.title = window.checkTiers();
}());
