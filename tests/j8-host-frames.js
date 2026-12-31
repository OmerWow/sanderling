// Exercise the live vp slots with and without argument conversion and reentry.
(() => {
    "use strict";
    function check(actual, expected) {
        if (!Object.is(actual, expected)) throw Error(String(actual) + " != " + String(expected));
    }

    const node = document.createElement("div");
    const get = node.getAttribute;
    const set = node.setAttribute;
    for (let n = 0; n < 2048; ++n) {
        const value = String(n);
        node.setAttribute("data-n", value);
        check(node.getAttribute("data-n"), value);
        check(node.hasChildNodes(), false);
    }

    let visits = 0;
    const name = {
        toString() {
            ++visits;
            set.call(node, "data-side", "nested");
            check(node.cloneNode(false).getAttribute("data-side"), "nested");
            return "data-n";
        }
    };
    check(get.call(node, name), "2047");
    check(visits, 1);
    const token = {};
    const bad = { toString() { ++visits; throw token; } };
    let caught;
    try { set.call(node, name, bad); } catch (error) { caught = error; }
    check(caught, token);
    check(visits, 3);
    check(node.getAttribute("data-n"), "2047");

    let invalid = 0;
    for (const receiver of [null, 1, {}, Object.create(Element.prototype)]) {
        try { get.call(receiver, name); } catch (error) {
            if (!(error instanceof TypeError)) throw error;
            ++invalid;
        }
    }
    check(invalid, 4);
    check(visits, 3);
    const sentinel = document.createTextNode("!");
    node.append();
    node.append("a");
    node.append("b", sentinel);
    node.append("c", "d", "e");
    node.append("f", "g", "h", "i", "j", "k");
    node.append("l", "m", "n", "o", "p", "q", "r");
    check(node.textContent, "ab!cdefghijklmnopqr");
    check(sentinel.parentNode, node);

    // Extracted setters receive undefined for an omitted argument. Methods
    // with required WebIDL arguments must instead reject the call.
    const id = Object.getOwnPropertyDescriptor(Element.prototype, "id");
    check(id.set.call(node), undefined);
    check(id.get.call(node), "undefined");
    check(id.set.call(node, "x"), undefined);
    check(id.get.call(node), "x");
    let missing = 0;
    for (const call of [() => node.getAttribute(), () => node.setAttribute("id")]) {
        try { call(); } catch (error) {
            if (!(error instanceof TypeError)) throw error;
            ++missing;
        }
    }
    check(missing, 2);
    check(node.id, "x");

    const handler = Object.getOwnPropertyDescriptor(Document.prototype, "onreadystatechange");
    check(handler.get.call({}), undefined);
    check(handler.set.call({}, null), undefined);

    // Keep the outer arguments live while a nested conversion allocates.
    let conversions = 0;
    node.setAttribute("data-live", {
        toString() {
            const kept = [];
            for (let i = 0; i < 32768; ++i) kept.push({ i, text: String(i) });
            check(get.call(node, "id"), "x");
            ++conversions;
            return kept[17083].text;
        }
    });
    check(node.getAttribute("data-live"), "17083");
    check(conversions, 1);

    const url = new URL("one", "https://example.test/two");
    check(url.pathname, "/one");
    check(new URL(url.href).href, url.href);
    check(new Event("sample", { bubbles: true }).bubbles, true);
    return "host frames ok";
})()
