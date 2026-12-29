// @vitest-environment jsdom
// A place a search found on a page larger than the window (session RD8 of the audit): the page is
// moved to it. jsdom draws nothing: the boxes are given.
import { afterEach, describe, expect, it, vi } from "vitest";
import { bring } from "./reader/marks";

afterEach(() => vi.restoreAllMocks());

/** A view of 1,000 by 800 whose page is at `left`, `top`, drawn `scale` times its size; the passage, in the page's measures. */
function moved(at: DOMRect, { left = 0, top = 0, scale = 1 } = {}) {
  const [view, frame] = [document.createElement("div"), document.createElement("iframe")];
  Object.defineProperties(view, { clientWidth: { value: 1000 }, clientHeight: { value: 800 } });
  view.getBoundingClientRect = () => new DOMRect(200, 50, 1015, 815);
  Object.defineProperty(frame, "offsetWidth", { value: 600 });
  frame.getBoundingClientRect = () => new DOMRect(200 + left, 50 + top, 600 * scale, 900 * scale);
  bring(view, { getBoundingClientRect: () => at } as unknown as Range, frame);
  return [view.scrollLeft, view.scrollTop];
}

describe("a place found on a page larger than the window", () => {
  it("is brought to the middle when it is not seen", () => {
    expect(moved(new DOMRect(100, 1200, 80, 20))).toEqual([0, 810]);
    // the page drawn twice its size: the place is twice as far
    expect(moved(new DOMRect(500, 700, 80, 20), { scale: 2 })).toEqual([580, 1020]);
  });

  it("stays where it is when it is seen", () => {
    expect(moved(new DOMRect(100, 1200, 80, 20), { top: -900 })).toEqual([0, 0]);
  });
});
