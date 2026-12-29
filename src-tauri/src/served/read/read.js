// The page a book is read on, in a browser. The engine is the one the window reads with
// (foliate-js, `engine/`), and so is what takes a book's scripts and far addresses out
// (`bookGuard.js`). The page is written by the Rust (`pages.rs`, `read`), its words with it: here is
// only what it does. Where the book was left, the size of its letters and the paper are kept in this
// browser; nothing is said to the library.
import { makeBook } from "./engine/view.js";
import { guardBook } from "./bookGuard.js";

const $ = (id) => document.getElementById(id);
const page = document.body;
const { file, name, place } = page.dataset;
const PLACE = `armarius.place.${place}`;
const LOOK = "armarius.look";
const SIZES = { least: 70, most: 220, step: 10 };
/** Ink and paper, as the window has them (`PAPER_INK`). */
const INKS = { eink: ["#22211f", "light"], cream: ["#33291b", "light"], night: ["#b9b5ab", "dark"] };

/** What this browser keeps; nothing in a window that keeps nothing. */
const kept = (key) => {
  try {
    return JSON.parse(localStorage.getItem(key)) ?? {};
  } catch {
    return {};
  }
};
const keep = (key, value) => {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // (a private window, or no room: the book is read all the same)
  }
};

const look = { size: 110, paper: matchMedia("(prefers-color-scheme: dark)").matches ? "night" : "eink", ...kept(LOOK) };
if (!(look.paper in INKS)) look.paper = "eink";
if (!Number.isFinite(look.size)) look.size = 110;

/** The styles of every page of the book: one ink, the paper showing through (`pageStyles` of the window). */
const styles = () => {
  const [ink, scheme] = INKS[look.paper];
  return `
    html { color-scheme: ${scheme}; color: ${ink} !important; background: none !important; font-size: ${look.size}% !important;
      font-family: Literata, "Iowan Old Style", "Palatino Linotype", "Noto Serif", Georgia, serif; -webkit-text-size-adjust: none; text-size-adjust: none; }
    body { background: none !important; }
    body, body *:not(svg, svg *, img) { color: inherit !important; background-color: transparent !important; text-shadow: none !important; }
    a:any-link { color: ${ink} !important; text-decoration: underline; text-underline-offset: 0.15em; }
    p, li, blockquote, dd { line-height: 1.55; -webkit-hyphens: auto; hyphens: auto; widows: 2; orphans: 2; }
    pre { white-space: pre-wrap !important; }
    ${look.paper === "night" ? "img, svg, video { filter: brightness(0.82); }" : ""}`;
};

let view = null;
let rtl = false;

const dress = () => {
  page.dataset.paper = look.paper;
  $("paper").value = look.paper;
  if (!view) return;
  const { renderer } = view;
  renderer.setAttribute("max-column-count", "1");
  renderer.setAttribute("max-inline-size", `${Math.round(5.6 * look.size)}px`);
  renderer.setAttribute("gap", "8%");
  renderer.setAttribute("margin", "24px");
  renderer.setStyles?.(styles());
  $("smaller").disabled = view.isFixedLayout || look.size <= SIZES.least;
  $("larger").disabled = view.isFixedLayout || look.size >= SIZES.most;
};
const change = (with_) => {
  Object.assign(look, with_);
  keep(LOOK, look);
  dress();
};

/** Turns to the page on that side: a book in Arabic or Hebrew goes the other way. */
const side = (to) => ((to === "right") !== rtl ? view?.next() : view?.prev());

const toc = $("toc");
const showContents = (shown) => {
  toc.hidden = !shown;
  $("contents").setAttribute("aria-expanded", String(shown));
  if (shown) {
    toc.focus({ preventScroll: true });
    toc.querySelector("[aria-current]")?.scrollIntoView({ block: "center" });
  }
};
const listed = (items, into) => {
  for (const { label, href, subitems } of items) {
    const line = document.createElement("li");
    const go = document.createElement("button");
    go.type = "button";
    go.dir = "auto";
    go.textContent = String(label ?? "").trim() || "—";
    go.dataset.href = href ?? "";
    go.disabled = !href;
    go.addEventListener("click", () => {
      showContents(false);
      view.goTo(href);
    });
    line.append(go);
    if (subitems?.length) {
      const under = document.createElement("ul");
      listed(subitems, under);
      line.append(under);
    }
    into.append(line);
  }
};

