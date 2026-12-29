// Writes what an extension has saved in another browser into this one: `localStorage` and
// IndexedDB. It runs at the address of the extension, before that runs itself. See `mod.rs`.

"use strict";

/** The value cannot be brought over, such as a handle for a file on the disk. */
class Unsupported extends Error {}

// Values are as V8 writes them, within what Blink writes around them. Both formats only ever get
// new parts, so that old values can always be read.

const ERRORS = { E: EvalError, R: RangeError, F: ReferenceError, S: SyntaxError, T: TypeError, U: URIError };
const VIEWS = {
  b: Int8Array, B: Uint8Array, C: Uint8ClampedArray, w: Int16Array, W: Uint16Array,
  d: Int32Array, D: Uint32Array, h: globalThis.Float16Array, f: Float32Array, F: Float64Array,
  q: BigInt64Array, Q: BigUint64Array, "?": DataView,
};
const HASHES = { 5: "SHA-1", 6: "SHA-256", 7: "SHA-384", 8: "SHA-512" };
const ALGORITHMS = {
  1: "AES-CBC", 2: "HMAC", 3: "RSASSA-PKCS1-v1_5", 9: "AES-GCM", 10: "RSA-OAEP", 11: "AES-CTR",
  12: "AES-KW", 13: "RSA-PSS", 14: "ECDSA", 15: "ECDH", 16: "HKDF", 17: "PBKDF2", 18: "Ed25519",
  19: "X25519",
};
const CURVES = { 1: "P-256", 2: "P-384", 3: "P-521" };
/** In the order of their bits. The first bit says whether the key can be read. */
const USAGES = [
  "encrypt", "decrypt", "sign", "verify", "deriveKey", "wrapKey", "unwrapKey", "deriveBits",
];

class Reader {
  /**
   * @param {Uint8Array} bytes
   * @param {Array} blobs The blobs and files that belong to the value.
   * @param {Array} keys Cryptographic keys take time. The first reader of a value has none and
   *   leaves what it has found in `wanted`. The next one gets them here.
   */
  constructor(bytes, blobs, keys) {
    this.bytes = bytes;
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    this.at = 0;
    this.end = bytes.length;
    this.blobs = blobs;
    this.keys = keys;
    this.wanted = [];
    this.objects = [];
    this.version = 0;
  }

  byte() {
    if (this.at >= this.bytes.length) throw new Unsupported("the value ends too early");
    return this.bytes[this.at++];
  }

  take(length) {
    if (length > this.bytes.length - this.at) throw new Unsupported("the value ends too early");
    this.at += length;
    return this.bytes.subarray(this.at - length, this.at);
  }

  /** Up to 53 bits, which is enough for sizes. */
  varint() {
    let number = 0;
    for (let factor = 1; ; factor *= 128) {
      const byte = this.byte();
      number += (byte & 127) * factor;
      if (byte < 128) return number;
    }
  }

  double() {
    this.take(8);
    return this.view.getFloat64(this.at - 8, true);
  }

  uint32() {
    this.take(4);
    return this.view.getUint32(this.at - 4, true);
  }

  /** In UTF-8, as Blink writes its own texts. */
  text() {
    return new TextDecoder("utf-8", { ignoreBOM: true }).decode(this.take(this.varint()));
  }

  /** Two bytes for each unit. Halves of characters stay as they are. */
  wide() {
    const bytes = this.take(this.varint());
    let text = "";
    for (let start = 0; start < bytes.length; start += 8192) {
      const units = [];
      const end = Math.min(start + 8192, bytes.length - 1);
      for (let i = start; i < end; i += 2) units.push(bytes[i] | (bytes[i + 1] << 8));
      text += String.fromCharCode(...units);
    }
    return text;
  }

  narrow() {
    const bytes = this.take(this.varint());
    let text = "";
    for (let start = 0; start < bytes.length; start += 8192) {
      text += String.fromCharCode(...bytes.subarray(start, start + 8192));
    }
    return text;
  }

  bigint() {
    const about = this.varint();
    const digits = this.take(Math.floor(about / 2));
    let hex = "";
    for (const byte of digits) hex = byte.toString(16).padStart(2, "0") + hex;
    const number = BigInt(`0x${hex || 0}`);
    return about & 1 ? -number : number;
  }

