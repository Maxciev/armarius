// @vitest-environment jsdom
// A narrow window (session 55 of the audit), drawn whole on the stand-in for Tauri: under 1,100
// pixels wide the menu's column is its icons, each named for the screen reader and under the
// pointer; its head, or Ctrl+F, opens it over the page; a page chosen, Escape or a click on the
// page closes it again. And what tells that a box scrolls.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { AcrossBox } from "./components/AcrossBox";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { LOW_UNDER, moreAcross, moreAt, SMALLEST, STACKED_UNDER, TILE_UNDER } from "./narrow";
import { rulesOf, styleFiles } from "./testing/stylesheet";

const wide = window.matchMedia;

beforeEach(() => {
  // a window of 900 pixels: the rail's question is answered yes
  window.matchMedia = ((query: string) => ({ ...wide(query), matches: query.includes("max-width: 1099") })) as typeof window.matchMedia;
});

afterEach(() => {
  window.matchMedia = wide;
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function openNarrow() {
  new Backend(madeUpBooks(12)).install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  const nav = screen.getByRole("navigation", { name: "Main navigation" });
  return { user, nav };
}

describe("the menu of a narrow window", () => {
  it("is its icons, each named for the screen reader and under the pointer", async () => {
    const { nav } = await openNarrow();
    expect(nav.className).toContain("rail");
    expect(nav.className).not.toContain("open");
    // the name is there for the screen reader (hidden by the stylesheet), the count too
    const series = within(nav).getByRole("button", { name: /^Series/ });
    expect(series.title).toBe("Series");
    expect(within(nav).getByRole("button", { name: /^Settings/ }).title).toBe("Settings");
    expect(within(nav).getByRole("button", { name: /^Library/ }).textContent).toMatch(/Library\s*12/);
  });

  it("opens over the page from its head, and closes on a page chosen or on Escape", async () => {
    const { user, nav } = await openNarrow();
    const head = within(nav).getByRole("button", { name: "Main navigation" });
    expect(head.getAttribute("aria-expanded")).toBe("false");
    await user.click(head);
    expect(head.getAttribute("aria-expanded")).toBe("true");
    expect(nav.className).toContain("open");
    // opened, the names are shown: no name under the pointer
    expect(within(nav).getByRole("button", { name: /^Series/ }).title).toBe("");
    await user.click(within(nav).getByRole("button", { name: /^Series/ }));
    expect(await screen.findByRole("heading", { level: 1, name: "Series" })).toBeTruthy();
    expect(nav.className).not.toContain("open");
    // again, then Escape: closed, and the page keeps what it had
    await user.click(head);
    expect(nav.className).toContain("open");
    await user.keyboard("{Escape}");
    expect(nav.className).not.toContain("open");
  });

  it("opens when the search box takes the focus (Ctrl+F), and closes when the page is clicked", async () => {
    const { user, nav } = await openNarrow();
    await user.keyboard("{Control>}f{/Control}");
    await waitFor(() => expect(nav.className).toContain("open"));
    expect(document.activeElement).toBe(screen.getByRole("searchbox"));
    await user.keyboard("Book");
    // the page clicked: the column gives it back, the words stay, and the box is marked
    await user.click(screen.getByRole("heading", { level: 1, name: "Library" }));
    await waitFor(() => expect(nav.className).not.toContain("open"));
    expect((screen.getByRole("searchbox") as HTMLInputElement).value).toBe("Book");
    expect(screen.getByRole("searchbox").closest("label")?.className).toContain("searching");
  });
});

describe("what tells that a box scrolls", () => {
  it("names the edges with more beyond them", () => {
    expect(moreAt({ scrollTop: 0, scrollHeight: 500, clientHeight: 500 })).toBe("");
    expect(moreAt({ scrollTop: 0, scrollHeight: 800, clientHeight: 500 })).toBe("below");
    expect(moreAt({ scrollTop: 150, scrollHeight: 800, clientHeight: 500 })).toBe("above below");
    expect(moreAt({ scrollTop: 300, scrollHeight: 800, clientHeight: 500 })).toBe("above");
    // a pixel of rounding is not more to see
    expect(moreAt({ scrollTop: 1, scrollHeight: 801, clientHeight: 800 })).toBe("");
  });

  it("marks the menu's column, which scrolls in a short window", async () => {
    await openNarrow();
    const scroller = document.querySelector<HTMLElement>(".sidebar-scroll")!;
    // (every box of the test window is 700 tall; what it holds, as tall as one likes)
    fireEvent.scroll(scroller);
    expect(scroller.dataset.more).toBe("below");
  });
});

describe("a box wider than the page", () => {
  /** A box 400 wide holding `width`, scrolled by `left`. */
  function size(box: HTMLElement, width: number, left: number) {
    for (const [name, value] of Object.entries({ clientWidth: 400, scrollWidth: width, scrollLeft: left })) Object.defineProperty(box, name, { configurable: true, value });
    fireEvent.scroll(box);
  }

  it("names the sides with more beyond them, read from the left or from the right", () => {
    expect(moreAcross({ scrollLeft: 0, scrollWidth: 400, clientWidth: 400 })).toBe("");
    expect(moreAcross({ scrollLeft: 0, scrollWidth: 600, clientWidth: 400 })).toBe("after");
    expect(moreAcross({ scrollLeft: 100, scrollWidth: 600, clientWidth: 400 })).toBe("before after");
    expect(moreAcross({ scrollLeft: 200, scrollWidth: 600, clientWidth: 400 })).toBe("before");
    // (Arabic: from 0 down to -200)
    expect(moreAcross({ scrollLeft: -100, scrollWidth: 600, clientWidth: 400 })).toBe("before after");
    expect(moreAcross({ scrollLeft: -200, scrollWidth: 600, clientWidth: 400 })).toBe("before");
    expect(moreAcross({ scrollLeft: 1, scrollWidth: 401, clientWidth: 400 })).toBe("");
  });

  it("says so, and takes the keyboard, only while it scrolls", () => {
    render(
      <AcrossBox className="found-table-wrap">
        <table />
      </AcrossBox>,
    );
    const box = document.querySelector<HTMLElement>(".across-box.found-table-wrap")!;
    size(box, 600, 0);
    expect(box.dataset.across).toBe("after");
    expect(box.tabIndex).toBe(0);
    size(box, 600, 200);
    expect(box.dataset.across).toBe("before");
    size(box, 400, 0);
    expect(box.dataset.across).toBeUndefined();
    expect(box.hasAttribute("tabindex")).toBe(false);
  });
});

describe("the smallest window", () => {
  it("is the one the window is made with, a tile narrower than a third of a screen", () => {
    const [made] = JSON.parse(readFileSync(resolve(__dirname, "../src-tauri/tauri.conf.json"), "utf8")).app.windows;
    expect([made.minWidth, made.minHeight]).toEqual([...SMALLEST]);
    // (what the pages were looked at down to: `docs/JOURNAL.md`, "The window made as small as one column of covers")
    expect(SMALLEST).toEqual([400, 300]);
    expect(SMALLEST[0]).toBeLessThan(STACKED_UNDER);
    expect(SMALLEST[1]).toBeLessThan(LOW_UNDER);
  });
});

describe("the stylesheet in a tile", () => {
  const rules = styleFiles().flatMap((file) => rulesOf(file.text).map((rule) => ({ ...rule, file: file.name })));
  const under = (width: number) => `@media (max-width: ${width - 0.02}px)`;
  const low = `@media (max-height: ${LOW_UNDER - 0.02}px)`;
  const smallest = `${under(STACKED_UNDER)} and (max-height: ${LOW_UNDER - 0.02}px)`;
  const said = (media: string, selector: string) => Object.assign({}, ...rules.filter((r) => r.media === media && r.selector === selector).map((r) => r.decls)) as Record<string, string>;

  it("changes at the sizes of narrow.ts, all under 900 by 600", () => {
    const strays = rules
      .filter((r) => {
        const [, side, size] = /max-(width|height): ([\d.]+)px/.exec(r.media ?? "") ?? [];
        return side && Number(size) <= (side === "width" ? TILE_UNDER : LOW_UNDER) && ![under(TILE_UNDER), under(STACKED_UNDER), low, smallest].includes(r.media!);
      })
      .map((r) => `${r.file}: ${r.media} ${r.selector}`);
    // (the two covers compared, one under the other since long before the tiles)
    expect(strays).toEqual(["09-readers.css: @media (max-width: 760px) .compare"]);
  });

  it("has a book's page in one column, and wide tables scroll in their own box", () => {
    expect(said(under(STACKED_UNDER), ".book-page")["grid-template-columns"]).toBe("minmax(0, 1fr)");
    expect(said(under(TILE_UNDER), ".across-box")["overflow-x"]).toBe("auto");
  });

  it("has nothing wider than a page of 320 pixels, that of a window 400 wide", () => {
    const narrow = under(TILE_UNDER);
    const stacked = under(STACKED_UNDER);
    // two copies of a book, each a card of 300 pixels
    expect(said(narrow, ".dup-books")["grid-template-columns"]).toContain("minmax(min(300px, 100%), 1fr)");
    // a name for the screen reader in a table's cell stays in the box the table scrolls in
    expect(said(narrow, ".across-box").position).toBe("relative");
    // a long word, a file's name: broken at the end of the line
    expect(said(narrow, ".said-body")["overflow-wrap"]).toBe("anywhere");
    expect(said(narrow, ".shortcuts dd")["overflow-wrap"]).toBe("anywhere");
    // what a shortcut does, under its keys where it has no room beside them
    expect(said(narrow, ".shortcuts > div")["flex-wrap"]).toBe("wrap");
    expect(said(narrow, ".shortcuts dd").flex).toBe("1 1 8rem");
    // what stood beside something of a fixed width is no wider than the room left
    for (const selector of [".edit-books", ".reader-colors li", ".composer, .composer-row", ".sign-in-ways"]) expect(said(stacked, selector)["grid-template-columns"], selector).toBe("minmax(0, 1fr)");
    expect(said(stacked, ".book-side")["grid-template-columns"]).toBe("min(130px, 38%) minmax(0, 1fr)");
    expect(said(stacked, ".book-side > .book-do")["grid-template-columns"]).toBe("minmax(0, 1fr)");
    // ("Continue (41 %)" says less there rather than put "⋯" under it: `readButton.test.tsx`)
    expect(said(stacked, ".book-side .book-read")?.["flex-wrap"]).toBeUndefined();
    expect(said(stacked, ".edit-books-row")["flex-wrap"]).toBe("wrap");
    // the reader's buttons in one row that wraps; those of a cover in large, what a click does under them
    expect(said(stacked, ".reading-tools").display).toBe("contents");
    expect(said(stacked, ".viewer-bar")["flex-wrap"]).toBe("wrap");
    expect(said(stacked, ".viewer-hint")["flex-basis"]).toBe("100%");
  });

  it("keeps what the column hides inside the column, in a low window", () => {
    expect(said(low, ".sidebar-scroll").position).toBe("relative");
  });

  it("lays the column under a cover looked at in large", () => {
    expect(rules.find((r) => r.selector === ".app:has(.viewer) .sidebar.rail")?.decls["z-index"]).toBe("auto");
  });
});
