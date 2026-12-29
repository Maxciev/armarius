// What is taken out of a book's pages before they are shown: whatever could run, or ask the network
// for something. In plain JavaScript, its types beside it (`bookGuard.d.ts`): the window's reader
// imports it from here (handed on by `reading.ts`, which is read at the start, it had the bundler
// cut the first file in pieces), and the library in a browser gets this same file as it is
// (`src-tauri/src/served/pages.rs`). It imports nothing.

/**
 * What a web view shows as a page: what says it is markup, and what says nothing it knows, whose
 * kind it guesses from the first letters. A book gives its files the type it wants.
 */
const MARKUP = /html|xml/i;
const GUESSED = /^(?!\s*[\w.+-]+\/[\w.+-]+)|unknown|^\s*text\/(?!css)/i;

/** Elements that run code, load another document, or send the reader elsewhere. */
const UNSAFE = "script, iframe, frame, frameset, object, embed, applet, base, meta[http-equiv], link[rel~='import'], link[rel~='preload'], link[rel~='prefetch']";
const ADDRESSES = ["href", "src", "action", "formaction", "poster", "data"];

/** The type a page is read as: the parser knows only these, and refuses any other. */
const readAs = (type) => (/svg/i.test(type) ? "image/svg+xml" : /xhtml/i.test(type) ? "application/xhtml+xml" : /xml/i.test(type) ? "application/xml" : "text/html");

/** An address that is code. The spaces and line ends an address loses when it is followed are taken out first. */
// eslint-disable-next-line no-control-regex -- a web view skips the control characters too
const isCode = (address) => /^((java|vb)script:|data:text\/(html|xml)|data:(application|image)\/[\w.+-]*xml)/i.test(address.replace(/[\u0000-\u0020]/g, ""));

/**
 * An address that leaves the book (session 75b): one of the network (`https:`, `http:`, `//…`) or
 * of any other place with a scheme of its own (`file:`…). By the time a page is cleaned, the engine
 * has made the book's own files `blob:` addresses; a picture may be written in the page (`data:`).
 * The spaces and line ends an address loses when it is followed are taken out first.
 */
// eslint-disable-next-line no-control-regex -- a web view skips the control characters too
const isFar = (address) => ((a) => /^[\\/]{2}/.test(a) || (/^[a-z][\w+.-]*:/i.test(a) && !/^(blob|data):/i.test(a)))(address.replace(/[\u0000-\u0020]/g, ""));

/** The attributes that make a page ask for a file, but on a link (`a`, `area`), followed only when pressed. */
const FETCHED = ["src", "srcset", "imagesrcset", "href", "poster", "background", "data", "action", "formaction", "lowsrc", "dynsrc", "longdesc", "manifest", "icon"];

/** Whether one of the addresses of an attribute leaves the book (a `srcset` holds several, between sizes). */
const anyFar = (value, many) => (many ? value.split(/[\s,]+/).some(isFar) : isFar(value));

/**
 * A style with every address that leaves the book taken out: `url(…)` becomes `none`, an
 * `@import` of such an address goes, and so does such an address written as text where a picture
 * may be given (`image-set("…" 1x)`). A style may write its letters as escapes (`u\72 l(` is
 * `url(`): they are read first, only when something is taken out. A style that asks nothing is
 * left as it was.
 */
