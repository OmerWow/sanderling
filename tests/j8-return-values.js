// Keep identity, constructor semantics and abrupt completions across J8 tier changes.
(() => {
  "use strict";
  const marker = { name: "marker" };
  const values = [undefined, null, false, true, 0, -0, NaN, Infinity, -1.125,
                  "a string", marker, Symbol("tag"), 1234567890123456789n, relay];
  let visits = 0;
  function read(i) {
    if (i < 0) throw marker;
    return values[i];
  }
  function relay(i) {
    try { return read(i); }
    finally { ++visits; }
  }
  function recurse(i, depth) {
    if (depth === 0) return relay(i);
    return recurse(i, depth - 1);
  }
  class Parent {
    constructor(i) {
      this.index = i;
      return read(i);
    }
  }
  class Child extends Parent {
    constructor(i) {
      super(i);
    }
  }
  for (let n = 0; n < 12000; ++n) {
    const i = n % values.length;
    const v = values[i];
    if (!Object.is(recurse(i, n & 3), v)) throw Error("lost value " + i);
    const made = new Child(i);
    if (v === marker || v === relay) {
      if (made !== v) throw Error("lost object");
    } else if (!(made instanceof Child) || made.index !== i) {
      throw Error("lost receiver");
    }
  }
  try { recurse(-1, 10); throw Error("lost exception"); }
  catch (e) { if (e !== marker) throw e; }
  if (visits !== 12001) throw Error("finally");
  class Bad extends Parent { constructor() { super(0); return 1; } }
  try { new Bad(); throw Error("derived return"); }
  catch (e) { if (!(e instanceof TypeError)) throw e; }
  return "returns ok";
})();