  /** The whole value. */
  read() {
    while (this.bytes[this.at] === 0xff) {
      this.at++;
      this.version = this.varint();
      if (this.bytes[this.at] === 0xfe) {
        // Where the list of the kinds of objects in the value starts. It comes after the value.
        const list = Number(this.view.getBigUint64(this.at + 1));
        if (list) this.end = list;
        this.at += 13;
      }
    }
    const value = this.value();
    // Anything else means that a part was misread, and then the rest cannot be trusted either.
    if (this.at !== this.end) throw new Unsupported("the value goes on");
    return value;
  }

  add(object) {
    this.objects.push(object);
    return object;
  }

  tag() {
    for (;;) {
      const tag = String.fromCharCode(this.byte());
      // How many objects there should be so far.
      if (tag === "?") this.varint();
      else if (tag !== "\0") return tag;
    }
  }

  value() {
    const value = this.plain(this.tag());
    // A view comes after its buffer.
    if (value instanceof ArrayBuffer && this.bytes[this.at] === 0x56) {
      this.at++;
      return this.viewOf(value);
    }
    return value;
  }

  plain(tag) {
    switch (tag) {
      case "_": return undefined;
      case "0": return null;
      case "T": return true;
      case "F": return false;
      case "I": {
        const number = this.varint();
        return number % 2 ? -(number + 1) / 2 : number / 2;
      }
      case "U": return this.varint();
      case "N": return this.double();
      case "Z": return this.bigint();
      case "S": return this.text();
      case '"': return this.narrow();
      case "c": return this.wide();
      case "^": {
        const id = this.varint();
        if (id >= this.objects.length) throw new Unsupported("the value points nowhere");
        return this.objects[id];
      }
      case "o": {
        const object = this.properties(this.add({}), "{");
        this.varint();
        return object;
      }
      case "a": {
        const length = this.varint();
        const list = this.add([]);
        list.length = length;
        this.properties(list, "@");
        // The number of those properties, and the length again.
        this.varint();
        this.varint();
        return list;
      }
      case "A": {
        const length = this.varint();
        const list = this.add([]);
        for (let i = 0; i < length; i++) {
          if (this.bytes[this.at] === 0x2d) this.at++;
          else list[i] = this.value();
        }
        list.length = length;
        this.properties(list, "$");
        // The number of those properties, and the length again.
        this.varint();
        this.varint();
        return list;
      }
      case "D": return this.add(new Date(this.double()));
      case "y": return this.add(new Boolean(true));
      case "x": return this.add(new Boolean(false));
      case "n": return this.add(new Number(this.double()));
      case "z": return this.add(Object(this.bigint()));
      case "s": {
        const id = this.objects.push(null) - 1;
        return (this.objects[id] = new String(this.value()));
      }
      case "R": {
        const id = this.objects.push(null) - 1;
        const pattern = this.value();
        const bits = this.varint();
        const flags = [..."gimyus"].filter((_, i) => bits & (1 << i));
        // Between those is one that only V8 has.
        if (bits & 128) flags.push("d");
        if (bits & 256) flags.push("v");
        return (this.objects[id] = new RegExp(pattern, flags.join("")));
      }
      case ";": {
        const map = this.add(new Map());
        for (let key; (key = this.until(":")) !== this; ) map.set(key, this.value());
        this.varint();
        return map;
      }
      case "'": {
        const set = this.add(new Set());
        for (let item; (item = this.until(",")) !== this; ) set.add(item);
        this.varint();
        return set;
      }
      case "B":
      case "C": return this.add(this.take(this.varint()).slice().buffer);
      case "~": {
        const length = this.varint();
        const maxByteLength = this.varint();
        const buffer = new ArrayBuffer(length, { maxByteLength });
        new Uint8Array(buffer).set(this.take(length));
        return this.add(buffer);
      }
      case "r": return this.error();
      case "\\": return this.host(String.fromCharCode(this.byte()));
      // Older versions had no mark for those of Blink.
      default: return this.host(tag);
    }
  }

  /** The next value, or the reader itself at the end of a list. */
  until(end) {
    const start = this.at;
    if (this.tag() === end) return this;
    this.at = start;
    return this.value();
  }

