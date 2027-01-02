// Two fingers spread on a touchpad, on Windows. Chromium says the gesture as a wheel held with Ctrl,
// in many small turns (measured in WebView2 159 on 2027-01-02: some thirty for a page made half as
// large again, one every 8 ms, each of 0.5 to 3 where a notch of a wheel is 100), and WebView2 lets
// the page hear it because `window_pinch.rs` asks for it. A Mac's web view and Linux's say it
// otherwise: there nothing here changes anything.

/** Larger than that, a turn of the wheel is a notch: 33 at the least, when the system has it move by one line. */
const NOTCH = 30;

const says = (agent = navigator.userAgent) => /Windows/.test(agent) && /Chrome\//.test(agent);

/**
 * How many times larger a small turn of the gesture makes what is under it (less than 1: smaller);
 * null for any other turn of a wheel. `going`: the gesture is under way, and a large turn is several
 * of its own, put together while the page was busy.
 */
export function pinched(e: WheelEvent, going = false): number | null {
  if (!e.ctrlKey || e.deltaMode !== 0 || !e.deltaY || (!going && Math.abs(e.deltaY) >= NOTCH) || !says()) return null;
  return Math.exp(-e.deltaY / 100);
}

/**
 * The gesture is the window's own: the web view has made the whole window larger, and nothing may
 * keep two fingers brought together from giving it back its size. It should never be larger, and is
 * when the gesture begins on the seam of two pages shown side by side, where that falls between two
 * pixels: WebView2 finds nobody there who listens (measured on 2027-01-02).
 */
export const ofWindow = (e: WheelEvent): boolean => e.ctrlKey && (window.visualViewport?.scale ?? 1) > 1.01 && says();

/**
 * Keeps the gesture from making the whole window larger, where nothing on the page takes it: two
 * fingers on a touchpad, and on a touch screen, which WebView2 lets through with it. Returns what
 * ends it.
 */
export function holdPinch(): () => void {
  if (!says()) return () => {};
  const { style } = document.documentElement;
  // (the frames of a book's pages are held by it too)
  style.touchAction = "pan-x pan-y";
  const wheel = (e: WheelEvent) => e.ctrlKey && !ofWindow(e) && e.preventDefault();
  window.addEventListener("wheel", wheel, { passive: false });
  return () => {
    style.touchAction = "";
    window.removeEventListener("wheel", wheel);
  };
}
