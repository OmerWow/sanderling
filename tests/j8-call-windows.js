// The result may overlap the callee only where the expression owns a new temporary.
(() => {
  "use strict";
  function check(ok, stage) { if (!ok) throw Error(stage); }
  function add(a, b) { return a + b; }
  function mix(a, b, c, d) { return a * 1000 + b * 100 + c * 10 + d; }
  const a = {k: 2, read(n) { return this.k + n; }};
  const b = {k: 3, read(n) { return n * this.k; }};
  function nested(o, n) { return mix(o.read(n), add(1, o.read(0)), o.read(add(0, 2)), 7); }
  function relay(o) { return o.read(2); }
  for (let i = 0; i < 12000; ++i) {
    const o = i & 1 ? a : b;
    check(nested(o, 1) === (i & 1 ? 3347 : 3167), "window " + i);
    check(relay(o) === (i & 1 ? 4 : 6), "receiver");
  }
  let phase = "";
  const ref = {
    get method() {
      phase += "r";
      return function (x, y) { phase += this === ref ? "c" : "!"; return x + y; };
    }
  };
  function side(x) { phase += x; return x; }
  check(ref.method(side("a"), side("b")) === "ab" && phase === "rabc", "order");
  const fail = () => { throw 42; };
  let held = "saved";
  try { held = mix(side(1), fail(), side(2), 4); } catch (x) { check(x === 42, "catch"); }
  check(held === "saved" && phase === "rabc1", "exception");
  const none = null;
  check(none?.method(side("!")) === undefined && phase === "rabc1", "optional");
  check(mix(1, ...[add(1,1), 3], 4) === 1234 && mix(...[1,2,3,4]) === 1234, "spread");
  class Pair { constructor(x, y) { this.value = x + y; } }
  class Child extends Pair { constructor(o) { super(o.read(2), add(1,2)); } }
  check(new Child(a).value === 7, "construct");
  function* paused() { return mix(add(0,1), yield a.read(0), add(2,1), 4); }
  const gen = paused();
  check(gen.next().value === 2 && gen.next(2).value === 1234, "suspend");
  function scope() { let x = 8; return add(eval("x + 1"), x); }
  check(scope() === 17, "direct eval");
  function id(x) { return x; }
  function close(x) { try { return id(() => x); } finally { x += 1; } }
  check(close(8)() === 9, "finally");
  const saved = a.read;
  a.read = () => -1;
  check(relay(a) === -1, "replacement");
  a.read = saved;
  check(relay(a) === 4, "restore");
  return "windows ok";
})()
