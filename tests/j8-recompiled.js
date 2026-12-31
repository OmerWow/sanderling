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

    function digits(row) {
        return row.a * 1000 + row.b * 100 + row.c * 10 + row.d;
    }

    function checkLocations() {
        const proto = { b: 7 };
        const row = Object.create(proto);
        row.a = 1;
        row.b = 2;
        row.c = 3;
        row.d = 4;
        let sum = 0;
        for (let i = 0; i < 131072; ++i) sum += digits(row);
        check(sum, 1234 * 131072);
        delete row.b;
        check(digits(row), 1734);
        row.b = 8;
        check(digits(row), 1834);
        const other = { d: 1, c: 2, b: 3, a: 4 };
        check(digits(other), 4321);
        let calls = 0;
        Object.defineProperty(row, "a", {
            get() {
                ++calls;
                delete this.b;
                this.c = 5;
                return digits(other) - 4319;
            }
        });
        check(digits(row), 2754);
        check(calls, 1);
        const log = [];
        const proxy = new Proxy(other, {get(target, key) {
            log.push(key);
            return target[key];
        }});
        check(digits(proxy), 4321);
        check(log.join(""), "abcd");
        check(digits(other), 4321);
    }
    checkLocations();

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

    // Enter an arm that earlier visits and the initial warmup never took.
    // The getter changes after the call becomes hot and finally runs even
    // when the value conversion below throws.
    let exits = 0;
    function select(item, enabled) {
        try {
            if (enabled) return +item.adjustment;
            return item.base + 1;
        } finally {
            ++exits;
        }
    }
    const ticket = { base: 5, adjustment: "17" };
    for (let i = 0; i < 65536; ++i)
        check(select(ticket, false), 6);
    let extraExits = 0;
    if (visit >= 2) {
        check(select(ticket, true), 17);
        let reads = 0;
        Object.defineProperty(ticket, "adjustment", {
            get() {
                if (++reads === 2049) return { valueOf() { throw error; } };
                return reads & 1 ? "-0" : visit;
            }
        });
        for (let i = 1; i <= 2048; ++i)
            check(select(ticket, true), i & 1 ? -0 : visit);
        let raised;
        try { select(ticket, true); } catch (ex) { raised = ex; }
        check(raised, error);
        check(reads, 2049);
        extraExits = 2050;
    }
    check(select(ticket, false), 6);
    check(exits, 65537 + extraExits);

    // Span several 64-instruction words. On the next page the cached
    // branch is cold for the first calls, then enters again with a new
    // prototype and a different closure. The last case is reached late.
    const inherited = { value: 30 + visit };
    const packet = Object.create(inherited);
    packet.read = function (n) { return n + visit; };
    function dispatch(mode, row) {
        switch (mode) {
        case 0: return row.read(1) + row.value;
        case 1: return row.read(2) + row.value;
        case 2: return row.read(3) + row.value;
        case 3: return row.read(4) + row.value;
        case 4: return row.read(5) + row.value;
        case 5: return row.read(6) + row.value;
        case 6: return row.read(7) + row.value;
        case 7: return row.read(8) + row.value;
        case 8: return row.read(9) + row.value;
        case 9: return row.read(10) + row.value;
        case 10: return row.read(11) + row.value;
        case 11: return row.read(12) + row.value;
        default: return row.read(row.value);
        }
    }
    const primary = visit % 2 ? 11 : 0;
    for (let i = 0; i < 32768; ++i)
        check(dispatch(primary, packet), 31 + primary + 2 * visit);
    for (let i = 0; i < 16384; ++i)
        check(dispatch(11 - primary, packet), 42 - primary + 2 * visit);
    if (visit >= 2) {
        let hits = 0;
        Object.defineProperty(inherited, "value", { get() { ++hits; return 7; } });
        packet.read = n => n * 3;
        for (let i = 0; i < 12; ++i)
            check(dispatch(i, packet), 3 * (i + 1) + 7);
        check(dispatch(12, packet), 21);
        check(hits, 13);
        packet.read = () => { throw error; };
        let thrownHere;
        try { dispatch(11, packet); } catch (err) { thrownHere = err; }
        check(thrownHere, error);
        check(hits, 13);
    }

    document.title = window.checkTiers();
}());
