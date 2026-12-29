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
    document.title = window.checkTiers();
}());
