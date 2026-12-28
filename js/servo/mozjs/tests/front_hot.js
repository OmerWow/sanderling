(() => {
    // Objects of many shapes, whose prototypes have a getter of the page some steps above.
    let s = SEED + 5; const rnd = (n) => { s = Math.imul(s, 1103515245) + 12345 & 0x7fffffff; return (s >> 8) % n; };
    const getters = [number, number.bind({ id: 5 }), Function.prototype.call, function () { return this.id + 1 }, number.bind(null)], tops = [{}, {}, {}];
    const set = (p, g) => Object.defineProperty(p, "n", { get: g, configurable: true });
    const want = (o) => { let p = o; while (p && !Object.hasOwn(p, "n")) p = Object.getPrototypeOf(p); if (!p) return undefined; const g = Object.getOwnPropertyDescriptor(p, "n"); if (!g.get) return g.value;
        switch (getters.indexOf(g.get)) { case 0: return o.id; case 1: return 5; case 2: return "TypeError"; case 3: return o.id + 1; default: return -1; } };
    tops.forEach((p) => set(p, number));
    const all = []; for (let i = 0; i < 60; i++) { let p = tops[rnd(3)]; for (let k = rnd(3); k--;) p = Object.create(p); const o = Object.create(p); for (let k = rnd(5); k--;) o["x" + rnd(12)] = k; o.id = i; if (!rnd(12)) o.n = i; if (!rnd(15)) for (let k = 0; k < 90; k++) o["y" + k] = k; all.push(o); }
    for (let i = 0; i < 4; i++) { const o = make(tops[rnd(3)], false); o.id = 1000 + i; all.push(o); }
    const one = (o, x, y) => { const z = x + y; const v = o.n; return z === x + y ? v : "lost"; }, two = (o) => { let r; try { r = one(o, 1, 2) } catch (e) { r = e.constructor.name } return r; };
    const count = 40000;
    for (let i = 0; i < count; i++) {
        const o = all[(i * 7 + (i >> 6)) % all.length], v = two(o);
        if (i % 97 === 0 && !Object.is(v, want(o))) return `${i}: ${String(v)} and not ${String(want(o))}`;
        if (i % 9000 === 8999) { const p = tops[rnd(3)], how = rnd(3); if (how === 0) set(p, getters[rnd(5)]); else if (how === 1) Object.defineProperty(p, "n", { value: 3, configurable: true, writable: true }); else set(all[rnd(60)], number); }
    }
    // As deep as it goes: no getter may be called beyond that.
    set(all[0], number); let depth = 0; const deep = (o) => { depth++; o.n; return deep(o) + 1; };
    try { deep(all[0]); return "no end" } catch (e) { if (!(e instanceof RangeError)) return String(e) }
    return 1;
})();