  properties(object, end) {
    for (let key; (key = this.until(end)) !== this; ) {
      // `__proto__` is a name like any other here.
      Object.defineProperty(object, key, {
        value: this.value(), writable: true, enumerable: true, configurable: true,
      });
    }
    return object;
  }

  viewOf(buffer) {
    const tag = String.fromCharCode(this.byte());
    const [offset, length] = [this.varint(), this.varint()];
    // Whether it follows the length of its buffer.
    const isTracking = this.version >= 14 && this.varint() & 1;
    const type = VIEWS[tag];
    if (!type) throw new Unsupported("an unknown kind of array");
    if (isTracking) return this.add(new type(buffer, offset));
    return this.add(new type(buffer, offset, length / (type.BYTES_PER_ELEMENT ?? 1)));
  }

  error() {
    const id = this.objects.push(null) - 1;
    let type = Error;
    const parts = {};
    for (;;) {
      const tag = String.fromCharCode(this.byte());
      if (tag === ".") break;
      if (tag in ERRORS) type = ERRORS[tag];
      else if (tag === "m") parts.message = this.value();
      else if (tag === "s") parts.stack = this.value();
      else if (tag === "c") parts.cause = this.value();
      else throw new Unsupported("an unknown part of an error");
    }
    const error = "cause" in parts ? new type("", { cause: parts.cause }) : new type("");
    for (const name of ["message", "stack"]) {
      if (name in parts) {
        Object.defineProperty(error, name, {
          value: parts[name], writable: true, enumerable: false, configurable: true,
        });
      }
    }
    return (this.objects[id] = error);
  }

  /** What only browsers have. */
  host(tag) {
    switch (tag) {
      case "i":
      case "e": return this.add(this.blob(this.varint()));
      case "K": return this.add(this.key());
      default: throw new Unsupported(`an object of the kind ${JSON.stringify(tag)}`);
    }
  }

  blob(index) {
    const blob = this.blobs[index];
    if (!blob) throw new Unsupported("a file is missing");
    return blob;
  }

  key() {
    const kind = this.byte();
    let algorithm;
    let format = "raw";
    const isPublic = () => {
      const type = this.varint();
      format = type === 1 ? "spki" : "pkcs8";
    };
    const name = () => ({ name: ALGORITHMS[this.varint()] });
    switch (kind) {
      case 1:
        algorithm = name();
        this.varint();
        break;
      case 2: {
        const length = this.varint() * 8;
        algorithm = { name: "HMAC", hash: HASHES[this.varint()], length };
        break;
      }
      case 4:
        algorithm = name();
        isPublic();
        this.varint();
        this.take(this.varint());
        algorithm.hash = HASHES[this.varint()];
        break;
      case 5:
        algorithm = name();
        isPublic();
        algorithm.namedCurve = CURVES[this.varint()];
        break;
      case 6:
        algorithm = name();
        break;
      case 7:
      case 8:
      case 9:
        algorithm = name();
        isPublic();
        break;
      default:
        throw new Unsupported("an unknown kind of key");
    }
    if (!algorithm.name) throw new Unsupported("an unknown kind of key");
    const bits = this.varint();
    const usages = USAGES.filter((_, i) => bits & (2 << i));
    const data = this.take(this.varint()).slice();
    const index = this.wanted.push([format, data, algorithm, (bits & 1) === 1, usages]) - 1;
    return this.keys[index] ?? {};
  }
}

async function readValue(bytes, blobs) {
  const first = new Reader(bytes, blobs, []);
  const value = first.read();
  if (!first.wanted.length) return value;
  const keys = await Promise.all(first.wanted.map((key) => crypto.subtle.importKey(...key)));
  return new Reader(bytes, blobs, keys).read();
}

/** See `Json` in `indexed_db.rs`. */
function readKey(key) {
  const [[kind, value]] = Object.entries(key);
  switch (kind) {
    case "n": return Number(value);
    case "d": return new Date(Number(value));
    case "s": return value;
    case "a": return value.map(readKey);
    default: return Uint8Array.from(atob(value), (letter) => letter.charCodeAt(0)).buffer;
  }
}

async function get(name) {
  const response = await fetch(name);
  if (!response.ok) throw new Error(`${name} is not there`);
  return response.arrayBuffer();
}

