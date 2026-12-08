// @vitest-environment jsdom
// The frame painted before the window's script (`public/frame.js`), in the colours `frame.ts`
// kept when the window was last shown: the two read and write the same thing.
import "./testing/window";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { forgetEarlyFrame, frameShown, keepFrame } from "./frame";

const root = document.documentElement;

/** What `index.html` runs first, before anything of the window. */
function paintEarly() {
  new Function(readFileSync(join(__dirname, "../public/frame.js"), "utf8"))();
}

afterEach(() => {
  root.removeAttribute("style");
  root.removeAttribute("dir");
  delete root.dataset.theme;
  delete root.dataset.evening;
});

describe("the frame painted before the window's script", () => {
  it("is painted in the colours of the theme last shown, then gives way to the theme", () => {
    // a dark bookcase, shown with the evening's veil
    root.style.setProperty("--bg", "#2a1d14");
    root.style.setProperty("--sidebar", "#6b4a2b");
    root.style.setProperty("--ink", "#f1e6d6");
    root.dataset.theme = "dark";
    root.dataset.evening = "on";
    keepFrame(frameShown(false));
    root.removeAttribute("style");
    delete root.dataset.theme;
    delete root.dataset.evening;

    // the next opening
    paintEarly();
    expect(root.style.getPropertyValue("--bg")).toBe("#2a1d14");
    expect(root.style.getPropertyValue("--sidebar")).toBe("#6b4a2b");
    expect(root.style.getPropertyValue("--ink")).toBe("#f1e6d6");
    expect(root.style.getPropertyValue("color-scheme")).toBe("dark");
    expect(root.dataset.evening).toBe("on");
    forgetEarlyFrame();
    expect(root.style.getPropertyValue("--bg")).toBe("");
    expect(root.style.getPropertyValue("color-scheme")).toBe("");
  });

  it("leaves the system's own light or dark to the page's styles", () => {
    root.style.setProperty("--bg", "#f4f1ec");
    root.style.setProperty("--sidebar", "#ebe6de");
    keepFrame(frameShown(true));
    root.removeAttribute("style");
    paintEarly();
    expect(root.style.getPropertyValue("--bg")).toBe("");
  });

  it("puts the column on the right in a language written from right to left", () => {
    localStorage.setItem("armarius.language", "he");
    paintEarly();
    expect(root.dir).toBe("rtl");
    expect(root.lang).toBe("he");
  });

  it("paints the plain frame when nothing readable was kept", () => {
    localStorage.setItem("armarius.frame", "{not json");
    expect(paintEarly).not.toThrow();
    expect(root.style.getPropertyValue("--bg")).toBe("");
  });
});
