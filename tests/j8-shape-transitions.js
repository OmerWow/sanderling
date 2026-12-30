(() => {
    "use strict";
    function check(ok, name) {
        if (!ok) throw new Error("wrong shape after " + name);
    }
    const names = ["", "a", "a\0", "a\0b", "π", "🦆", "ππa", "πππ", "name5", "name56",
                   "longer than the inline string buffer", "constructor", "__proto__"];
    const retained = [];
    function make(key, kind, i) {
        const out = { first: i, tag: "ok" };
        const descriptor = kind === 0
            ? { value: i + 1, writable: true, configurable: true, enumerable: true }
            : kind === 1
            ? { value: i + 2, writable: false, configurable: true, enumerable: false }
            : { get() { return this.first + 3; }, configurable: true, enumerable: true };
        Object.defineProperty(out, key, descriptor);
        out.last = i - 1;
        return out;
    }
    function read(obj, key) {
        return obj[key] + obj.first - obj.last;
    }
    for (let i = 0; i < 7200; ++i) {
        const key = names[i < 1200 ? 1 : i % names.length];
        const kind = i < 1200 ? 0 : i % 3;
        const obj = make(key, kind, i);
        check(Object.getPrototypeOf(obj) === Object.prototype, "prototype");
        check(read(obj, key) === i + 2 + kind, "dispatch " + i);
        check(Object.hasOwn(obj, key) && Object.keys(obj).includes(key) === (kind !== 1), "descriptor");
        const alias = obj;
        if (i % 17 === 0) {
            delete alias[key];
            Object.defineProperty(alias, key, { value: -i-1, enumerable: true });
            check(read(obj, key) === -i, "delete and redefine");
        } else if (i % 11 === 0) {
            Object.freeze(obj);
            check(Object.isFrozen(alias) && read(alias, key) === i + 2 + kind, "freeze");
        } else if (i % 7 === 0) {
            Object.seal(alias);
            check(Object.isSealed(obj) && read(obj, key) === i + 2 + kind, "seal");
        } else if (i % 13 === 0) {
            retained.push([obj, key, i + 2 + kind]);
        }
    }
    for (const [obj, key, expected] of retained)
        check(read(obj, key) === expected, "retained object");
    return "transitions ok";
})()
