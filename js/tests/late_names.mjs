// Strict code gives a value to a global variable that comes or goes while the value is made. As V8 does, and unlike the standard, it asks
// whether there is one only when it writes, because scripts of the web say `a = window.a || (window.a = [])`.
const g = globalThis, lines = [];
const say = (name, f) => {
  let r;
  try { r = JSON.stringify(f()) } catch (e) { r = e instanceof ReferenceError ? e.name + ': ' + e.message : e.name }
  lines.push(name + ' ' + r);
};
const make = (name, v) => { g[name] = v; return v };
const gone = (name, v) => { delete g[name]; return v };

say('or', () => { a1 = g.a1 || (g.a1 = []); a1.push(1); return g.a1 });
say('made', () => { a2 = (g.a2 = 5); return a2 });
say('made by a function', () => { a3 = make('a3', 6); return a3 });
say('made another', () => { a4 = (make('a4', 1), 2); return g.a4 });
say('nowhere', () => { b1 = 1 });
say('nowhere after a value', () => { b1 = make('b2', 1) });
say('parentheses', () => { (a5) = make('a5', 7); return a5 });
say('two at once', () => { a6 = a7 = make('a6', make('a7', 3)); return [a6, a7] });
say('deleted', () => { g.c1 = 1; c1 = gone('c1', 2); return 'c1' in g });
say('deleted and made', () => { g.c2 = 1; c2 = (gone('c2'), make('c2', 3), 4); return g.c2 });
say('+= nowhere', () => { d1 += make('d1', 1) });
say('+= there', () => { g.d2 = 1; d2 += make('d2', 5); return d2 });
say('+= deleted', () => { g.d3 = 1; d3 += gone('d3', 5) });
say('++', () => { d4++ });
say('++ there', () => { g.d5 = 1; d5++; return ++d5 });
say('??= nowhere', () => { d6 ??= make('d6', 1) });
say('||= there', () => { g.d7 = 0; d7 ||= make('d7', 8); return d7 });
say('&&= deleted', () => { g.d8 = 1; d8 &&= gone('d8', 8) });
say('list', () => { [e1, e2 = 4] = [make('e1', 1), void make('e2', 2)]; return [e1, e2] });
say('list, by a default', () => { [e3 = make('e3', 9)] = []; return e3 });
say('list, nowhere', () => { [e4] = [1] });
say('list, rest', () => { [...e5] = [make('e5', 1), 2]; return e5 });
say('object', () => { ({ x: e6, y: e7 = make('e7', 3) } = { x: make('e6', 1) }); return [e6, e7] });
say('object, short', () => { ({ e8 } = { get e8() { return make('e8', 4) } }); return e8 });
say('object, default', () => { ({ e9 = make('e9', 5) } = {}); return e9 });
say('object, nowhere', () => { ({ e10 } = { e10: 1 }) });
say('object, rest', () => { ({ ...e11 } = { get x() { return make('e11', 4) } }); return e11 });
say('for of', () => { for (f1 of { *[Symbol.iterator]() { yield make('f1', 1); yield 2 } }); return f1 });
say('for of, nowhere', () => { for (f2 of [1]); });
say('for in', () => { for (f3 in make('f3', { p: 1 })); return f3 });
say('for of, list', () => { for ([f4] of [[make('f4', 1)], [2]]); return f4 });
say('closure', () => { const w = () => { h1 = make('h1', 2) }; w(); return h1 });
say('inner function', () => { function w() { return () => (h2 = g.h2 || (g.h2 = { n: 1 })) } return w()() === g.h2 });
say('class', () => { class C { static x = (h3 = make('h3', 3)); m() { h4 = make('h4', 4) } } new C().m(); return [h3, h4] });
say('class, nowhere', () => { class C { m() { h5 = 1 } } new C().m() });
say('generator', () => { const i = (function* () { k1 = yield 1; return k1 })(); i.next(); g.k1 = 0; return i.next(5).value });
say('getter', () => { let n = 0; Object.defineProperty(g, 'l1', { get: () => ++n, set(v) { n = v * 10 }, configurable: true }); l1 = 2; return l1 });
say('getter, made', () => { l2 = (Object.defineProperty(g, 'l2', { get: () => 1, configurable: true }), 2) });
say('setter, made', () => { let n = 0; l3 = (Object.defineProperty(g, 'l3', { set(v) { n = v }, configurable: true }), 2); return n });
say('read only, made', () => { l4 = (Object.defineProperty(g, 'l4', { value: 1, configurable: true }), 2) });
say('getter that deletes', () => { Object.defineProperty(g, 'l5', { get() { delete g.l5; return 1 }, configurable: true }); l5 = l5 + 1 });
say('typeof', () => { const t = typeof n1; n1 = make('n1', 1); return [t, typeof n1, typeof (n2)] });
say('typeof on the right', () => { n3 = typeof make('n3', 1); return [n3, typeof n4] });
say('too early', () => { late = 1 });
say('eval', () => eval('p1 = globalThis.p1 || (globalThis.p1 = [1]); p1'));
say('eval, nowhere', () => eval('p2 = 1'));
say('a caller with eval', () => new Function('eval("var q = 1"); return (function () { "use strict"; q1 = globalThis.q1 || (globalThis.q1 = [2]); return q1 })()')());
say('a caller with eval, nowhere', () => new Function('eval("var q = 1"); return (function () { "use strict"; q2 = 1 })()')());
say('a caller with eval, its variable', () => new Function('eval("var q = 1"); return (function () { "use strict"; q = (globalThis.q = 7, 8); return [q, globalThis.q] })()')());
say('with', () => new Function('with ({}) { return (function () { "use strict"; r1 = (globalThis.r1 = 3); return r1 })() }')());
say('with, nowhere', () => new Function('with ({}) { return (function () { "use strict"; r2 = 1 })() }')());
say('not strict', () => new Function('s1 = (globalThis.s1 = 1, 2); s2 = 3; s3 = (s2, delete globalThis.s2, 4); return [s1, s3, typeof s2]')());
say('strict script', () => (0, eval)('"use strict"; t1 = this.t1 || (this.t1 = [4]); t1'));

// The same places many times, so that machine code does it: there, made, deleted and made, nowhere.
const hot = (f, name) => {
  const seen = {};
  for (let i = 0; i < 30000; i++) {
    const way = i < 15000 ? 0 : i % 4;
    if (way === 0) g[name] = 1; else delete g[name];
    let r;
    try { r = f(way, i) } catch (e) { r = e.name + ': ' + e.message }
    seen[way + ' ' + r] = (seen[way + ' ' + r] ?? 0) + 1;
  }
  delete g[name];
  return seen;
};
say('hot =', () => hot(way => { u1 = way === 2 ? (g.u1 = 5) : way === 3 ? make('u1', 6) : 7; return u1 }, 'u1'));
say('hot ||', () => hot(() => { u2 = g.u2 || (g.u2 = 9); return u2 }, 'u2'));
say('hot +=', () => hot(way => { u3 += way === 0 ? 1 : make('u3', 1); return u3 }, 'u3'));
say('hot, deleted', () => hot(way => { g.u4 = 1; u4 = way & 1 ? gone('u4', 2) : 3; return u4 }, 'u4'));
say('hot, list', () => hot(way => { [u5] = [way === 2 ? make('u5', 5) : 7]; return u5 }, 'u5'));
say('hot, nowhere', () => hot(() => { u6 = 1; return u6 }, 'u6'));

let late;
globalThis.result = lines.join('\n');
