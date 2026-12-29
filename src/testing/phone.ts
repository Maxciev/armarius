// The window on a phone, or in a hand, for the tests: what the web view says of itself, how wide
// the window is, and a finger on a page.
import { act, fireEvent } from "@testing-library/react";

export const AGENTS = {
  android: "Mozilla/5.0 (Linux; Android 16; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/142.0.0.0 Mobile Safari/537.36",
  iPhone: "Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148",
  /** An iPad's web view says it is a Mac's: only its fingers tell. */
  mac: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)",
  windows: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0",
  linux: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
};

/** The web view is that of a phone; gives back what it was. */
export function onAgent(agent: string): () => void {
  Object.defineProperty(navigator, "userAgent", { configurable: true, get: () => agent });
  return () => void Reflect.deleteProperty(navigator, "userAgent");
}

/** The window is that many pixels wide, for what asks `max-width`; gives back what it was. */
export function windowOf(width: number): () => void {
  const was = window.matchMedia;
  window.matchMedia = ((query: string) => {
    const under = /max-width: ([\d.]+)px/.exec(query);
    return { ...was(query), matches: !!under && width <= Number(under[1]) };
  }) as typeof window.matchMedia;
  return () => void (window.matchMedia = was);
}

type Place = [number, number];
const finger = ([x, y]: Place) => ({ identifier: 1, screenX: x, screenY: y, clientX: x, clientY: y });

/** A finger drawn over an element, from one place to another; says whether the page kept it from the web view. */
export async function swipe(on: Element, from: Place, to: Place): Promise<boolean> {
  let kept = false;
  await act(async () => {
    fireEvent.touchStart(on, { touches: [finger(from)], changedTouches: [finger(from)] });
    kept = !fireEvent.touchMove(on, { touches: [finger(to)], changedTouches: [finger(to)], cancelable: true });
    fireEvent.touchEnd(on, { touches: [], changedTouches: [finger(to)] });
  });
  return kept;
}

/** A tap: the touch, and the click that comes of it. */
export async function tap(on: Element, [x, y]: Place) {
  await act(async () => {
    fireEvent.touchStart(on, { touches: [finger([x, y])], changedTouches: [finger([x, y])] });
    fireEvent.touchEnd(on, { touches: [], changedTouches: [finger([x, y])] });
    fireEvent.click(on, { clientX: x, clientY: y });
  });
}
