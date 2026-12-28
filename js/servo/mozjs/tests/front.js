// Pairs of objects, of which one is found by a short way, go through the same changes. What reading gives must be the same.
(() => {
    try {
    let s = SEED * 7919 + 1; const rnd = (n) => { s = Math.imul(s, 1103515245) + 12345 & 0x7fffffff; return (s >> 8) % n; }, pick = (a) => a[rnd(a.length)];
    const names = ["a", "b", "c", "length", "item", "constructor", "zz"];
    const read = names.map((n) => new Function("o", `return o.${n}`)), twice = names.map((n) => new Function("o", `let v = o.${n}; return v === o.${n} ? v : 'differs'`));
    const loop = names.map((n) => new Function("all", `let r = []; for (let i = 0; i < all.length; i++) r.push(all[i].${n}); return r`));
    const at = (o, i) => o[i], call = (o) => { try { return o.item(3) } catch (e) { return e.constructor.name } };
    const protos = [Object.prototype, {}]; let count = 0;
    const getters = [number, number.bind({ id: 5 }), function () { return this.id }, function () { "use strict"; return this === undefined ? -3 : this.id * 2 }, Function.prototype.call, number.bind(undefined), undefined, () => 77];
    const fresh = () => pick([1, undefined, null, "t" + count++, function (x) { return this.id + x }, 2.5, {}.x, "", 9]);
    const change = (o, n, how, v) => {
        if (how === 0) delete o[n];
        else if (how < 4) Object.defineProperty(o, n, { value: v, writable: true, configurable: true, enumerable: true });
        else Object.defineProperty(o, n, { get: v, configurable: true });
    };
    const proto = () => {
        const p = pick([() => Object.create(pick(protos)), () => new (class A { item(x) { return this.id + x } get length() { return this.id } }), () => ({}), () => Object.create(null)])();
        for (let i = rnd(4); i--;) { const how = rnd(8); change(p, pick(names), how, how < 4 ? fresh() : pick(getters)); }
        if (!rnd(6)) for (let i = 0; i < 80; i++) p["p" + i] = i;
        protos.push(p); return p;
    };
    const pairs = [];
    const pair = () => { const p = rnd(4) ? pick(protos) : proto(), id = count++, two = [make(p, false), make(p, true)]; if (rnd(3)) two.forEach((o) => { o.id = id; }); else p.id = id; pairs.push(two); };
    const show = (v) => typeof v === "function" ? "f" + v.name : typeof v === "object" && v ? "o" : v;
    for (let i = 0; i < 12; i++) pair();
    let checks = 0;
    for (let round = 0; round < 260; round++) {
        const what = rnd(14), n = pick(names), two = pick(pairs);
        if (what < 3) { const how = rnd(7), v = how < 4 ? fresh() : pick(getters); two.forEach((o) => change(o, n, how, v)); }
        else if (what < 6) { const how = rnd(8), p = pick(protos.slice(1)); change(p, n, how, how < 4 ? fresh() : pick(getters)); }
        else if (what < 7) { const p = pick(protos); two.forEach((o) => Object.setPrototypeOf(o, p)); }
        else if (what < 8) { try { Object.setPrototypeOf(pick(protos.slice(1)), pick(protos)); } catch { } }
        else if (what < 9) pair();
        else if (what < 10) two.forEach((o) => { for (let i = 0; i < 70; i++) o["q" + i] = i; });
        else if (what < 11) { const p = pick(protos); for (let i = 0; i < 5; i++) { const o = Object.create(p); read.forEach((f) => { try { f(o) } catch { } }); } }
        const rows = rnd(8) ? 3 : 60;
        for (let k = 0; k < rows; k++) {
            const [quick, slow] = pick(pairs), i = rnd(names.length), f = pick([read, twice])[i];
            const get = (g) => { try { return show(g()) } catch (e) { return e.constructor.name } };
            const x = get(() => f(quick)), y = get(() => f(slow)); checks++;
            if (!Object.is(x, y)) return `round ${round}, ${names[i]}: ${String(x)} and not ${String(y)}`;
            const j = pick([0, 4, 5, -1, 1.5, -0, 2 ** 31, 4294967295, 1e10, "2", "7"]), l = get(() => at(quick, j)), m = get(() => at(slow, j));
            if (!Object.is(l, m)) return `round ${round}, [${j}]: ${String(l)} and not ${String(m)}`;
            if (get(() => call(quick)) !== get(() => call(slow))) return `round ${round}, item()`;
        }
        // Often enough for machine code, in which some object is changed on the way.
        if (!rnd(40)) {
            const i = rnd(names.length), n = names[i], how = rnd(7), v = how < 4 ? fresh() : pick(getters), who = rnd(pairs.length);
            const both = [0, 1].map((k) => { let h = 0, few = pairs.slice(-8).map((two) => two[k]).concat(pairs[who][k]); const old = Object.getOwnPropertyDescriptor(pairs[who][k], n);
                for (let r = 0; r < 700; r++) { if (r === 500) change(pairs[who][k], n, how, v); let t; try { t = loop[i](few).map(show).join() } catch (e) { t = e.constructor.name } for (let c = 0; c < t.length; c++) h = Math.imul(h, 31) + t.charCodeAt(c) | 0; } return h; });
            if (both[0] !== both[1]) return `round ${round}, often ${n}`;
        }
        if (!rnd(5)) { const i = rnd(names.length), both = [0, 1].map((k) => { try { return loop[i](pairs.map((two) => two[k])).map(show) } catch (e) { return [e.constructor.name] } }); if (both[0].some((v, k) => !Object.is(v, both[1][k]))) return `round ${round}, all ${names[i]}: ${both[0].map(String)} and not ${both[1].map(String)}`; }
    }
    return checks;
    } catch (e) { return "own " + e + e.stack }
})();
