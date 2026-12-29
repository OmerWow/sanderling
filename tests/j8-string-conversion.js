// WebIDL string conversion and the identity of earlier DOM results.
(() => {
  const replacement = "\uFFFD";
  const high = String.fromCharCode(0xD83D);
  const low = String.fromCharCode(0xDCA1);
  const lamp = "\u{1F4A1}";
  const wide = ("A\u0301 \u2603 " + lamp + "\0").repeat(80);
  const samples = [
    ["", ""], ["\0a\0", "\0a\0"], ["\x7f\x80\xff", "\x7f\x80\xff"],
    [high, replacement], [low, replacement], [high + low, lamp],
    [high + "n" + low, replacement + "n" + replacement],
    [low + high, replacement + replacement],
    [lamp.slice(0, 1), replacement], [lamp.slice(1), replacement],
    [wide.slice(1, -1), wide.slice(1, -1)],
    [" \u00e9 e\u0301 \u05d0 ", " \u00e9 e\u0301 \u05d0 "],
    ["A".repeat(4096), "A".repeat(4096)]
  ];
  const span = document.createElement("span");
  const text = document.createTextNode("");
  span.appendChild(text);
  const saved = [];
  for (let i = 0; i < 1024; i++) {
    const [source, want] = samples[i % samples.length];
    span.setAttribute("data-value", source);
    text.data = source;
    const attr = span.getAttribute("data-value");
    const value = text.data;
    if (attr !== want || value !== want || text.length !== want.length)
      return "conversion " + (i % samples.length);
    saved.push(value);
  }
  for (let i = 0; i < saved.length; i++)
    if (saved[i] !== samples[i % samples.length][1]) return "stale view";
  if (high.charCodeAt(0) !== 0xD83D || low.charCodeAt(0) !== 0xDCA1)
    return "changed source";
  return "conversion ok";
})()
