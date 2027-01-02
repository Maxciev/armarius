// @vitest-environment jsdom
// What `pinch.ts` keeps of the touchpad's gesture from the window, now that WebView2 lets it through
// (`window_pinch.rs`): outside a page of a book it makes nothing larger, whoever hears it or not.
import { afterEach, expect, it, vi } from "vitest";
import { fireEvent } from "@testing-library/dom";
import { holdPinch, pinched } from "./pinch";

const WEBVIEW2 = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36 Edg/159.0.0.0";
const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const agent = (said: string) => vi.spyOn(navigator, "userAgent", "get").mockReturnValue(said);
const turn = (deltaY: number, more: WheelEventInit = { ctrlKey: true }) => new WheelEvent("wheel", { deltaY, ...more });

afterEach(() => void vi.restoreAllMocks());

it("reads how much larger a small turn makes the page, and leaves the wheel its notches", () => {
  agent(WEBVIEW2);
  expect(pinched(turn(-100 * Math.log(1.02)))).toBeCloseTo(1.02, 6);
  expect(pinched(turn(-0.4))).toBeGreaterThan(1);
  expect(pinched(turn(2.5))).toBeLessThan(1);
  // (a notch: 100 a turn of three lines, 33 of one)
  for (const notch of [-100, 120, 100 / 3]) expect(pinched(turn(notch))).toBeNull();
  expect(pinched(turn(-2, {}))).toBeNull();
  expect(pinched(turn(0))).toBeNull();
  agent(MAC);
  expect(pinched(turn(-2))).toBeNull();
});

it("keeps the window the size it is, and touches nothing on another system", () => {
  agent(MAC);
  holdPinch()();
  expect(document.documentElement.style.touchAction).toBe("");
  expect(fireEvent.wheel(document.body, { deltaY: -2, ctrlKey: true })).toBe(true);

  agent(WEBVIEW2);
  const release = holdPinch();
  // (two fingers on a touch screen: the page is moved, not made larger)
  expect(document.documentElement.style.touchAction).toBe("pan-x pan-y");
  expect(fireEvent.wheel(document.body, { deltaY: -2, ctrlKey: true })).toBe(false);
  expect(fireEvent.wheel(document.body, { deltaY: -2 })).toBe(true);
  // (made larger all the same, it is given back its size)
  vi.stubGlobal("visualViewport", { scale: 1.9 });
  expect(fireEvent.wheel(document.body, { deltaY: 2, ctrlKey: true })).toBe(true);
  vi.unstubAllGlobals();
  release();
  expect(fireEvent.wheel(document.body, { deltaY: -2, ctrlKey: true })).toBe(true);
});
