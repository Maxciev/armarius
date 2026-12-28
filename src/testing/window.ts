// What a test of the interface needs from the page it draws in: jsdom gives a document, not a
// window that lays anything out. Imported first by every test that draws components, under
// `// @vitest-environment jsdom`.
//
// - Every element is as large as a window of 1,000 × 700 pixels, sits at the top and can be
//   scrolled to the end of the list it holds: the wall,
//   the table and the Series page draw what fits in such a window (they are virtualized), so a
//   test knows how many covers are drawn and can scroll to draw others.
// - Scrolling is kept per element and says so with a `scroll` event, as a browser does.
// - What jsdom does not have and the interface calls (`ResizeObserver`, `matchMedia`,
//   `scrollIntoView`) does nothing.
// - Between two tests the page is emptied, the stand-in for Tauri removed and what the interface
//   kept on the device forgotten, and what it said and what it was doing.
// - What a test waits for (`findBy…`, `waitFor`) is given five seconds, not one: on a computer of
//   GitHub's at work on several runs, the first page a file opens took more than one. A test that
//   passes takes no longer for it; the test's own limit is raised with it, to say what was awaited.

import { afterEach, beforeEach, vi } from "vitest";
import { cleanup, configure } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { forgetAll } from "../messages";
import { forgetJobs } from "../underWay";
import { forgetConnector } from "../connector";
import { forgetPlugged } from "../plugged";
import { forgetTextIndex } from "../textSearch";
import { tellFields } from "../ownFields";
import { dragEnded } from "../dragging";

configure({ asyncUtilTimeout: 5_000 });
vi.setConfig({ testTimeout: 20_000 });

export const WINDOW = { width: 1000, height: 700 };

const scrolled = new WeakMap<Element, number>();

function box(): DOMRect {
  return { x: 0, y: 0, left: 0, top: 0, right: WINDOW.width, bottom: WINDOW.height, width: WINDOW.width, height: WINDOW.height, toJSON: () => ({}) } as DOMRect;
}

function sized(name: string, value: () => number) {
  Object.defineProperty(HTMLElement.prototype, name, { configurable: true, get: value });
}

sized("clientWidth", () => WINDOW.width);
sized("clientHeight", () => WINDOW.height);
sized("offsetWidth", () => WINDOW.width);
sized("offsetHeight", () => WINDOW.height);
sized("offsetTop", () => 0);

/**
 * How tall what an element holds is: the height its virtualized list gives itself (its `style`),
 * as a browser would lay it out. An element that holds no such list can be scrolled as far as one
 * likes.
 */
function held(element: Element): number {
  let tallest = 0;
  for (const inside of element.querySelectorAll<HTMLElement>("[style*='height']")) {
    const height = parseFloat(inside.style.height);
    if (height > tallest) tallest = height;
  }
  return tallest || 10_000_000;
}
Object.defineProperty(HTMLElement.prototype, "scrollHeight", {
  configurable: true,
  get(this: HTMLElement) {
    return held(this);
  },
});
Element.prototype.getBoundingClientRect = box;

Object.defineProperty(Element.prototype, "scrollTop", {
  configurable: true,
  get(this: Element) {
    return scrolled.get(this) ?? 0;
  },
  set(this: Element, top: number) {
    // (no further than its end, as in a browser: a list scrolled past what it holds sets itself right
    // later, at a moment no test can wait for)
    scrolled.set(this, Math.max(0, Math.min(top, held(this) - WINDOW.height)));
    this.dispatchEvent(new Event("scroll"));
  },
});
Element.prototype.scrollTo = function (this: Element, options?: ScrollToOptions | number, y?: number) {
  const top = typeof options === "number" ? y : options?.top;
  if (top !== undefined) this.scrollTop = top;
} as Element["scrollTo"];
Element.prototype.scrollIntoView = () => {};
window.scrollTo = (() => {}) as typeof window.scrollTo;

class StillObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}
window.ResizeObserver ??= StillObserver as unknown as typeof ResizeObserver;

window.matchMedia ??= (query: string) =>
  ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  }) as MediaQueryList;

beforeEach(() => {
  localStorage.clear();
});

afterEach(async () => {
  cleanup();
  // (what the page set up stops listening once its promises are settled: the stand-in stays until then)
  await new Promise((settled) => setTimeout(settled, 0));
  clearMocks();
  localStorage.clear();
  // (what was said is kept by the window, not by the page drawn)
  forgetAll();
  forgetJobs();
  forgetPlugged();
  forgetTextIndex();
  forgetConnector();
  tellFields(undefined);
  dragEnded();
});