/** The records in a file of `write_parts`. */
async function* recordsIn(file) {
  const buffer = await get(file);
  const view = new DataView(buffer);
  let at = 0;
  const next = () => {
    const length = view.getUint32(at, true);
    at += 4 + length;
    return new Uint8Array(buffer, at - length, length);
  };
  const json = () => JSON.parse(new TextDecoder().decode(next()));
  while (at < buffer.byteLength) yield { key: json(), value: next(), blobs: json() };
}

async function readBlob(about) {
  if (!about) return null;
  const bytes = await get(about.from);
  return "name" in about
    ? new File([bytes], about.name, { type: about.type, lastModified: about.time })
    : new Blob([bytes], { type: about.type });
}

const result = (request) =>
  new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error("a database is in use"));
  });

const finished = (transaction) =>
  new Promise((resolve, reject) => {
    transaction.oncomplete = resolve;
    transaction.onabort = () => reject(transaction.error ?? new Error("a database gave up"));
  });

/** Puts `value` at the path of a key, making the objects on the way. */
function place(object, path, value) {
  const names = path.split(".");
  const last = names.pop();
  for (const name of names) {
    if (!Object.hasOwn(object, name)) object[name] = {};
    object = object[name];
  }
  if (!Object.hasOwn(object, last)) object[last] = value;
}

let skipped = 0;

function skip(store, error) {
  skipped++;
  console.warn(`An item of ${store.name} was left out: ${error}`);
}

async function writeStore(database, store) {
  const hasKeys = store.keyPath === null;
  for (const file of store.files) {
    // A transaction ends when there is nothing to do for it, so everything has to be ready.
    const ready = [];
    for await (const record of recordsIn(file)) {
      try {
        const key = readKey(record.key);
        const value = await readValue(record.value, await Promise.all(record.blobs.map(readBlob)));
        // The other browser adds a key that it has made up only when it reads the value.
        if (!hasKeys && store.autoIncrement) place(value, store.keyPath, key);
        ready.push([value, key]);
      } catch (error) {
        skip(store, error);
      }
    }
    const transaction = database.transaction(store.name, "readwrite");
    const objects = transaction.objectStore(store.name);
    const end = finished(transaction);
    for (const [value, key] of ready) {
      try {
        const request = hasKeys ? objects.put(value, key) : objects.put(value);
        request.onerror = (event) => {
          // The others can still go in.
          event.preventDefault();
          event.stopPropagation();
          skip(store, request.error);
        };
      } catch (error) {
        skip(store, error);
      }
    }
    await end;
  }
  // The next key that the store makes up must not be one that it has had before.
  if (store.autoIncrement && store.nextKey > 1) {
    const transaction = database.transaction(store.name, "readwrite");
    const objects = transaction.objectStore(store.name);
    const end = finished(transaction);
    const last = store.nextKey - 1;
    if ((await result(objects.count(last))) === 0) {
      const value = {};
      if (!hasKeys) place(value, store.keyPath, last);
      hasKeys ? objects.put(value, last) : objects.put(value);
      objects.delete(last);
    }
    await end;
  }
}

async function writeDatabase(about) {
  // A move that was cut off may have left one.
  await result(indexedDB.deleteDatabase(about.name));
  const opening = indexedDB.open(about.name, about.version);
  opening.onupgradeneeded = () => {
    for (const { name, keyPath, autoIncrement, indexes } of about.stores) {
      const store = opening.result.createObjectStore(name, { keyPath, autoIncrement });
      for (const { name, keyPath, unique, multiEntry } of indexes) {
        store.createIndex(name, keyPath, { unique, multiEntry });
      }
    }
  };
  const database = await result(opening);
  for (const store of about.stores) await writeStore(database, store);
  database.close();
}

async function move() {
  const list = JSON.parse(new TextDecoder().decode(await get("list.json")));
  for (const [name, value] of list.localStorage) localStorage.setItem(name, value);
  for (const database of list.databases) await writeDatabase(database);
}

// Not from a service worker or a frame.
if (globalThis.document && window === window.top) {
  const pulse = setInterval(() => fetch("alive"), 10_000);
  move()
    .then(() => ({ skipped }), (error) => ({ error: String(error) }))
    .then((result) => {
      clearInterval(pulse);
      return fetch(`done?${encodeURIComponent(JSON.stringify(result))}`);
    });
}
