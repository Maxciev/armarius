// @vitest-environment jsdom
// The window in a hand (session EV5), on the stand-in for Tauri: under 480 pixels the menu is a bar
// under the page. And the reader's gestures: a finger drawn across the page turns it, a tap in its
// middle shows the bars or puts them away, a passage selected keeps the page still.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, layPage, resetEngine, viewOf } from "./testing/foliate";
import { MARGIN_LAYOUT } from "./readingPage";
import { AGENTS, onAgent, swipe, tap, windowOf } from "./testing/phone";
import { inForce, rulesOf, stylesheet, weightOf } from "./testing/stylesheet";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

const undo: (() => void)[] = [];
beforeEach(resetEngine);
afterEach(() => {
  for (const back of undo.splice(0)) back();
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

describe("the menu of a window in a hand", () => {
  async function open() {
    undo.push(windowOf(400));
    new Backend(madeUpBooks(12)).install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    const nav = screen.getByRole("navigation", { name: "Main navigation" });
    return { user, nav, bar: nav.querySelector<HTMLElement>(".hand-bar")! };
  }

  it("is a bar: the pages gone to most, the search, and the whole menu, which a page chosen closes", async () => {
    const { user, nav, bar } = await open();
    expect(nav.className).toContain("hand");
    expect(nav.className).not.toContain("rail");
    expect(
      within(bar)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Home", "Library", "Search", "Series", "Menu"]);
    expect(within(bar).getByRole("button", { name: "Library" }).getAttribute("aria-current")).toBe("page");
    await user.click(within(bar).getByRole("button", { name: "Series" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Series" })).toBeTruthy();
    const menu = within(bar).getByRole("button", { name: "Menu" });
    expect(menu.getAttribute("aria-expanded")).toBe("false");
    await user.click(menu);
    expect(menu.getAttribute("aria-expanded")).toBe("true");
    await user.click(within(nav).getByRole("button", { name: /^Authors/ }));
    expect(await screen.findByRole("heading", { level: 1, name: "Authors" })).toBeTruthy();
    expect(menu.getAttribute("aria-expanded")).toBe("false");
    await user.click(menu);
    await user.keyboard("{Escape}");
    expect(menu.getAttribute("aria-expanded")).toBe("false");
  });

  it("its search is typed in the bar's place; Enter leaves the books found, and the bar back", async () => {
    const { user, nav, bar } = await open();
    await user.click(within(bar).getByRole("button", { name: "Search" }));
    const box = within(nav).getByRole("searchbox");
    expect(document.activeElement).toBe(box);
    expect(nav.className).toContain("typing");
    await user.keyboard("Book 003");
    await waitFor(() => expect(document.querySelectorAll(".book-card")).toHaveLength(1));
    await user.keyboard("{Enter}");
    expect(nav.className).not.toContain("typing");
    expect(document.activeElement).not.toBe(box);
    expect(document.querySelectorAll(".book-card")).toHaveLength(1);
  });

  it("keeps its room under the page in every theme, those whose page is a window of its own included", async () => {
    await open();
    const app = document.querySelector(".app")!;
    const root = document.documentElement;
    // (these two set the page's four margins at once: The Grid's selection bar went 30 pixels under the menu)
    for (const [bar, room] of [
      [null, /^var\(--hand-bar\)$/],
      ["strip", /^calc\(var\(--hand-bar\) \+ /],
      ["bar", /^calc\(var\(--hand-bar\) \+ /],
    ] as const) {
      if (bar) {
        root.dataset.windowLayout = "apart";
        root.dataset.windowBar = bar;
      }
      try {
        expect(inForce(app, ["padding", "padding-block", "padding-block-end"]), String(bar)).toMatch(room);
        // (and what a short window says weighs no more)
        const hand = rulesOf(stylesheet()).filter((rule) => rule.decls["padding-block-end"]?.includes("--hand-bar") && app.matches(rule.selector));
        const most = hand
          .map((rule) => weightOf(rule.selector)[1])
          .sort()
          .pop()!;
        for (const rule of rulesOf(stylesheet()))
          if (rule.media?.includes("max-height") && rule.decls.padding && app.matches(rule.selector)) expect(weightOf(rule.selector)[1], rule.selector).toBeLessThanOrEqual(most);
      } finally {
        delete root.dataset.windowLayout;
        delete root.dataset.windowBar;
      }
    }
  });

  it("says that a finger presses there, which the stylesheet answers with 44 pixels", async () => {
    await open();
    expect(document.documentElement.hasAttribute("data-finger")).toBe(true);
    expect(document.documentElement.hasAttribute("data-phone")).toBe(false);
    const high = rulesOf(stylesheet()).find((rule) => rule.selector.includes(".primary") && rule.selector.includes("data-finger"));
    expect(high?.decls["min-height"]).toBe("44px");
  });

  it("gives the count of the books chosen and its cross a line of their own", async () => {
    const rules = rulesOf(stylesheet()).filter((rule) => rule.selector.includes("data-finger"));
    const line = rules.find((rule) => rule.selector.includes(".selection-bar"));
    expect(line?.selector).toMatch(/selection-count.*toast-close/);
    expect(line?.decls.order).toBe("-1");
    expect(rules.find((rule) => rule.selector.endsWith(" .selection-count"))?.decls.flex).toMatch(/^1 1 calc\(100% /);
  });

  it("keeps the strips that turn the page off its text", async () => {
    const strip = rulesOf(stylesheet()).find((rule) => rule.selector.includes(".reading-turn") && rule.selector.includes("data-finger"));
    expect(strip?.decls.width).toBe(MARGIN_LAYOUT.narrow.gap);
  });
});

describe("the reader under a finger", () => {
  /** Armarius opened on Book 003, 400 pixels wide, a page of text laid out in it. */
  async function reading({ agent = AGENTS.android, scroll = false } = {}) {
    undo.push(windowOf(400), onAgent(agent));
    const backend = new Backend(madeUpBooks()).answer("reading_memory", () => ({
      tabs: ["uuid-3"],
      active: "uuid-3",
      places: { "uuid-3": { format: "EPUB", cfi: "epubcfi(/6/40)", fraction: 0.4 } },
      look: scroll ? { flow: "scrolled" } : {},
    }));
    backend.answer("book_file", () => new ArrayBuffer(8));
    backend.install();
    const user = userEvent.setup();
    const { container } = render(<App />);
    const layer = await waitFor(() => {
      const found = container.querySelector<HTMLElement>(".reading-layer:not([data-away])");
      expect(found).toBeTruthy();
      return found!;
    });
    await within(layer).findByRole("button", { name: "Next page" });
    layer.querySelector<HTMLElement>(".reading-page")!.getBoundingClientRect = () => ({ left: 0, top: 0, right: 400, bottom: 800, width: 400, height: 800, x: 0, y: 0, toJSON: () => null });
    const doc = layPage(viewOf(layer), "<p>It was the best of times.</p>");
    const reader = layer.querySelector<HTMLElement>(".reading")!;
    return { user, container, layer, doc, text: doc.querySelector("p")!, away: () => reader.dataset.bars === "away", app: container.querySelector(".app")! };
  }

  it("drawn to the left turns the page, to the right turns it back; the bars leave it whole", async () => {
    const { text, away } = await reading();
    expect(away()).toBe(false);
    // (kept from the web view, which would scroll, or go back a page)
    expect(await swipe(text, [320, 400], [120, 420])).toBe(true);
    expect(engine.turned).toEqual(["next"]);
    expect(away()).toBe(true);
    await swipe(text, [120, 400], [320, 420]);
    expect(engine.turned).toEqual(["next", "prev"]);
  });

  it("turns nothing for a small move, one up or down, or one across at a slant", async () => {
    const { text } = await reading();
    await swipe(text, [200, 400], [170, 400]);
    await swipe(text, [200, 600], [200, 200]);
    await swipe(text, [300, 400], [200, 500]);
    expect(engine.turned).toEqual([]);
  });

  it("a tap in the middle puts the bars away and brings them back; near an edge it turns the page", async () => {
    const { text, away, user, layer } = await reading();
    await tap(text, [200, 400]);
    expect(away()).toBe(true);
    await tap(text, [200, 400]);
    expect(away()).toBe(false);
    expect(engine.turned).toEqual([]);
    await tap(text, [380, 400]);
    await tap(text, [20, 400]);
    expect(engine.turned).toEqual(["next", "prev"]);
    expect(away()).toBe(true);
    // who does not see the page finds a button, and a keyboard has Escape
    await user.click(within(layer).getByRole("button", { name: "Show the menu" }));
    expect(away()).toBe(false);
    await tap(text, [200, 400]);
    await user.keyboard("{Escape}");
    expect(away()).toBe(false);
  });

  it("a passage selected keeps the page; the tap that lets go of it does nothing else", async () => {
    const { text, doc, away } = await reading();
    await act(async () => doc.getSelection()!.selectAllChildren(text));
    await swipe(text, [320, 400], [120, 400]);
    expect(engine.turned).toEqual([]);
    const before = away();
    await act(async () => {
      const at = { identifier: 1, screenX: 200, screenY: 400, clientX: 200, clientY: 400 };
      const { fireEvent } = await import("@testing-library/react");
      fireEvent.touchStart(text, { touches: [at], changedTouches: [at] });
      doc.getSelection()!.removeAllRanges();
      fireEvent.touchEnd(text, { touches: [], changedTouches: [at] });
      fireEvent.click(text, { clientX: 200, clientY: 400 });
    });
    expect(away()).toBe(before);
    expect(engine.turned).toEqual([]);
  });

  it("on a phone the book has the window, and its bar the way back to the library, the book left open", async () => {
    const { user, layer, app } = await reading();
    expect(app.className).toContain("reading-wide");
    expect(within(layer).queryByRole("button", { name: "Full screen" })).toBeNull();
    await user.click(within(layer).getByRole("button", { name: "Library" }));
    expect(layer.hasAttribute("data-away")).toBe(true);
    expect(app.className).not.toContain("reading-wide");
  });

  it("in a computer's window as narrow, touched, the bars stay in their place: the tap hides the menu and the tabs", async () => {
    const { text, app, away } = await reading({ agent: AGENTS.windows });
    expect(app.className).not.toContain("reading-wide");
    await tap(text, [200, 400]);
    expect(app.className).toContain("reading-wide");
    expect(away()).toBe(false);
    await tap(text, [200, 400]);
    expect(app.className).not.toContain("reading-wide");
  });
});
