// Looks whether everything that `fill.js` has stored is there. `window.result` is what is wrong.

const problems = [];
const check = (what, is) => is || problems.push(what);
const same = (what, a, b) => check(`${what}: ${a} is not ${b}`, Object.is(a, b));
const all = (what, a, b) => same(what, JSON.stringify(a), JSON.stringify(b));
const list = (bytes) => [...new Uint8Array(bytes.buffer ?? bytes, bytes.byteOffset ?? 0, bytes.byteLength)];
const wait = (request) =>
  new Promise((done, fail) => {
    request.onsuccess = () => done(request.result);
    request.onerror = () => fail(request.error);
  });

async function run() {
  const { token, list: numbers, big, gone } = await chrome.storage.local.get(null);
  same("token", token, "secret ü 😀");
  all("list", numbers, [1, 2.5, null, { a: true }]);
  same("big", big?.length, 200000);
  same("gone", gone, undefined);
  all("sync", await chrome.storage.sync.get(null), { n: 7, theme: "dark" });

  same("latin", localStorage.getItem("latin"), "é plain");
  same("wide", localStorage.getItem("wide 漢"), "字 😀");
  same("localStorage", localStorage.length, 2);

  const rules = chrome.declarativeNetRequest;
  all("rulesets", await rules.getEnabledRulesets(), ["second"]);
  all("rules", (await rules.getDynamicRules()).map(({ id }) => id), [7]);
  all("disabled", await rules.getDisabledRuleIds({ rulesetId: "second" }), [2]);

  const databases = (await indexedDB.databases()).map(({ name, version }) => `${name} ${version}`);
  all("databases", databases.sort(), ["main ü 3", "second 1"]);
  const db = await wait(indexedDB.open("main ü"));
  all("stores", [...db.objectStoreNames], ["counted", "empty", "inline", "outline"]);
  const store = (name, mode = "readonly") => db.transaction(name, mode).objectStore(name);

  const inline = store("inline");
  same("keyPath", inline.keyPath, "id");
  all("compound", store("empty").keyPath, ["a", "b.c"]);
  same("autoIncrement", inline.autoIncrement, true);
  all("indexes", [...inline.indexNames], ["by name", "pair", "tags"]);
  same("unique", inline.index("by name").unique, true);
  same("inline", await wait(inline.count()), 300);
  const [ten, tags, pair] = await Promise.all([
    wait(store("inline").index("by name").get("n10")),
    wait(store("inline").index("tags").count("t1")),
    wait(store("inline").index("pair").getKey([11, "n10"])),
  ]);
  same("id", ten?.id, 11);
  same("text", ten?.text.length, 50);
  same("tags", tags, 100);
  same("pair", pair, 11);
  same("next id", await wait(store("inline", "readwrite").add({ name: "new" })), 301);
  all("counted", await wait(store("counted").getAll()), ["c0", "c1", "c2"]);
  same("next key", await wait(store("counted", "readwrite").add("c5")), 6);

  const names = await wait(store("outline").getAllKeys());
  const read = async (key) => {
    if ((await wait(store("outline").count(key))) !== 1) problems.push(`${key} is missing`);
    return wait(store("outline").get(key));
  };
  same("outline", names.length, 45);
  const plain = {
    undef: undefined, nul: null, t: true, f: false, i: -5, u: 4000000000, d: 1.25, neg0: -0, nan: NaN,
    inf: -Infinity, big: -123456789012345678901234567890n, zero: 0n, s: "plain é", w: "漢字 😀", empty: "",
  };
  for (const [key, value] of Object.entries(plain)) same(key, await read(key), value);
  same("date", (await read("date"))?.getTime(), 86400000);
  const [bo, no, so] = [await read("bo"), await read("no"), await read("so")];
  check("bo", bo instanceof Boolean && bo.valueOf() === false);
  check("no", no instanceof Number && no.valueOf() === 4);
  check("so", so instanceof String && so.valueOf() === "obj");
  same("re", String(await read("re")), "/a+\\/b/gi");
  const map = await read("map");
  check("map", map.size === 2 && map.get(1).a === 1 && map.get("k").has("2"));
  const cyc = await read("cyc");
  check("cyc", cyc.self === cyc && cyc.list[0] === cyc && cyc.list.length === 4 && !(1 in cyc.list) && 2 in cyc.list);
  same("extra", cyc.list.extra, "e");
  all("buf", list(await read("buf")), [1, 2, 3, 4, 5, 6, 7, 8]);
  const u8 = await read("u8");
  check("u8", u8 instanceof Uint8Array && u8.byteOffset === 2 && String(u8) === "3,4,5");
  same("f64", String(await read("f64")), "1.5,2");
  const view = await read("dv");
  check("dv", view instanceof DataView && view.getUint8(0) === 2 && view.byteLength === 4);
  same("bi", (await read("bi"))[0], -3n);
  const error = await read("err");
  check("err", error instanceof RangeError && error.message === "bad");
  const sparse = await read("sparse");
  check("sparse", sparse.length === 501 && sparse[500] === 1 && Object.keys(sparse).length === 1);
  check("huge", (await read("huge")).startsWith("z".repeat(300000) + "0."));
  same("noise", (await read("noise")).length, 120000);
  const { b, f } = await read("blob");
  same("blob", `${b.type} ${await b.text()}`, "text/plain blob text");
  same("file", `${f.name} ${f.type} ${f.lastModified} ${await f.text()}`, "a ü.txt text/x 1234567890000 file text");
  const large = new Uint8Array(await (await read("bigblob")).arrayBuffer());
  check(`bigblob ${large.length}`, large.length >= 200000 && large.every((byte) => byte === 7));
  all("objects", [await read("emptyobj"), await read("emptyarr")], [{}, []]);

  const [aes, hmac, ec] = [await read("aes"), await read("hmac"), await read("ec")];
  same("aes", `${aes.algorithm.name} ${aes.algorithm.length} ${aes.extractable} ${aes.usages}`, "AES-GCM 256 false encrypt,decrypt");
  const opened = await crypto.subtle.decrypt({ name: "AES-GCM", iv: new Uint8Array(12) }, aes, await read("sealed"));
  same("sealed", new TextDecoder().decode(opened), "opened");
  same("hmac", (await crypto.subtle.sign("HMAC", hmac, new Uint8Array(1))).byteLength, 32);
  const how = { name: "ECDSA", hash: "SHA-256" };
  const signature = await crypto.subtle.sign(how, ec.privateKey, new Uint8Array(5));
  check("ec", await crypto.subtle.verify(how, ec.publicKey, signature, new Uint8Array(5)));

  same("num", await read(-1.5), "num");
  same("date key", await read(new Date(5)), "date key");
  same("arr key", await read([1, "a", [new Date(7), new Uint8Array([0, 255, 8])]]), "arr key");
  same("bin key", await read(new Uint8Array([9, 0, 1, 2, 3, 4, 5, 6, 7, 8])), "bin key");
  same("inf", await read(Infinity), "inf");
  same("empty string key", await read(""), "empty string key");
  db.close();
}

// `fill.js` uses this page too.
if (location.hash === "#check") {
  run()
    .catch((error) => problems.push(`${error} ${error?.stack}`))
    .then(() => (window.result = problems.join("\n") || "all is there"));
}
