// @vitest-environment jsdom
// What session RD8 of the audit changed in the engine of the books of pages (foliate-js,
// `fixed-layout.js`), on the engine itself: which pages show together, from which side, how large,
// and how a page larger than the view is moved. jsdom draws nothing: the view and what it holds are
// given their sizes here, as a web view would work them out from the styles the engine writes.
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { FoliateRenderer, Relocation, View as FoliateView } from "./vendor/foliate-js/view.js";

interface Section {
  id: number;
  size: number;
  load?: () => Promise<string>;
  pageSpread?: string;
  linear?: string;
}
interface Pages extends FoliateRenderer {
  start: number;
  end: number;
  viewSize: number;
  times: number;
}

interface Given {
  sections?: Partial<Section>[];
  attributes?: Record<string, string>;
  rendition?: { spread?: string };
  dir?: string;
}

/** The view's size, in pixels, and the thickness of its bars. */
let room = { width: 1200, height: 800 };
const BAR = 15;
/** The view is told that its size changed, as a web view does. */
let told: () => void = () => {};
/** What the view holds, which is closed to the outside: the last one made. */
let root: ShadowRoot;

const pixels = (value: string) => parseFloat(value) || 0;
/** The boxes of the pages that show, from left to right. */
const boxes = () => [...root.children].filter((e): e is HTMLElement => e instanceof HTMLElement && e.style.display !== "none");
const wide = () => boxes().reduce((sum, e) => sum + pixels(e.style.width), 0);
const high = () => Math.max(0, ...boxes().map((e) => pixels(e.style.height)));
const inside = (e: HTMLElement) => ({ width: room.width - (e.style.overflowY === "scroll" ? BAR : 0), height: room.height });
const places = new WeakMap<Element, { x: number; y: number }>();
const placeOf = (e: Element) => places.get(e) ?? { x: 0, y: 0 };
const within = (to: number, most: number) => Math.min(Math.max(0, to), Math.max(0, most));

