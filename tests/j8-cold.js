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
  return total;
})()
