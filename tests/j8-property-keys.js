// Exercise shape transitions, indexed objects, and colliding names.
(() => {
  const names = ["", "abc", "adc", "a\0c", "λ", "🙂", "x", "00", "same", "é", "e\u0301"];
  const object = {};
  const symbol = Symbol("abc");
  object[symbol] = "symbol";
  const missing = ["aec", "ab", "bca", "cλ", "🙂x", "1"];
  for (let i = 0; i < names.length; ++i) {
    object[names[i]] = i;
    for (let n = 0; n <= i; ++n) {
      if (object[names[n]] !== n) return "wrong slot";
    }
    for (const key of missing) if (key in object) return "false hit";
  }
  if (object[symbol] !== "symbol" || Object.keys(object).join(":") !== names.join(":"))
    return "key order";
  const parsed = JSON.parse(JSON.stringify(object));
  for (const key of names) if (parsed[key] !== object[key]) return "JSON";
  const proto = { get aec() { return this.abc + this.adc; } };
  const child = Object.create(proto);
  child.abc = 2;
  child.adc = 3;
  function read(o) { return o.abc + o.adc + o.aec; }
  for (let i = 0; i < 12000; ++i) if (read(child) !== 10) return "getter";
  Object.defineProperty(child, "aec", { value: 4, configurable: true });
  if (read(child) !== 9) return "own property";
  delete child.aec;
  if (read(child) !== 10) return "prototype";
  Object.defineProperty(child, "abc", { value: 5, writable: false });
  if (read(child) !== 16 || Reflect.set(child, "abc", 0)) return "attributes";
  const wide = {};
  for (let i = 0; i < 96; ++i) wide["a" + i + "c"] = i;
  for (let i = 0; i < 96; i += 2) delete wide["a" + i + "c"];
  for (let i = 0; i < 96; ++i)
    if (wide["a" + i + "c"] !== (i % 2 ? i : undefined)) return "deletion";
  return "keys ok";
})()