const onKey = (e) => {
  if (e.ctrlKey || e.altKey || e.metaKey || e.target?.closest?.("select")) return;
  if (e.key === "Escape") return showContents(false);
  if (e.target?.closest?.("#toc") || (e.key === " " && e.target?.closest?.("button, a"))) return;
  if (e.key === "ArrowLeft") side("left");
  else if (e.key === "ArrowRight") side("right");
  else if (e.key === "PageDown" || e.key === "ArrowDown" || (e.key === " " && !e.shiftKey)) view?.next();
  else if (e.key === "PageUp" || e.key === "ArrowUp" || (e.key === " " && e.shiftKey)) view?.prev();
  else return;
  e.preventDefault();
};
/** A touch or a click near an edge of the page turns it; in the middle, the text is left alone. */
const onClick = (e, doc) => {
  if (!toc.hidden) return showContents(false);
  const frame = doc.defaultView?.frameElement;
  if (!frame || e.target.closest?.("a[href]") || !(doc.getSelection()?.isCollapsed ?? true)) return;
  const box = $("stage").getBoundingClientRect();
  const share = (frame.getBoundingClientRect().left + e.clientX - box.left) / Math.max(1, box.width);
  if (share < 0.3) side("left");
  else if (share > 0.7) side("right");
};
let wheeled = 0;
const onWheel = (e) => {
  if (e.ctrlKey || Math.abs(e.deltaY) < 4 || e.timeStamp - wheeled < 260) return;
  wheeled = e.timeStamp;
  if (e.deltaY > 0) view?.next();
  else view?.prev();
};

const percent = new Intl.NumberFormat(document.documentElement.lang, { style: "percent" });
const onPlace = ({ detail }) => {
  const fraction = Math.min(1, Math.max(0, detail.fraction || 0));
  keep(PLACE, { cfi: detail.cfi ?? null, fraction });
  $("part").textContent = percent.format(fraction);
  $("chapter").textContent = detail.tocItem?.label?.trim() ?? "";
  for (const go of toc.querySelectorAll("button")) {
    if (go.dataset.href && go.dataset.href === detail.tocItem?.href) go.setAttribute("aria-current", "true");
    else go.removeAttribute("aria-current");
  }
};

async function open() {
  // (from the origin alone: an address with the password in it cannot be asked from a script)
  const answer = await fetch(new URL(file, location.origin));
  if (!answer.ok) throw new Error(`${answer.status}`);
  const book = await makeBook(new File([await answer.blob()], name));
  guardBook(book);
  const shown = document.createElement("foliate-view");
  $("page").replaceChildren(shown);
  shown.addEventListener("relocate", onPlace);
  shown.addEventListener("load", ({ detail: { doc } }) => {
    doc.addEventListener("keydown", onKey);
    doc.addEventListener("click", (e) => onClick(e, doc));
    doc.addEventListener("wheel", onWheel, { passive: true });
  });
  // (a link to a website inside a book opens nothing here, as in the window)
  shown.addEventListener("external-link", (e) => e.preventDefault());
  shown.history.addEventListener("index-change", () => ($("back").disabled = !shown.history.canGoBack));
  await shown.open(book);
  view = shown;
  rtl = book.dir === "rtl";
  page.toggleAttribute("data-fixed", shown.isFixedLayout);
  dress();
  const left = kept(PLACE);
  if (left.cfi || !(left.fraction > 0)) await shown.init({ lastLocation: left.cfi ?? null, showTextStart: false });
  // (the exact place is not in the file any more: the part of the book is)
  if (left.fraction > 0 && !shown.lastLocation) await shown.goToFraction(left.fraction);
  listed(book.toc ?? [], toc.querySelector("ul"));
  toc.querySelector("p").hidden = !!book.toc?.length;
  if (rtl) for (const said of ["aria-label", "title"]) {
    const [before, after] = [$("left").getAttribute(said), $("right").getAttribute(said)];
    $("left").setAttribute(said, after);
    $("right").setAttribute(said, before);
  }
  for (const id of ["contents", "left", "right"]) $(id).disabled = false;
}

$("contents").addEventListener("click", () => showContents(toc.hidden));
$("back").addEventListener("click", () => view?.history.back());
$("left").addEventListener("click", () => side("left"));
$("right").addEventListener("click", () => side("right"));
$("smaller").addEventListener("click", () => change({ size: Math.max(SIZES.least, look.size - SIZES.step) }));
$("larger").addEventListener("click", () => change({ size: Math.min(SIZES.most, look.size + SIZES.step) }));
$("paper").addEventListener("change", (e) => change({ paper: e.target.value }));
$("stage").addEventListener("wheel", (e) => toc.hidden && onWheel(e), { passive: true });
addEventListener("keydown", onKey);

dress();
$("opening").hidden = false;
open()
  .catch((error) => {
    console.error("the book could not be opened", error);
    $("page").replaceChildren();
    $("failed").hidden = false;
  })
  .finally(() => ($("opening").hidden = true));
