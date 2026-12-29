(() => {
  function operations(a, b) {
    return [a / b, a % b, -a, a << b, a >> b, a >>> b, a << 33, a >> 33, a >>> 33, a ^ 7];
  }
  function capture(value) {
    return function (n) { return value + n; };
  }
  const callbacks = [capture(7), capture(19)];
  let total = 0;
  for (let i = 0; i < 15000; ++i) {
    total += callbacks[i & 1](i);
    const row = operations(-8, -31);
    if (row.join() !== "0.25806451612903225,-8,8,-16,-4,2147483644,-16,-4,2147483644,-1") return "shifts";
  }
  const zeros = operations(-0, 2);
  if (!Object.is(zeros[0], -0) || !Object.is(zeros[1], -0) || !Object.is(zeros[2], 0)) return "zeros";
  const div = operations(1, 0);
  if (div[0] !== Infinity || !Number.isNaN(div[1])) return "division";
  if (operations(4294967297.5, 0)[5] !== 1 || operations("5", 1)[3] !== 10) return "conversion";
  let hits = 0;
  operations({ valueOf() { ++hits; return 4; } }, 3);
  if (hits !== 10) return "coercion";
  function shift(a, b) { return a << b; }
  if (shift(1n, 65n) !== 36893488147419103232n) return "bigint";
  try { shift(1n, 0); return "mixed"; } catch (e) { if (!(e instanceof TypeError)) throw e; }
  // Compare first execution and hot code at the edges of an integer loop.
  function mix(x, start, n) {
    let i = start;
    for (; i < n; ++i) x = ((x << 3) - x - i + 17) | 0;
    return [x, i];
  }
  for (const n of [399, 400, 401, 17, 18, 63, 64, 65, 511, 4096, 8191, 16000, 50000]) {
    let x = 2147483647;
    for (let j = 0; j < n; ++j) x = (Math.imul(x, 7) + 26 - j) | 0;
    const result = mix(2147483647, -9, n - 9);
    if (result[0] !== x || result[1] !== n - 9) return "counted loop";
  }
  function pair(n) {
    let x = 0, y = 1;
    for (let i = 0; i < n; ++i) {
      y += i;
      x = (x + y) | 0;
    }
    return [x, y];
  }
  if (pair(1200).join() !== "288001000,719401") return "live registers";
  let reads = 0;
  const bound = { valueOf() { ++reads; return 200; } };
  if (mix(0, 0, bound)[1] !== 200 || reads !== 201) return "limit coercion";
  if (mix(0, 0, 200.25)[1] !== 201 || mix(0, 0, NaN)[1] !== 0) return "fractional limit";
  if (!Object.is(mix(-0, -0, 0)[0], -0)) return "empty loop";
  // A loop and its callee can become hot together. The next call can
  // still replace the target or throw partway through an iteration.
  function sum(n, read) {
    let value = 0;
    for (let i = 0; i < n; ++i) value += read(i);
    return value;
  }
  const step = capture(1);
  for (let i = 0; i < 48; ++i) {
    if (sum(256, step) !== 32896) return "loop callback";
  }
  if (sum(256, capture(-1)) !== 32384) return "loop closure";
  let visits = 0;
  try {
    sum(256, i => { ++visits; if (i === 103) throw i; return i; });
    return "loop missed throw";
  } catch (e) {
    if (e !== 103 || visits !== 104) return "loop exception";
  }
  if (sum(256, step) !== 32896) return "loop after throw";
  // Only the first call site has feedback when this wrapper becomes hot.
  let fallback = capture(-3);
  function choose(x) { return x >= 0 ? step(x) : fallback(x); }
  for (let i = 0; i < 64; ++i) {
    if (sum(256, choose) !== 32896) return "wrapper in loop";
  }
  if (choose(-4) !== -7) return "unvisited arm";
  fallback = x => -x;
  if (choose(-4) !== 4 || choose(2) !== 3) return "replacement on cold arm";
  // Repeated JSON records must have fresh values and the original key order.
  const sample = '{"a":1,"b":{"value":2},"__proto__":3}';
  const a = JSON.parse(sample);
  Object.defineProperty(a, "a", { get() { throw Error("stale getter"); } });
  a.b.value = 90;
  Object.setPrototypeOf(a, null);
  const b = JSON.parse('{"a":4,"b":{"value":5},"__proto__":6}');
  if (b.a !== 4 || b.b.value !== 5 || b.__proto__ !== 6 ||
      Object.getPrototypeOf(b) !== Object.prototype) return "fresh record";
  const d = Object.getOwnPropertyDescriptor(b, "a");
  if (!d.writable || !d.configurable || !d.enumerable) return "descriptor";
  if (Object.keys(JSON.parse('{"b":0,"a":0,"__proto__":1}')).join() !== "b,a,__proto__") return "order";
  const dup = JSON.parse('{"a":0,"\\u0061":1,"a":2}');
  if (dup.a !== 2 || Object.keys(dup).length !== 1) return "duplicate";
  const indexed = '{"9":1,"2":2,"01":3,"":4}';
  for (let i = 0; i < 2; ++i) {
    const obj = JSON.parse(indexed);
    if (Object.keys(obj).join() !== "2,9,01," || obj[9] !== 1 || obj[""] !== 4) return "indices";
  }
  const revived = JSON.parse(sample, (key, value) => key === "a" ? undefined : value);
  if ("a" in revived || JSON.parse(sample).a !== 1) return "reviver";
  try { JSON.parse(sample + "!"); return "trailing input"; }
  catch (e) { if (!(e instanceof SyntaxError)) throw e; }
  // Reuse repeated short values as keys. Different strings can share a cache slot.
  const labels = ["", "0", "__proto__", "\u00e9", "\ud83c\udf42", "\ud800", "\0", "r".repeat(64), "r".repeat(65)];
  const labelsSeen = Object.create(null);
  for (let i = 0; i < 2400; ++i) {
    const value = i % 2 ? "k" + i : labels[(i / 2) % labels.length];
    const record = JSON.stringify({ value });
    const first = JSON.parse(record).value;
    labelsSeen[first] = i;
    if (first !== value || labelsSeen[JSON.parse(record).value] !== i) return "string round trip";
  }
  // A direct call can acquire a different target after the wrapper is hot.
  function offset(k) { return x => x + k; }
  let apply = offset(3);
  function adjust(x) { return apply(x) * 2; }
  for (let i = 0; i < 12000; ++i) {
    if (i === 5000) apply = offset(-7);
    if (i === 8000) apply = x => x - 5;
    if (adjust(i) !== (i + (i < 5000 ? 3 : i < 8000 ? -7 : -5)) * 2) return "changed target";
  }
  let effects = 0;
  apply = x => { effects++; if (x === 44) throw x; return "6"; };
  try { adjust(44); return "missing exception"; }
  catch (e) { if (e !== 44) throw e; }
  if (adjust(1) !== 12 || effects !== 2) return "callback effects";
  return total;
})()
