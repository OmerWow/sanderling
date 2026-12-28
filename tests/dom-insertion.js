(() => {
  let connected = 0;
  const box = document.createElement("div");
  document.body.append(box);
  const early = document.createElement("x-counter");
  box.append(early);
  class Counter extends HTMLElement {
    connectedCallback() { connected++; }
  }
  customElements.define("x-counter", Counter);
  const late = document.createElement("x-counter");
  box.append(late);
  if (!(early instanceof Counter && late instanceof Counter) || connected !== 2) return "upgrade";
  class Push extends HTMLButtonElement {}
  customElements.define("x-push", Push, { extends: "button" });
  const button = document.createElement("button", { is: "x-push" });
  const other = document.createElement("div", { is: "x-push" });
  box.append(button, other);
  if (!(button instanceof Push) || other instanceof Push || document.createElement("button") instanceof Push) return "is";
  const host = document.createElement("div");
  const root = host.attachShadow({ mode: "open" });
  host.append(button);
  const outer = document.createElement("section");
  root.append(outer);
  const slot = document.createElement("slot");
  outer.append(slot);
  if (slot.assignedNodes()[0] !== button) return "detached";
  box.append(host);
  const first = document.createElement("slot");
  outer.prepend(first);
  if (first.assignedNodes()[0] !== button || slot.assignedNodes().length) return "reassign";
  first.remove();
  if (slot.assignedNodes()[0] !== button) return "removal";
  const otherDoc = document.implementation.createHTMLDocument("");
  const part = otherDoc.createDocumentFragment();
  const a = otherDoc.createElement("i");
  const b = otherDoc.createTextNode("text");
  part.append(a, b);
  const observer = new MutationObserver(() => {});
  observer.observe(box, { childList: true });
  box.appendChild(part);
  const records = observer.takeRecords();
  if (part.firstChild || a.ownerDocument !== document || b.ownerDocument !== document) return "adopt";
  if (records.length !== 1 || records[0].addedNodes.length !== 2 || records[0].previousSibling !== host) return "mutation";
  other.appendChild(a);
  if (a.parentNode !== other || b.previousSibling !== host) return "move";
  observer.disconnect();
  box.remove();
  return "insertion ok";
})()
