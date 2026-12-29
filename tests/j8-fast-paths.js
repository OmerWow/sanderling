// The return values and the number of observable side effects must agree.
(() => {
  const proto = { v: 7 };
  let gets = 0, traps = 0, caught = 0, sum = 0;
  const values = [
    { v: 1 },
    { a: 2, v: 2 },
    Object.create(proto),
    { get v() { gets++; return 3; } },
    new Proxy({ v: 4 }, { get(t, k) { traps++; return t[k]; } }),
  ];
  function read(row) { return row.v; }
  for (let i = 0; i < 10000; ++i) {
    if (i === 2000) proto.v = 9;
    if (i === 4000) Object.defineProperty(values[1], "v", { get() { gets++; return 8; } });
    if (i === 6000) {
      delete values[0].v;
      Object.setPrototypeOf(values[0], proto);
    }
    if (i === 8000) values[1].v;
    sum += read(values[i % values.length]);
  }

  function use(row) { return row.calc(); }
  function calc() { return this.v; }
  const rows = [{ calc, v: 3 }, { v: 7, calc }];
  for (let i = 0; i < 6000; ++i) {
    if (i === 500) rows[1].calc = function () { return -this.v; };
    if (i === 3000) Object.defineProperty(rows[0], "calc", { get() { gets++; return calc; } });
    const expected = i % 2 === 0 ? 3 : (i < 500 ? 7 : -7);
    if (use(rows[i % 2]) !== expected) throw Error("stale method or wrong receiver");
  }

  function target() { return new.target; }
  function strict() { "use strict"; return this; }
  function extra(a, ...tail) { return arguments.length + tail.length + a; }
  function nested(n) {
    if (n === 0) throw 3;
    return nested(n - 1);
  }
  function outer(a) {
    try { nested(6); } catch (e) { caught += e; }
    return arguments[0] + extra(a, 1, 2);
  }
  function C(n) { this.x = new.target === C ? outer(n) : -1; }
  for (let i = 0; i < 4000; i++) {
    if (target() !== undefined || strict.call(null) !== null) throw Error("bad receiver");
    sum += new C(i & 7).x;
  }
  return [sum, gets, traps, caught];
})()
