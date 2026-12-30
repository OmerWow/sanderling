(() => {
  const host = document.createElement("section");
  document.body.append(host);
  const tag = "x-post-step";
  const order = [];
  class Step extends HTMLElement {
    connectedCallback() { order.push("+" + this.id); }
    disconnectedCallback() { order.push("-" + this.id); }
  }
  customElements.define(tag, Step);
  const first = document.createElement(tag);
  first.id = "first";
  const last = document.createElement(tag);
  last.id = "last";
  const text = document.createTextNode("tail");
  const note = document.createComment("anchor");
  host.appendChild(text);
  host.insertBefore(note, text);
  host.insertBefore(first, note);
  host.appendChild(last);
  const observer = new MutationObserver(() => {});
  observer.observe(host, {childList: true});
  const remove = node => {
    const before = node.previousSibling;
    const after = node.nextSibling;
    node.remove();
    const changes = observer.takeRecords();
    if (changes.length !== 1 || changes[0].previousSibling !== before ||
        changes[0].nextSibling !== after || changes[0].removedNodes[0] !== node ||
        node.parentNode || node.previousSibling || node.nextSibling ||
        (before ? before.nextSibling : host.firstChild) !== after ||
        (after ? after.previousSibling : host.lastChild) !== before)
      throw Error("wrong sibling or childList record");
  };
  remove(note);
  remove(first);
  remove(last);
  remove(text);
  observer.disconnect();
  if (host.childNodes.length || order.join() !== "+first,+last,-first,-last")
    throw Error("custom element removal order");
  const fragment = document.createDocumentFragment();
  const group = document.createElement("div");
  const shadow = group.attachShadow({mode:"open"});
  shadow.append(last, document.createElement("slot"));
  group.appendChild(first);
  fragment.append(note, text, group);
  host.replaceChildren(fragment);
  if (first.assignedSlot !== shadow.lastChild || fragment.firstChild || !last.isConnected)
    throw Error("shadow insertion");
  // An earlier script can change a later target before its callback.
  const calls = window.__postCalls = [];
  const script = (source) => {
    const node = document.createElement("script");
    node.textContent = source;
    return node;
  };
  host.appendChild(script("window.__postCalls.push('alone')"));
  const a = script("window.__postCalls.push('a'); document.currentScript.nextElementSibling.dataset.changed = 'yes'");
  const b = script("window.__postCalls.push('b-' + document.currentScript.dataset.changed)");
  const more = document.createDocumentFragment();
  more.append(a, document.createTextNode("middle"), b);
  host.appendChild(more);
  host.remove();
  delete window.__postCalls;
  return JSON.stringify({order, calls});
})()
