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
  return total;
})()
