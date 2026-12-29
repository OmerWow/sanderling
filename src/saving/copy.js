// Writes the page down as it is now, as HTML without scripts, for a file that needs nothing else.
// Runs in the page as `(code)(mark)`. Where something has to be fetched or put together first, the
// HTML has the mark and a number, and the list says what belongs there.
(mark) => {
  if (!/^(text\/html|application\/xhtml\+xml)$/.test(document.contentType)) return "";
  // Elements that are made here do nothing: no scripts run, and nothing loads.
  const inert = document.implementation.createHTMLDocument("");
  const SVG = "http://www.w3.org/2000/svg";
  const XLINK = "http://www.w3.org/1999/xlink";
  const wanted = [];
  const numbers = new Map();

  const want = (item) => {
    const key = JSON.stringify(item);
    if (!numbers.has(key)) numbers.set(key, wanted.push(item) - 1);
    return `${mark}${numbers.get(key)}_`;
  };
  const absolute = (url, base) => {
    try {
      return new URL(url, base).href;
    } catch {
      return "";
    }
  };
  const file = (url, base) => {
    const whole = absolute(url, base);
    return whole.startsWith("data:") ? whole : want({ kind: "file", url: whole });
  };
  const css = (text, base, media) => {
    const style = inert.createElement("style");
    if (media) style.setAttribute("media", media);
    style.textContent = want({ kind: "css", text, url: base });
    return style;
  };
  const rulesOf = (sheet) => {
    try {
      return [...sheet.cssRules].map((rule) => rule.cssText).join("\n");
    } catch {
      return "";
    }
  };
  const adopted = (root, base) =>
    [...(root.adoptedStyleSheets ?? [])].map((sheet) => css(rulesOf(sheet), base, sheet.media?.mediaText));

  // Puts a picture in the place of something that only a script can draw.
  const picture = (from, width, height) => {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    canvas.getContext("2d").drawImage(from, 0, 0, width, height);
    const image = inert.createElement("img");
    for (const { name, value } of from.attributes) {
      if (name !== "src" && !/^on/i.test(name)) image.setAttribute(name, value);
    }
    image.setAttribute("src", canvas.toDataURL());
    return image;
  };

  // Returns what stands for a node, or null for nothing.
  const copy = (from, base) => {
    if (from.nodeType === Node.TEXT_NODE || from.nodeType === Node.CDATA_SECTION_NODE) {
      return inert.importNode(from, false);
    }
    if (from.nodeType !== Node.ELEMENT_NODE) return null;
    const name = from.localName;
    switch (name) {
      case "script":
      case "noscript":
      case "template":
      case "base":
      case "object":
      case "embed":
      case "track":
        return null;
      case "source":
        return null;
      case "meta":
        // The file has its own.
        return from.hasAttribute("http-equiv") || from.hasAttribute("charset")
          ? null
          : inert.importNode(from, false);
      case "canvas":
      case "video":
        try {
          const [width, height] = [from.videoWidth ?? from.width, from.videoHeight ?? from.height];
          if (width && height) return picture(from, width, height);
        } catch {
          // It has pictures of other sites, which cannot be read.
        }
        break;
      case "style":
        // Scripts add rules without writing them into the text.
        if (from.sheet?.disabled) return null;
        return css(from.textContent.trim() ? from.textContent : rulesOf(from.sheet ?? {}), base, from.media);
      case "link": {
        const kinds = new Set((from.rel ?? "").toLowerCase().split(/\s+/));
        if (kinds.has("stylesheet") && !kinds.has("alternate") && from.href && !from.disabled) {
          const style = inert.createElement("style");
          if (from.media) style.setAttribute("media", from.media);
          style.textContent = want({ kind: "sheet", url: from.href });
          return style;
        }
        if (!kinds.has("icon") || !from.href) return null;
      }
    }

    const to = inert.importNode(from, false);
    for (const { name } of [...to.attributes]) {
      if (/^(on|srcdoc$|integrity$|nonce$|crossorigin$|ping$|autofocus$|autoplay$|loading$|srcset$|sizes$)/i.test(name)) {
        to.removeAttribute(name);
      }
    }
    const style = from.getAttribute("style");
    if (style && /url\(/i.test(style)) to.setAttribute("style", want({ kind: "style", text: style, url: base }));
    if (from.hasAttribute("background")) to.setAttribute("background", file(from.getAttribute("background"), base));

    switch (name) {
      case "a":
      case "area": {
        for (const link of ["href", "xlink:href"]) {
          const href = from.getAttribute(link);
          if (href === null || href.startsWith("#")) continue;
          const whole = absolute(href, base);
          if (/^(https?|mailto|tel):/.test(whole)) to.setAttribute(link, whole);
          else to.removeAttribute(link);
        }
        break;
      }
      case "link":
        to.setAttribute("href", file(from.href, base));
        break;
      case "img": {
        // The one that shows, which is most likely still in the cache.
        const src = from.currentSrc || from.src;
        if (src) to.setAttribute("src", file(src, base));
        break;
      }
      case "image":
      case "feImage":
        if (from.namespaceURI === SVG) {
          const href = from.getAttribute("href") ?? from.getAttributeNS(XLINK, "href");
          to.removeAttributeNS(XLINK, "href");
          if (href) to.setAttribute("href", href.startsWith("#") ? href : file(href, base));
        }
        break;
      case "video":
        to.removeAttribute("src");
        if (from.poster) to.setAttribute("poster", file(from.poster, base));
        break;
      case "audio":
        to.removeAttribute("src");
        break;
      case "form":
        to.removeAttribute("action");
        break;
      case "button":
        to.removeAttribute("formaction");
        break;
      case "input":
        to.removeAttribute("formaction");
        if (from.type === "image" && from.src) to.setAttribute("src", file(from.src, base));
        if (from.type === "password" || from.type === "file") {
          to.removeAttribute("value");
        } else {
          to.setAttribute("value", from.value);
          to.toggleAttribute("checked", from.checked);
        }
        break;
      case "textarea":
        to.textContent = from.value;
        return to;
      case "option":
        to.toggleAttribute("selected", from.selected);
        break;
      case "iframe":
      case "frame": {
        to.removeAttribute("src");
        let inside = null;
        try {
          inside = from.contentDocument;
        } catch {}
        if (inside?.documentElement) to.setAttribute("srcdoc", want({ kind: "page", text: whole(inside) }));
        return to;
      }
    }
    if (from.shadowRoot) {
      const root = inert.createElement("template");
      root.setAttribute("shadowrootmode", "open");
      root.content.append(...copies(from.shadowRoot, base), ...adopted(from.shadowRoot, base));
      to.append(root);
    }
    to.append(...copies(from, base));
    return to;
  };
  const copies = (from, base) => [...from.childNodes].map((child) => copy(child, base)).filter(Boolean);

  const whole = (from) => {
    const base = from.baseURI;
    const to = copy(from.documentElement, base);
    const styles = adopted(from, base);
    if (styles.length) (to.querySelector("head") ?? to).append(...styles);
    return (from.compatMode === "CSS1Compat" ? "<!DOCTYPE html>" : "") + to.outerHTML;
  };
  return JSON.stringify({ html: whole(document), wanted });
}
