// What the window's WebView2 is started with (`additionalBrowserArgs` in tauri.conf.json): the
// covers' memory bounded, and nothing Tauri gave it by default lost on the way.
//
// Version 0.8.1, on 2026-12-18: the wall of a real library of 1,846 books scrolled to its end and
// back, the Task Manager said 1,560 MB for Armarius. `window-run memory` found where: in WebView2's
// GPU process, which keeps every cover it has drawn, decoded, in a cache it empties only when the
// system runs short (725 MB after 1,000 covers; the program itself held 39). Bounded, the GPU
// process holds some 250 MB however many covers were drawn (docs/JOURNAL.md, "The drag and the
// memory of 0.8.1").
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const args: string = config.app.windows[0].additionalBrowserArgs ?? "";

describe("the window's WebView2", () => {
  it("bounds the GPU's cache of the covers drawn", () => {
    const limit = /--force-gpu-mem-discardable-limit-mb=(\d+)/.exec(args);
    expect(limit).not.toBeNull();
    // (a screen of covers, decoded, is some 10 to 40 MB: under that the wall decodes them again as it scrolls)
    expect(Number(limit![1])).toBeGreaterThanOrEqual(48);
    expect(Number(limit![1])).toBeLessThanOrEqual(128);
  });

  it("keeps what Tauri starts it with when it is given nothing: no mini menu, no SmartScreen on the library's files", () => {
    // (wry's default, replaced as a whole by additionalBrowserArgs: see wry's webview2/mod.rs)
    expect(args).toMatch(/(^| )--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection( |$)/);
  });
});