export function cleanStyle(text) {
  if (!/url|@import|image-set|\\/i.test(text)) return text;
  // (an escape kept as it is when what it stands for could change the style's shape: a quote, a bracket, a line end)
  const read = text.replace(/\\([0-9a-f]{1,6})[ \t\n\r\f]?|\\([g-z])/gi, (whole, hex, letter) => {
    if (letter) return letter;
    const code = parseInt(hex ?? "", 16);
    const char = code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : "";
    return /^[\w:/.@%?=&#~+-]$/.test(char) ? char : whole;
  });
  let changed = false;
  const far = (whole, address, instead) => (isFar(address) ? ((changed = true), instead) : whole);
  const clean = read
    .replace(/@import\s*(?:url\(\s*)?(["']?)([^"')\s;]*)\1\s*\)?[^;{}]*;?/gi, (whole, _q, address) => far(whole, address, ""))
    .replace(/url\(\s*(["']?)([^"')]*?)\1\s*\)/gi, (whole, _q, address) => far(whole, address, "none"))
    .replace(/(?<!content\s*:[^;{}]*)(["'])([^"'\n]*)\1/gi, (whole, quote, address) => far(whole, address, `${quote}${quote}`));
  return changed ? clean : text;
}

/**
 * A style whose justified text is justified only while the reader wants it (`ReadingLook.justify`):
 * the book's "justify" becomes a value the page's own style may change (`pageStyles`). Said anew
 * for the whole page, it would put its centred titles at the start of the line too. Where nothing
 * changes it, as in a browser, the text is justified as the book says.
 */
export function justifyByChoice(text) {
  return text.replace(/(?<![\w-])((?:-epub-)?text-align\s*:\s*)justify(?![\w-])/gi, "$1var(--armarius-justify, justify)");
}

/**
 * A cover page as calibre writes it, every book it converted having one: a drawing of one picture,
 * which asks to be stretched to the page (`preserveAspectRatio="none"`). It keeps its proportions,
 * as calibre does when asked to (`xMidYMid meet`, its other choice).
 */
function coverWhole(doc) {
  for (const svg of doc.querySelectorAll("svg")) {
    const parts = [...svg.children].filter((el) => !["title", "desc"].includes(el.localName));
    if (svg.getAttribute("preserveAspectRatio")?.trim() === "none" && parts.length === 1 && parts[0].localName === "image") svg.setAttribute("preserveAspectRatio", "xMidYMid meet");
  }
}

/**
 * Takes out of a page the elements that are never shown. A place in a page (a CFI) counts its
 * elements: a page read from the book, not from the screen, is counted as the one shown once these
 * are gone (`reader/notesKept.ts`).
 */
export function dropUnsafe(doc) {
  for (const el of [...doc.querySelectorAll(UNSAFE)]) el.remove();
  // (a link's address given by an animation)
  for (const el of [...doc.querySelectorAll("animate, set")]) if (/href$/i.test(el.getAttribute("attributeName") ?? "")) el.remove();
}

/**
 * A page of a book with everything that could run code taken out: scripts, frames, plug-ins,
 * `on…` attributes, `javascript:` addresses. A book is content from anywhere; it only shows text
 * and pictures here. Nor does it ask the network for anything (session 75b): an address that leaves
 * the book is taken out of every attribute and style but a link's, so that whoever made the book
 * does not learn when it is read, nor from where. The book's own pictures stay.
 */
export function cleanMarkup(text, type) {
  if (!MARKUP.test(type) && !GUESSED.test(type)) return text;
  const as = readAs(type);
  let doc = new DOMParser().parseFromString(text, as);
  // a page that is not well formed is read the forgiving way, as the engine itself would
  if (doc.querySelector("parsererror") && as !== "text/html") doc = new DOMParser().parseFromString(text, "text/html");
  dropUnsafe(doc);
  // (a sheet that would write the page anew, with what it likes in it; a sheet elsewhere)
  for (const node of [...doc.childNodes]) {
    if (node.nodeType !== 7 || node.nodeName !== "xml-stylesheet") continue;
    const said = node.nodeValue ?? "";
    if (!/type\s*=\s*["']text\/css["']/.test(said) || isFar(/href\s*=\s*["']([^"']*)["']/.exec(said)?.[1] ?? "")) node.remove();
  }
  for (const el of [...doc.querySelectorAll("style")]) if (el.textContent) el.textContent = justifyByChoice(cleanStyle(el.textContent));
  const drawing = (el) => el.namespaceURI === "http://www.w3.org/2000/svg";
  for (const el of [...doc.querySelectorAll("*")]) {
    const link = el.localName === "a" || el.localName === "area";
    for (const attr of [...el.attributes]) {
      const name = attr.name.toLowerCase().replace(/^.*:/, "");
      if (name.startsWith("on") || (ADDRESSES.includes(name) && isCode(attr.value) && !(el.localName === "img" || el.localName === "image"))) el.removeAttributeNode(attr);
      else if (name === "ping" || (FETCHED.includes(name) && !(link && name === "href") && anyFar(attr.value, name.endsWith("srcset")))) el.removeAttributeNode(attr);
      // (a style, and a drawing's colours, masks and filters, which may name an address too)
      else if (name === "style" || (drawing(el) && attr.value.includes("("))) {
        const clean = justifyByChoice(cleanStyle(attr.value));
        if (clean !== attr.value) attr.value = clean;
      }
    }
  }
  coverWhole(doc);
  return new XMLSerializer().serializeToString(doc);
}

/** Has the engine clean every page of the book and its style sheets, and refuse its script files. */
export function guardBook(book) {
  book.transformTarget?.addEventListener("data", (event) => {
    const detail = event.detail;
    const type = String(detail.type ?? "");
    if (/^\s*text\/css/i.test(type)) {
      detail.data = Promise.resolve(detail.data).then(async (data) => (data ? justifyByChoice(cleanStyle(typeof data === "string" ? data : await data.text())) : data));
      return;
    }
    if (!MARKUP.test(type) && !GUESSED.test(type)) return;
    detail.data = Promise.resolve(detail.data).then(async (data) => {
      if (!data) return data;
      const text = typeof data === "string" ? data : await data.text();
      // (a font or a picture whose type says nothing is left as it is)
      return MARKUP.test(type) || /^[\s\uFEFF]*</.test(text) ? cleanMarkup(text, type) : data;
    });
  });
  book.transformTarget?.addEventListener("load", (event) => {
    const detail = event.detail;
    if (detail.isScript) detail.allow = false;
  });
}
