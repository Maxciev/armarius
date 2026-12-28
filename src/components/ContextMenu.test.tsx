// @vitest-environment jsdom
// Where the menu of a right click is put: inside the window, however low the window is and wherever
// its button, and again when what it offers grows (an e-reader found once it is open).
import "../testing/window";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, render, screen } from "@testing-library/react";
import { ContextMenu } from "./ContextMenu";

const usual = { observer: window.ResizeObserver, box: Element.prototype.getBoundingClientRect, height: window.innerHeight, width: window.innerWidth };
let tall = 200;
let grown = () => {};

beforeEach(() => {
  tall = 200;
  Object.assign(window, { innerWidth: 480, innerHeight: 300 });
  Element.prototype.getBoundingClientRect = () => ({ width: 180, height: tall }) as DOMRect;
  window.ResizeObserver = class {
    constructor(tell: ResizeObserverCallback) {
      grown = () => tell([], this as unknown as ResizeObserver);
    }
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

afterEach(() => {
  Object.assign(window, { innerWidth: usual.width, innerHeight: usual.height });
  Element.prototype.getBoundingClientRect = usual.box;
  window.ResizeObserver = usual.observer;
});

function open(x: number, y: number) {
  render(<ContextMenu menu={{ at: { x, y }, title: "3 books", items: [{ key: "edit", label: "Edit…", onSelect: () => {} }] }} onClose={() => {}} />);
  const { style } = screen.getByRole("menu");
  return () => [parseFloat(style.left), parseFloat(style.top)];
}

describe("the place of a menu", () => {
  it("is where it was asked, when it fits there", () => {
    expect(open(100, 40)()).toEqual([100, 40]);
  });

  it("opens upward near the foot, and from the right edge inward", () => {
    expect(open(460, 260)()).toEqual([480 - 180 - 8, 60]);
  });

  it("stays in a low window when its button is half out of it", () => {
    // (upward from there, its foot would be 20 pixels under the window's)
    expect(open(100, 320)()).toEqual([100, 300 - 200 - 8]);
  });

  it("is put again when it grows", () => {
    const place = open(100, 80);
    expect(place()).toEqual([100, 80]);
    tall = 260;
    act(() => grown());
    // (too tall to go down from there, and to go up: at the top, whole)
    expect(place()).toEqual([100, 8]);
  });
});
