// Branch across short operations and check the continuation after both calls and throws.
(() => {
  let gets = 0, calls = 0, caught = 0, exits = 0, sum = 0;
  const receiver = {
    get value() {
      if ((++gets & 7) === 4) throw 17;
      return gets;
    },
    add(x) { calls++; return this.value + x; },
  };
  function choose(flag, n) {
    let total = 0;
    for (let i = 0; i < n; i++) {
      try {
        const v = ((i & 1) === flag ? receiver.add(i) : receiver.value);
        if (v & 2) continue;
        total += v;
      } catch (err) {
        if (err !== 17) throw err;
        caught++;
        total -= err;
      } finally {
        exits++;
      }
    }
    return total;
  }
  for (let i = 0; i < 2048; i++) sum += choose(i & 1, 8);
  function* count(n) {
    for (let i = 0; i < n; i++) {
      try {
        if (i % 3) yield (i + 1) * 4;
        else yield -i;
      } finally {
        exits++;
      }
    }
  }
  for (const x of count(60)) sum += x;
  return [gets, calls, caught, exits, sum];
})()
