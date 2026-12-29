// Compare observable state with a stock build before scoring the parser experiment.
(() => {
  const style = document.createElement("style");
  style.textContent = [
    "body{margin:32px;font:17px/24px sans-serif;color:#152841;background:#f1f3f6}",
    "section{box-sizing:border-box;width:510px;background:white;padding:12px 24px}",
    "article{display:flex;justify-content:space-between;border-bottom:1px solid #ccd8e3}",
    "article:nth-child(2n){color:#236f60}article:has(b){border-left:4px solid #bf4e29}",
    "main{padding:12px 0}label{display:block}"
  ].join("");
  document.head.append(style);
  const root = document.createElement("section");
  document.body.append(root);
  root.innerHTML = "<div><i>old</i></div>tail";
  const held = root.firstChild;
  const live = root.childNodes;
  const obs = new MutationObserver(() => {});
  obs.observe(root, {childList:true, subtree:true});
  function changes() {
    const names = nodes => Array.from(nodes, n => n.nodeName).join("/");
    return obs.takeRecords().map(r => [r.target === root, names(r.addedNodes),
      names(r.removedNodes), r.previousSibling === null, r.nextSibling === null]);
  }
  root.innerHTML = " start <div id=\"first\"><b>A &amp; B</b><br> next </div> \n <i>x</i> end ";
  const trace = [changes(), held.isConnected, held.outerHTML, live.length,
    root.textContent, document.getElementById("first") === live[1]];
  const keep = root.children[0];
  root.innerHTML = "<ul>" + "<li><span>row</span></li>".repeat(100) + "</ul>";
  trace.push(changes(), live.length, keep.parentNode === null, keep.lastChild.data);
  let rows = "";
  for (let i = 0; i < 9; i++) {
    const text = i % 3 === 0 ? "<b>Ready</b>" : "<span>Queued</span>";
    rows += "<article><span>Item " + (i + 1) + "</span>" + text + "</article>";
  }
  root.innerHTML = rows;
  trace.push(changes(), root.firstChild.nextSibling === live[1],
    live[7].previousSibling === live[6], root.lastChild === live[8]);
  root.children[3].innerHTML = "<span>Changed</span><b>Ready</b>";
  trace.push(changes());
  obs.disconnect();
  const wrap = document.createElement("main");
  document.body.append(wrap);
  wrap.attachShadow({mode:"open"}).innerHTML = "<slot name=\"tag\"></slot><slot></slot>";
  wrap.innerHTML = "plain <strong slot=\"tag\">Assigned </strong><em>after</em>";
  for (const slot of wrap.shadowRoot.querySelectorAll("slot")) {
    trace.push(slot.assignedNodes().map(n => n.textContent));
  }
  const form = document.createElement("form");
  document.body.append(form);
  form.innerHTML = '<label><input name="x" type="radio" checked="">One</label>' +
    '<label><input name="x" type="radio" checked="">Two</label><button>Save</button>';
  trace.push(Array.from(form.elements, el => [el.form === form, !!el.checked]));
  const table = document.createElement("table");
  table.innerHTML = "<tr><td>one<td>two";
  const template = document.createElement("template");
  template.innerHTML = "<div>template</div>";
  const detached = document.createElement("div");
  detached.innerHTML = "<p>before</p>";
  detached.insertAdjacentHTML("afterbegin", "a<i>b</i>c");
  const range = document.createRange();
  range.selectNodeContents(detached);
  const frag = range.createContextualFragment("<b>word</b> tail");
  trace.push(table.innerHTML, template.content.firstChild.outerHTML, detached.innerHTML,
    frag.childNodes.length, frag.textContent);
  const callbacks = [];
  customElements.define("x-fragment-test", class extends HTMLElement {
    connectedCallback() { callbacks.push("connected"); }
    disconnectedCallback() { callbacks.push("disconnected"); }
  });
  const box = document.createElement("div");
  document.body.append(box);
  box.innerHTML = "<x-fragment-test></x-fragment-test>";
  box.innerHTML = "<div>Done</div>";
  trace.push(callbacks);
  const deep = document.createElement("div");
  for (const depth of [1, 127, 128, 129]) {
    deep.innerHTML = "<div>".repeat(depth) + "nested" + "</div>".repeat(depth);
    trace.push(deep.querySelectorAll("div").length, deep.textContent);
  }
  return JSON.stringify([trace, document.body.innerHTML]);
})()
