// The reading engine (foliate-js) for the tests: it lays pages out in frames, which jsdom does not
// draw, so it is replaced by a stand-in that notes what it is asked (the book opened, the page
// turned, the margins and the styles given) and says where it is, as the engine does. What the
// reader's tools ask of it (`search`, `addAnnotation`…) answers nothing: a test that needs an
// answer gives one on the view it reads (`viewOf`).
//
// A test file that opens a book has these lines (the mock is moved to the top of the file, where
// nothing imported is there yet):
//
//   vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);
//   beforeEach(resetEngine);

import { expect } from "vitest";
import type { Annotation, FoliateBook, Relocation, Resolved, SearchAnswer, Speech } from "../vendor/foliate-js/view.js";

/** What the stand-in was asked, for every book opened. */
export const engine = {
  opened: 0,
  turned: [] as string[],
  /** What costs time: the book opened, a place gone to, the layout or the styles given (each lays the pages out). */
  work: [] as string[],
  /** The places gone to by their address (`goTo`). */
  gone: [] as unknown[],
  /** The next books opened have pages that do not flow. */
  fixed: false,
};

export function resetEngine() {
  Object.assign(engine, { opened: 0, turned: [], work: [], gone: [], fixed: false });
}

/** What stands for `view.js`: one chapter, "One". */
export const engineModule = {
  makeBook: async (): Promise<FoliateBook> => ({ toc: [{ label: "One", href: "one.xhtml" }], dir: "ltr", sections: [] }),
};

/** The renderer inside the view: its attributes are the layout asked; `styles`, the page's styles. */
/**
 * A chapter scrolled (`flow="scrolled"`) is `viewSize` high, `size` of it (which
 * the test gives) showing from `start`; a test moves it (`scrollTo`), as the wheel does in the window.
 */
export class FakeRenderer extends EventTarget {
  attributes = new Map<string, string>();
  styles = "";
  pages = 10;
  page = 1;
  size: number | undefined = undefined;
  viewSize = 2000;
  start = 0;
  private side?: "width" | "height";
  /** That of a book written across the page, unless a test gives another. */
  get sideProp(): "width" | "height" {
    return this.side ?? (this.scrolled ? "height" : "width");
  }
  set sideProp(side) {
    this.side = side;
  }
  get end() {
    return this.start + (this.size ?? 0);
  }
  get scrolled() {
    return this.attributes.get("flow") === "scrolled";
  }
  getAttribute(name: string) {
    return this.attributes.get(name) ?? null;
  }
  setAttribute(name: string, value: string) {
    engine.work.push(`layout ${name}`);
    this.attributes.set(name, value);
  }
  setStyles(styles: string) {
    engine.work.push("styles");
    this.styles = styles;
  }
  /** The chapter after, or the one before: given by a test. */
  nextSection?: () => Promise<void>;
  prevSection?: () => Promise<void>;
  getContents(): { index?: number; doc: Document }[] {
    return [];
  }
}

/** The places gone to, as the engine's own history: back answers with the one before. */
class FakeHistory extends EventTarget {
  places: unknown[] = [];
  get canGoBack() {
    return this.places.length > 1;
  }
  pushState(place: unknown) {
    if (this.places[this.places.length - 1] === place) return;
    this.places.push(place);
    this.dispatchEvent(new Event("index-change"));
  }
  back() {
    if (!this.canGoBack) return;
    this.places.pop();
    this.dispatchEvent(new CustomEvent("popstate", { detail: { state: this.places[this.places.length - 1] } }));
    this.dispatchEvent(new Event("index-change"));
  }
}

/** `<foliate-view>`, as the reader uses it. */
export class FakeView extends HTMLElement {
  renderer = new FakeRenderer();
  history = new FakeHistory();
  isFixedLayout = false;
  lastLocation: Relocation | null = null;
  tts: Speech | null = null;
  async open() {
    engine.opened += 1;
    engine.work.push("open");
    this.isFixedLayout = engine.fixed;
  }
  /** The page there is shown, as one turned to: the engine says so. */
  at(fraction: number) {
    this.lastLocation = { fraction, cfi: `epubcfi(/6/${Math.round(fraction * 100)})` };
    this.dispatchEvent(new CustomEvent("relocate", { detail: { fraction, cfi: `epubcfi(/6/${Math.round(fraction * 100)})`, tocItem: { label: "One", href: "one.xhtml" } } }));
  }
  async init({ lastLocation }: { lastLocation?: string | null }) {
    engine.work.push("init");
    this.at(lastLocation ? 0.4 : 0);
    this.history.pushState(lastLocation ?? 0);
  }
  async goToFraction(fraction: number) {
    engine.work.push("goToFraction");
    this.at(fraction);
    this.history.pushState({ fraction });
  }
  /** An address of the book is there when it is one of its files. */
  async goTo(target: unknown): Promise<Resolved | undefined> {
    engine.work.push("goTo");
    engine.gone.push(target);
    if (typeof target !== "string" || !target.includes(".xhtml")) return undefined;
    this.history.pushState(target);
    return { index: 0 };
  }
  /** A chapter scrolled moved there: said by the renderer, then by the view, as in the engine. */
  scrollTo(...[to]: unknown[]) {
    const { renderer } = this;
    renderer.start = Math.min(Number(to), renderer.viewSize - (renderer.size ?? 0));
    renderer.dispatchEvent(new Event("scroll"));
    renderer.dispatchEvent(new CustomEvent("relocate", { detail: { index: 0, reason: "scroll" } }));
    this.at(renderer.end / renderer.viewSize);
  }
  /** (how far, when it is said: a chapter scrolled) */
  async next(distance?: number) {
    engine.turned.push(distance === undefined ? "next" : `next ${Math.round(distance)}`);
  }
  async prev(distance?: number) {
    engine.turned.push(distance === undefined ? "prev" : `prev ${Math.round(distance)}`);
  }
  getCFI(index: number) {
    return `epubcfi(/6/${(index + 1) * 2})`;
  }
  resolveCFI(): Resolved {
    return { index: 0 };
  }
  async addAnnotation(_annotation: Annotation) {}
  async deleteAnnotation(_annotation: Annotation) {}
  async showAnnotation(_annotation: Annotation) {}
  deselect() {}
  async *search(): AsyncGenerator<SearchAnswer, void, void> {}
  clearSearch() {}
  async initTTS() {}
  close() {}
}
if (!customElements.get("foliate-view")) customElements.define("foliate-view", FakeView);

/** The view of the book open in a layer of the window. */
export function viewOf(layer: Element): FakeView {
  const view = layer.querySelector("foliate-view");
  expect(view).toBeInstanceOf(FakeView);
  return view as FakeView;
}

/** A page of the book laid out in its frame, in the view: the reader hears what is done in it. */
export function layPage(view: FakeView, html: string, index = 0): Document {
  const frame = document.createElement("iframe");
  view.append(frame);
  const doc = frame.contentDocument!;
  doc.body.innerHTML = html;
  view.renderer.getContents = () => [{ index, doc }];
  view.dispatchEvent(new CustomEvent("load", { detail: { doc, index } }));
  return doc;
}
