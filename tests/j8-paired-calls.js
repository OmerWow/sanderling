// Check receiver binding, left-to-right evaluation, exception edges and
// captured bindings before and after the compiler sees different call targets.
(() => {
  "use strict";
  let calls = 0, getters = 0, returns = 0, throws = 0;
  const sentinel = {};
  function combine(x, y, z) {
    ++calls;
    if (this !== undefined) throw new Error("unexpected receiver");
    return (x * 3 + y) * 5 + z;
  }
  function forward(x, y, z) {
    "use strict";
    return combine(x, y, z);
  }
  function run(fn, base) {
    const model = {
      base,
      get value() {
        ++getters;
        if (this.base & 8) throw sentinel;
        return this.base + 1;
      },
      calculate(x, y) {
        return fn(this.value, x, y);
      }
    };
    let x = base;
    try {
      return model.calculate(x, ++x);
    } catch (e) {
      if (e !== sentinel) throw e;
      ++throws;
      return -base;
    } finally {
      ++returns;
    }
  }
  function capture(x) {
    function use(a, b) {
      return combine(a, x, b);
    }
    return function read(a, b) { return use(a, b); };
  }
  for (let i = 0; i < 8192; ++i) {
    const value = run(i % 3 ? combine : forward, i);
    if (value !== (i & 8 ? -i : 21 * i + 16)) return "wrong result";
    if (capture(i)(i + 1, i + 2) !== 21 * i + 17) return "closure";
  }
  function temporalDeadZone() {
    function read() { return hidden; }
    try { read(); return false; }
    catch (err) { if (!(err instanceof ReferenceError)) return false; }
    let hidden = 37;
    return read() === hidden;
  }
  for (let i = 0; i < 100; ++i) if (!temporalDeadZone()) return "TDZ";
  return [calls, getters, returns, throws];
})()
