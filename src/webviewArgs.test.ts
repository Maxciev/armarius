// What the window's WebView2 is started with (`additionalBrowserArgs` in tauri.conf.json): the
// covers' memory bounded, and nothing Tauri gave it by default lost on the way.
//
// Version 0.8.1, on 2026-12-18: the wall of a real library of 1,846 books scrolled to its end and
// back, the Task Manager said 1,560 MB for Armarius. `window-run memory` found where: in WebView2's
// GPU process, which keeps every cover it has drawn, decoded, in a cache it empties only when the
// system runs short (725 MB after 1,000 covers; the program itself held 39). Bounded, the GPU
// process holds some 250 MB however many covers were drawn (docs/JOURNAL.md, "The drag and the
// memory of 0.8.1").
//
// Session 59, on 2026-12-21, a 2× screen, 1,000 books each looked at: the group back at the wall's
// top 426 MB with 32, 485 with 64, 656 with 128 (the GPU process 284, 344, 514), the scroll's frames
// as before; the bound is 32 since (docs/JOURNAL.md, "The window's memory on a dense screen").
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const args: string = config.app.windows[0].additionalBrowserArgs ?? "";

describe("the window's WebView2", () => {
  it("bounds the GPU's cache of the covers drawn", () => {
    const limit = /--force-gpu-mem-discardable-limit-mb=(\d+)/.exec(args);
    expect(limit).not.toBeNull();
    // (a screen of covers, decoded, is some 10 to 25 MB, at the usual size on a 2× screen 35 covers of
    // 0.3 to 0.5 MB: under that the wall uploads them again as it scrolls; over 64, the group passes
    // its 700 MB on a dense screen)
    expect(Number(limit![1])).toBeGreaterThanOrEqual(32);
    expect(Number(limit![1])).toBeLessThanOrEqual(64);
  });

  it("keeps what Tauri starts it with when it is given nothing: no mini menu, no SmartScreen on the library's files", () => {
    // (wry's default, replaced as a whole by additionalBrowserArgs: see wry's webview2/mod.rs)
    expect(args).toMatch(/(^| )--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection( |$)/);
  });
});
