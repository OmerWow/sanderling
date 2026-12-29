// Exercise host strings on both sides of the short ASCII cache limit.
(() => {
  const node = document.createElement("span");
  const values = [
    "", "\0", "a\0b", "\x7f", "\x80", "\u00e9", "e\u0301", "\ud83d\udca1",
    "x".repeat(63), "x".repeat(64), "x".repeat(65),
  ];
  const saved = [];
  for (let i = 0; i < 4096; i++) {
    const value = values[i % values.length];
    const key = "data-v" + (i % 17);
    node.setAttribute(key, value);
    node.textContent = value + i;
    const attr = node.getAttribute(key);
    if (attr !== value || node.textContent !== value + i) throw Error("changed host string");
    if ({ [attr]: i }[value] !== i) throw Error("changed key");
    // Keep earlier strings across cache collisions and later DOM mutations.
    saved.push(attr);
  }
  for (let i = 0; i < saved.length; i++) {
    if (saved[i] !== values[i % values.length]) throw Error("changed earlier string");
  }
  return "strings ok";
})()
