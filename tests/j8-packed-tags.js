// Adjacent slots have identical lengths and the same first and last bytes.
(() => {
    "use strict";
    const names = ["a0z", "a1z", "a2z", "a3z", "a4z", "a5z", "a6z", "a7z",
                   "a8z", "a9z", "a\0z", "a😀z", "𐐀", "00", ""];
    const proto = { get aXz() { return this.a0z; } };
    function check(obj, count, at, n) {
        const keys = Object.keys(obj);
        if (keys.length !== count || Object.hasOwn(obj, "aXz") || "aYz" in obj)
            throw new Error("wrong property count or collision");
        for (let j = 0; j < names.length; j++) {
            const k = names[(at + j) % names.length];
            if (j < count) {
                if (keys[j] !== k || obj[k] !== n + j || !Object.hasOwn(obj, k))
                    throw new Error("wrong slot or order");
            } else if (k in obj) {
                throw new Error("false match");
            }
        }
        if (obj.aXz !== obj.a0z) throw new Error("prototype getter");
    }
    for (let n = 0; n < 960; n++) {
        const at = Math.floor(n / 16) % names.length;
        const count = n % 16;
        const o = Object.create(proto);
        for (let j = 0; j < count; j++) o[names[(at + j) % names.length]] = n + j;
        check(o, count, at, n);
        if (count) {
            const k = names[at];
            Object.defineProperty(o, k, {get() { return n; }, enumerable:true, configurable:true});
            check(o, count, at, n);
            delete o[k];
            if (Object.hasOwn(o, k) || k in o) throw new Error("deleted key found");
            o[k] = -1;
            if (o[k] !== -1 || Object.keys(o).pop() !== k) throw new Error("reinsert");
        }
        Object.freeze(o);
        if (!Object.isFrozen(o) || "aYz" in o) throw new Error("frozen lookup");
    }
    return "packed ok";
})()