beforeAll(async () => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(tell: () => void) {
        told = tell;
      }
      observe() {}
      unobserve() {}
    },
  );
  vi.stubGlobal(
    "CSSStyleSheet",
    class {
      replaceSync() {}
    },
  );
  const attach = Element.prototype.attachShadow;
  vi.spyOn(Element.prototype, "attachShadow").mockImplementation(function (this: Element) {
    root = attach.call(this, { mode: "open" });
    return root;
  });
  // (sheets given to what a view holds are not in jsdom)
  Object.defineProperty(ShadowRoot.prototype, "adoptedStyleSheets", { configurable: true, set() {}, get: () => [] });
  await import("./vendor/foliate-js/view.js");
  await import("./vendor/foliate-js/fixed-layout.js" as string);
  const engine = customElements.get("foliate-fxl")!.prototype as HTMLElement;
  const given = (name: string, get: (e: HTMLElement) => number, set?: (e: HTMLElement, to: number) => void) =>
    Object.defineProperty(engine, name, {
      get(this: HTMLElement) {
        return get(this);
      },
      ...(set && {
        set(this: HTMLElement, to: number) {
          set(this, to);
        },
      }),
    });
  given("clientWidth", (e) => inside(e).width);
  given("clientHeight", (e) => inside(e).height);
  given("scrollWidth", (e) => Math.round(Math.max(wide(), inside(e).width)));
  given("scrollHeight", (e) => Math.round(Math.max(high(), inside(e).height)));
  given(
    "scrollLeft",
    (e) => placeOf(e).x,
    (e, to) => places.set(e, { ...placeOf(e), x: within(to, e.scrollWidth - e.clientWidth) }),
  );
  given(
    "scrollTop",
    (e) => placeOf(e).y,
    (e, to) => places.set(e, { ...placeOf(e), y: within(to, e.scrollHeight - e.clientHeight) }),
  );
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const host = root.host as HTMLElement;
    if (this === host) return new DOMRect(0, 0, room.width, room.height);
    const before = boxes().slice(0, boxes().indexOf(this));
    const left = Math.max(0, (inside(host).width - wide()) / 2) + before.reduce((sum, e) => sum + pixels(e.style.width), 0);
    return new DOMRect(left - host.scrollLeft, -host.scrollTop, pixels(this.style.width), pixels(this.style.height));
  });
});
afterAll(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
beforeEach(() => {
  room = { width: 1200, height: 800 };
  document.body.replaceChildren();
});

/** A book of that many pages of 800 by 1,200 points, open at its first; `said`: each place told since. */
async function opened(count: number, { sections = [], attributes = {}, rendition, dir }: Given = {}) {
  const view = document.createElement("foliate-view") as FoliateView;
  document.body.append(view);
  const all: Section[] = Array.from({ length: count }, (_, id) => ({ id, size: 1000, load: async () => `about:blank#${id + 1}`, ...sections[id] }));
  await view.open({
    sections: all,
    rendition: { layout: "pre-paginated", viewport: { width: 800, height: 1200 }, ...rendition },
    dir,
    toc: [],
    splitTOCHref: () => [],
    getTOCFragment: () => null,
  } as never);
  const pages = view.renderer as Pages;
  for (const [name, value] of Object.entries(attributes)) pages.setAttribute(name as "zoom", value);
  const said: Relocation[] = [];
  view.addEventListener("relocate", ({ detail }) => void said.push(detail));
  await view.init({ lastLocation: null });
  return { view, pages, said };
}

/** The numbers of the pages that show, from left to right; "–" for a blank side. */
const shown = () => boxes().map((e) => e.querySelector("iframe")!.getAttribute("src")?.split("#")[1] ?? "–");
const read = ({ said }: { said: Relocation[] }) => {
  const { section, fraction } = said[said.length - 1];
  return [section!.current + 1, section!.last === undefined ? null : section!.last + 1, Math.round(fraction! * 100)];
};
/** The pages are shown in another way, once they are there. */
const arranged = (view: FoliateView, name: "spread" | "direction", value: string) =>
  new Promise<void>((done) => {
    view.addEventListener("relocate", () => done(), { once: true });
    view.renderer.setAttribute(name, value);
  });

describe("the pages of a book that do not flow", () => {
  it("show two by two in a window wider than high, the first alone; what is read goes to the end of the second", async () => {
    const book = await opened(5);
    expect([shown(), read(book)]).toEqual([
      ["–", "1"],
      [1, null, 20],
    ]);
    await book.view.next();
    expect([shown(), read(book)]).toEqual([
      ["2", "3"],
      [2, 3, 60],
    ]);
    // the last two shown: the book is read to its end
    await book.view.next();
    expect([shown(), read(book)]).toEqual([
      ["4", "5"],
      [4, 5, 100],
    ]);
    // turned back to, the place is still that of the first of the two
    await book.view.prev();
    expect([shown(), read(book)]).toEqual([
      ["2", "3"],
      [2, 3, 60],
    ]);
  });

  it("show one at a time in a window higher than wide, and the window changed says what shows", async () => {
    const book = await opened(5);
    await book.view.next();
    room = { width: 700, height: 900 };
    told();
    expect([shown(), read(book)]).toEqual([["2"], [2, null, 40]]);
    await book.view.next();
    expect([shown(), read(book)]).toEqual([["3"], [3, null, 60]]);
    // gone to by its number, the other of the two is the one shown, and said
    await book.view.goTo(1);
    expect([shown(), read(book)]).toEqual([["2"], [2, null, 40]]);
    room = { width: 1200, height: 800 };
    told();
    expect([shown(), read(book)]).toEqual([
      ["2", "3"],
      [2, 3, 60],
    ]);
  });

  it("show as chosen, one or two whatever the window, and the page shown stays", async () => {
    const book = await opened(6);
    await book.view.goTo(3);
    expect(shown()).toEqual(["4", "5"]);
    await arranged(book.view, "spread", "none");
    expect([shown(), read(book)]).toEqual([["4"], [4, null, 67]]);
    room = { width: 700, height: 900 };
    await arranged(book.view, "spread", "both");
    expect([shown(), read(book)]).toEqual([
      ["4", "5"],
      [4, 5, 83],
    ]);
    await arranged(book.view, "spread", "auto");
    expect(shown()).toEqual(["4"]);
    // a book that says one page at a time is given two when they are chosen
    room = { width: 1200, height: 800 };
    const one = await opened(4, { rendition: { spread: "none" } });
    await one.view.next();
    expect(shown()).toEqual(["2"]);
    await arranged(one.view, "spread", "auto");
    expect(shown()).toEqual(["2", "3"]);
  });

  it("from right to left, the first of the two is on the right, and the pages turn the other way", async () => {
    const book = await opened(5, { attributes: { direction: "rtl" } });
    expect(shown()).toEqual(["1", "–"]);
    await book.view.next();
    expect([shown(), read(book)]).toEqual([
      ["3", "2"],
      [2, 3, 60],
    ]);
    await arranged(book.view, "direction", "ltr");
    expect([shown(), read(book)]).toEqual([
      ["2", "3"],
      [2, 3, 60],
    ]);
  });

  it("turned from the book's own direction, the sides it gives its pages are not kept", async () => {
    const sections = [{ pageSpread: "right" }, { pageSpread: "left" }, { pageSpread: "right" }, { pageSpread: "left" }];
    const book = await opened(4, { sections });
    await book.view.next();
    expect(shown()).toEqual(["2", "3"]);
    await arranged(book.view, "direction", "rtl");
    expect(shown()).toEqual(["3", "2"]);
  });

  it("leaves out the parts of a Kindle file that hold nothing", async () => {
    const book = await opened(4, { sections: [{}, { load: undefined, linear: "no" }], attributes: { spread: "none" } });
    await book.view.next();
    expect([shown(), read(book)]).toEqual([["3"], [3, null, 67]]);
    await book.view.goTo(1);
    expect(shown()).toEqual(["3"]);
  });

  it("asked for several in a row, only the last ones asked show", async () => {
    const waits: (() => void)[] = [];
    const slow = { load: () => new Promise<string>((done) => waits.push(() => done("about:blank#slow"))) };
    const book = await opened(6, { sections: [{}, slow], attributes: { spread: "none" } });
    const first = book.view.next();
    await book.view.next();
    expect(shown()).toEqual(["3"]);
    waits.forEach((give) => give());
    await first;
    expect([shown(), read(book)]).toEqual([["3"], [3, null, 50]]);
  });
});

describe("a page larger than the window", () => {
  it("is so many times larger than the whole page, and is moved to its end before the next one", async () => {
    // (800 by 1,200 in a view 800 high: two thirds)
    const { view, pages } = await opened(4, { attributes: { spread: "none" } });
    expect([wide(), high(), pages.scrolled, pages.times]).toEqual([533.333, 800, false, 1]);
    pages.setAttribute("zoom", "1.5");
    expect([wide(), high(), pages.scrolled, pages.times]).toEqual([800, 1200, true, 1.5]);
    // its middle is still in the middle
    expect(pages.start).toBe(200);

    await view.next(500);
    expect([shown(), pages.start]).toEqual([["1"], 400]);
    await view.next(500);
    expect([shown(), pages.start]).toEqual([["2"], 0]);
    // gone back up from its top: the one before, from its foot
    await view.prev(500);
    expect([shown(), pages.start]).toEqual([["1"], 400]);
    await view.prev(300);
    expect([shown(), pages.start]).toEqual([["1"], 100]);
    // turned without a distance, wherever it is, and from its top
    await view.next();
    await view.next();
    await view.prev();
    expect([shown(), pages.start]).toEqual([["2"], 0]);

    pages.setAttribute("zoom", "fit-page");
    expect([high(), pages.scrolled]).toEqual([800, false]);
  });

  it("is as wide as the window but for the bar that moves it, and read from its top", async () => {
    const { view, pages } = await opened(4, { attributes: { spread: "none" } });
    pages.setAttribute("zoom", "fit-width");
    expect([wide(), pages.scrollWidth, pages.start]).toEqual([1200 - BAR, 1200 - BAR, 0]);
    expect(pages.times).toBeCloseTo((1200 - BAR) / ((800 * 2) / 3));
    // (two pages that are lower than the window once as wide need no bar)
    room = { width: 1000, height: 1600 };
    await arranged(view, "spread", "both");
    expect([wide(), pages.scrolled]).toEqual([1000, false]);
  });

  it("begins at the side it is read from, and moves sideways to its edges", async () => {
    const { view, pages } = await opened(5, { attributes: { zoom: "3" } });
    // (the first page is alone, on the right: its left edge, not the blank beside it)
    expect(wide()).toBe(3200);
    expect(pages.scrollLeft).toBe(1600);
    await view.next();
    expect(pages.scrollLeft).toBe(0);
    expect(pages.aside!("left")).toBe(false);
    expect([pages.aside!("right"), pages.scrollLeft]).toEqual([true, 80]);

    await arranged(view, "direction", "rtl");
    expect([shown(), pages.scrollLeft]).toEqual([["3", "2"], 2000]);
    expect(pages.aside!("right")).toBe(false);
    expect([pages.aside!("left"), pages.scrollLeft]).toEqual([true, 1920]);
  });

  it("keeps the hand shown over it as the mouse moves", async () => {
    const { pages } = await opened(1);
    // (the first page is alone, on the right: a blank is beside it)
    const page = pages.getContents().find(({ index }) => index === 0)!.doc.documentElement;
    page.style.cursor = "grab";
    page.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, screenX: 10, screenY: 10 }));
    expect(page.style.cursor).toBe("grab");
  });
});
