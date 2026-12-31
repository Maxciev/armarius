// @vitest-environment jsdom
// The reader (session R of the audit): its three rough edges, in the whole window drawn on the
// stand-in for Tauri, with the stand-in for the reading engine (`testing/foliate.ts`). What the
// reader's tools have to stand on is in `readerTools.test.tsx`.
//
// - A book left for the library stays open, at its page: coming back to its tab shows it at once,
//   with nothing read or laid out again; it hears no key meanwhile; past three, the one shown longest
//   ago closes. ("At once" is in the click itself, the work of the engine counted, not timed: a
//   computer busy with other things made a bound of 100 ms fail.)
// - F11 takes the whole screen, the menu and the tabs hidden; F11 or Escape gives the window back,
//   as does leaving the book.
// - A book of pages (PDF, CBZ) opens on a light paper whatever the other books' is, or the theme's;
//   the paper chosen in it is kept for such books alone, and the other way round.
// - Margins and the space between lines, beside the size of the text: chosen, kept, and given to
//   the engine.
// - A book with several files the reader shows (an EPUB and a PDF): its page says which one "Read"
//   opens, and gives the choice; a book open in one is opened again in the other, at the same part
//   of the book, and that file is the one it is read in from then on.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { KEPT_OPEN } from "./useReadingTabs";
import { engine, layPage, resetEngine, viewOf } from "./testing/foliate";
import { rulesOf, stylesheet } from "./testing/stylesheet";
import { DEFAULT_LOOK, PAPERS } from "./reading";
import { pageStyles } from "./readingPage";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

/** The whole screen, as a browser gives it (jsdom has none): what is asked, and whether it is taken. */
let fullElement: Element | null = null;
const requestFullscreen = vi.fn(async () => {
  fullElement = document.documentElement;
});
const exitFullscreen = vi.fn(async () => {
  fullElement = null;
});

beforeEach(() => {
  resetEngine();
  fullElement = null;
  requestFullscreen.mockClear();
  exitFullscreen.mockClear();
  Object.defineProperty(document, "fullscreenElement", { configurable: true, get: () => fullElement });
  Object.defineProperty(document, "exitFullscreen", { configurable: true, value: exitFullscreen });
  Object.defineProperty(HTMLElement.prototype, "requestFullscreen", { configurable: true, value: requestFullscreen });
});

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/**
 * Armarius opened on a book being read (Book 003, at 40 %), with the other books given open too;
 * `formats`: those that are not EPUBs, by their card's id.
 */
async function reading(tabs = ["uuid-3"], look: Record<string, unknown> = {}, formats: Record<string, string> = {}, before: (backend: Backend) => void = () => {}) {
  const books = madeUpBooks().map((book) => (book.uuid && formats[book.uuid] ? { ...book, formats: [formats[book.uuid]] } : book));
  const backend = new Backend(books).answer("reading_memory", () => ({
    tabs,
    active: tabs[0],
    places: Object.fromEntries(tabs.map((tab) => [tab, { format: formats[tab] ?? "EPUB", cfi: "epubcfi(/6/40)", fraction: 0.4 }])),
    look,
  }));
  backend.answer("book_file", () => new ArrayBuffer(8));
  before(backend);
  backend.install();
  const user = userEvent.setup();
  const { container } = render(<App />);
  const tablist = await screen.findByRole("tablist", { name: "Open books" });
  const layer = await shownLayer(container);
  await within(layer).findByRole("button", { name: "Next page" });
  return { backend, user, container, tablist };
}

/** The book shown, the only layer that is not kept away. */
async function shownLayer(container: HTMLElement): Promise<HTMLElement> {
  let layer: HTMLElement | null = null;
  await waitFor(() => {
    layer = container.querySelector<HTMLElement>(".reading-layer:not([data-away])");
    expect(layer).toBeTruthy();
  });
  return layer!;
}

/** The place in the book, as the foot of the book shown says it. */
function shownPercent(container: HTMLElement): string {
  return container.querySelector(".reading-layer:not([data-away]) .reading-percent")?.textContent ?? "";
}

describe("the strip of the books open", () => {
  it("is a landmark of its own, as the rest of the window is", async () => {
    const { tablist } = await reading();
    const strip = screen.getByRole("navigation", { name: "Open books" });
    expect(strip.contains(tablist)).toBe(true);
    expect(strip.className).toBe("tabs");
  });
});

describe("a book left for the library", () => {
  it("is shown again at its page in the click itself, nothing read nor laid out again; meanwhile it hears no key", async () => {
    const { backend, user, container, tablist } = await reading();
    const layer = container.querySelector<HTMLElement>(".reading-layer")!;
    const view = viewOf(layer);
    expect(backend.asked("book_file")).toHaveLength(1);
    expect(shownPercent(container)).toMatch(/^40\s?%$/);

    await user.click(within(tablist).getByRole("tab", { name: "Home" }));
    // still there, laid out as it was, but unseen and out of reach
    expect(layer.isConnected).toBe(true);
    expect(layer.hasAttribute("data-away")).toBe(true);
    expect(layer.hasAttribute("inert")).toBe(true);
    expect(container.querySelector("main.content")?.hasAttribute("inert")).toBe(false);
    await user.keyboard("{ArrowRight}{PageDown} ");
    expect(engine.turned).toEqual([]);

    // (the stand-in does count: opening the book was work)
    expect(engine.work).toEqual(expect.arrayContaining(["open", "init", "styles"]));
    engine.work = [];
    const asked = backend.calls.length;
    // one click, and the book is there before anything else runs: no wait, no answer awaited
    fireEvent.click(within(tablist).getByRole("tab", { name: /^Book 003/ }));
    const shown = container.querySelector<HTMLElement>(".reading-layer:not([data-away])")!;
    expect(shown).toBe(layer);
    expect(viewOf(shown)).toBe(view);
    expect(within(shown).queryByText("Opening the book…")).toBeNull();
    expect(shownPercent(container)).toMatch(/^40\s?%$/);
    // the file was not read again, nor the book opened, placed or laid out again, then or once
    // what the click set going has run (its effects and what they await; no time is waited: a
    // computer busy with other things made a wait of 50 ms meet the place's saving, session 75d)
    await act(async () => {});
    expect(engine.work).toEqual([]);
    // (the one thing asked of the Rust side: to note which tab is shown; the place reached when
    // the book opened is saved 400 ms after it, whenever that falls, and is the same 40 %)
    const since = backend.calls.slice(asked);
    expect(since.filter((call) => call.cmd !== "reading_save_place").map((call) => call.cmd)).toEqual(["reading_save_tabs"]);
    for (const saved of since.filter((call) => call.cmd === "reading_save_place")) expect(saved.args.place).toMatchObject({ fraction: 0.4 });
    expect(backend.asked("book_file")).toHaveLength(1);
    expect(engine.opened).toBe(1);

    // and it hears the keys again
    await user.keyboard("{ArrowRight}");
    expect(engine.turned).toEqual(["next"]);
  });

  it(`stays open with the ${KEPT_OPEN - 1} others shown last; one more closes the one shown longest ago`, async () => {
    const tabs = ["uuid-3", "uuid-5", "uuid-7", "uuid-9"];
    const { backend, user, container, tablist } = await reading(tabs);
    for (const name of ["Book 005", "Book 007"]) {
      await user.click(within(tablist).getByRole("tab", { name: new RegExp(`^${name}`) }));
      await within(await shownLayer(container)).findByRole("button", { name: "Next page" });
    }
    expect(container.querySelectorAll(".reading-layer")).toHaveLength(3);
    await user.click(within(tablist).getByRole("tab", { name: /^Book 009/ }));
    await within(await shownLayer(container)).findByRole("button", { name: "Next page" });
    expect(container.querySelectorAll(".reading-layer")).toHaveLength(KEPT_OPEN);
    expect(backend.asked("book_file").map((asked) => asked.id)).toEqual([3, 5, 7, 9]);

    // Book 005 is still open; Book 003, shown longest ago, is opened again from its file
    await user.click(within(tablist).getByRole("tab", { name: /^Book 005/ }));
    await within(await shownLayer(container)).findByRole("button", { name: "Next page" });
    expect(backend.asked("book_file").map((asked) => asked.id)).toEqual([3, 5, 7, 9]);
    await user.click(within(tablist).getByRole("tab", { name: /^Book 003/ }));
    await within(await shownLayer(container)).findByRole("button", { name: "Next page" });
    expect(backend.asked("book_file").map((asked) => asked.id)).toEqual([3, 5, 7, 9, 3]);

    // a tab closed closes its book
    await user.click(screen.getByRole("button", { name: "Close “Book 003”" }));
    await waitFor(() => expect(container.querySelectorAll(".reading-layer")).toHaveLength(2));
  });
});

describe("the way out of a book, by the keyboard (lot A of the design audit)", () => {
  it("Ctrl+W closes the tab of the book shown, and none held down; the one beside it is shown, then the page under them", async () => {
    const { user, container, tablist } = await reading(["uuid-3", "uuid-4"]);
    await user.keyboard("{Control>}w{/Control}");
    await waitFor(() => expect(within(tablist).queryByRole("tab", { name: /^Book 003/ })).toBeNull());
    expect(within(tablist).getByRole("tab", { name: /^Book 004/, selected: true })).toBeTruthy();
    await within(await shownLayer(container)).findByRole("button", { name: "Next page" });
    // (kept down, the key closes one book, not all)
    fireEvent.keyDown(window, { key: "w", ctrlKey: true, repeat: true });
    expect(within(tablist).getByRole("tab", { name: /^Book 004/, selected: true })).toBeTruthy();
    await user.keyboard("{Control>}w{/Control}");
    await waitFor(() => expect(screen.queryByRole("tablist", { name: "Open books" })).toBeNull());
    expect(container.querySelector(".reading-layer")).toBeNull();
    // with no book shown, the key is not Armarius's
    expect(fireEvent.keyDown(window, { key: "w", ctrlKey: true })).toBe(true);
  });

  it("“?” and Ctrl+K are heard from the book's own page: the shortcuts, and what is done to the book read", async () => {
    const { container } = await reading(["uuid-3"]);
    const layer = await shownLayer(container);
    const doc = layPage(viewOf(layer), "<p>It was the best of times.</p>");
    expect(fireEvent.keyDown(doc.body, { key: "?", shiftKey: true })).toBe(false);
    const list = await screen.findByRole("dialog", { name: "Keyboard shortcuts" });
    fireEvent.keyDown(list, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(layer.hasAttribute("data-away")).toBe(false);
    expect(fireEvent.keyDown(doc.body, { key: "k", ctrlKey: true })).toBe(false);
    const palette = await screen.findByRole("dialog", { name: "Pages and actions" });
    const mark = await within(palette).findByRole("option", { name: /^Mark as (un)?read/ });
    expect(mark.textContent).toContain("Book 003");
    // (not what its page does, nor what would take it away under the reader)
    const names = within(palette)
      .getAllByRole("option")
      .map((o) => o.querySelector("span")!.textContent);
    for (const name of ["Read", "Edit", "Edit…", "Remove from the library…"]) expect(names).not.toContain(name);
  });

  it("the palette takes the book read off no shelf it is not on, though that shelf's page is under it", async () => {
    const { user, container, tablist } = await reading(["uuid-3"], {}, {}, (backend) => {
      backend.shelves.push({ id: "shelf-1", name: "Summer", search: null, pinned: true, books: [5], created: "2026-12-01T00:00:00Z" });
    });
    await user.click(within(tablist).getAllByRole("tab")[0]);
    await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Summer/ }));
    await screen.findByRole("heading", { level: 1, name: "Summer" });
    // (from a book of that shelf, it is offered)
    const five = await waitFor(() => {
      const found = container.querySelector<HTMLElement>('main.content [data-book="5"]');
      expect(found).toBeTruthy();
      return found!;
    });
    await act(async () => five.focus());
    await user.keyboard("{Control>}k{/Control}");
    let palette = await screen.findByRole("dialog", { name: "Pages and actions" });
    expect(await within(palette).findByRole("option", { name: /Summer.*Book 005/ })).toBeTruthy();
    await user.keyboard("{Escape}");
    await user.click(within(tablist).getByRole("tab", { name: /^Book 003/ }));
    await user.keyboard("{Control>}k{/Control}");
    palette = await screen.findByRole("dialog", { name: "Pages and actions" });
    await within(palette).findByRole("option", { name: /^Mark as (un)?read/ });
    expect(within(palette).queryByRole("option", { name: /Summer.*Book 003/ })).toBeNull();
  });

  it("what the palette could not do to the book read over its own page is said over the book", async () => {
    const { user, container, tablist } = await reading(["uuid-5"], {}, {}, (backend) => {
      backend.answer("book_set_read", () => {
        throw { code: "io", detail: "The file is held by another program." };
      });
    });
    await user.click(within(tablist).getAllByRole("tab")[0]);
    await user.click(await screen.findByRole("button", { name: /^Library/ }));
    await user.click(await screen.findByRole("button", { name: /^(Read)?Book 005/ }));
    const under = await waitFor(() => container.querySelector<HTMLElement>(".book-layer")!);
    await within(under).findByRole("heading", { level: 1 });
    await user.click(within(tablist).getByRole("tab", { name: /^Book 005/ }));
    expect(under.hasAttribute("inert")).toBe(true);
    await user.keyboard("{Control>}k{/Control}");
    const palette = await screen.findByRole("dialog", { name: "Pages and actions" });
    await user.click(await within(palette).findByRole("option", { name: /^Mark as (un)?read/ }));
    await waitFor(() => expect(document.querySelector(".said-place")?.textContent ?? "").toContain("The file is held by another program."));
  });

  it("Ctrl+W and Alt+Left are heard from the book's own page too; Escape leaves nothing", async () => {
    const { container } = await reading(["uuid-3", "uuid-4"]);
    const layer = await shownLayer(container);
    const doc = layPage(viewOf(layer), "<p>It was the best of times.</p>");
    fireEvent.keyDown(doc.body, { key: "Escape" });
    expect(layer.hasAttribute("data-away")).toBe(false);
    // (kept from the web view, whose own "back" and "close" these are)
    expect(fireEvent.keyDown(doc.body, { key: "ArrowLeft", altKey: true })).toBe(false);
    await waitFor(() => expect(layer.hasAttribute("data-away")).toBe(true));

    fireEvent.click(screen.getByRole("tab", { name: /^Book 003/ }));
    expect(layer.hasAttribute("data-away")).toBe(false);
    expect(fireEvent.keyDown(doc.body, { key: "w", ctrlKey: true })).toBe(false);
    await waitFor(() => expect(screen.queryByRole("tab", { name: /^Book 003/ })).toBeNull());
  });

  it("closes nothing under a question or the palette, which has the keyboard", async () => {
    const { user } = await reading();
    await user.keyboard("{Control>}k{/Control}");
    await screen.findByRole("dialog", { name: "Pages and actions" });
    await user.keyboard("{Control>}w{/Control}");
    fireEvent.keyDown(window, { key: "w", ctrlKey: true });
    expect(screen.getByRole("tab", { name: /^Book 003/ })).toBeTruthy();
  });

  it("the book's page under the reader is out of the keyboard's reach, and back in it once the book is left", async () => {
    const { user, container, tablist } = await reading();
    await user.click(within(tablist).getAllByRole("tab")[0]);
    await user.click(await screen.findByRole("button", { name: /^Library/ }));
    await user.click(await screen.findByRole("button", { name: /^(Read)?Book 005/ }));
    const under = await waitFor(() => container.querySelector<HTMLElement>(".book-layer")!);
    await within(under).findByRole("heading", { level: 1 });
    expect(under.hasAttribute("inert")).toBe(false);
    await user.click(within(tablist).getByRole("tab", { name: /^Book 003/ }));
    expect(under.hasAttribute("inert")).toBe(true);
    await user.click(within(tablist).getAllByRole("tab")[0]);
    expect(under.hasAttribute("inert")).toBe(false);
  });

  it("the reader is the window's main part, under the book's title; a book kept behind is neither", async () => {
    const { user, container, tablist } = await reading();
    const layer = await shownLayer(container);
    const main = () => screen.getAllByRole("main").filter((one) => !one.closest("[inert]"));
    expect(main()).toEqual([layer]);
    expect(within(layer).getByRole("heading", { level: 1 }).textContent).toContain("Book 003");
    await user.click(within(tablist).getAllByRole("tab")[0]);
    expect(main()).toEqual([container.querySelector("main.content")]);
  });
});

describe("the whole screen", () => {
  it("F11 takes it, the menu and the tabs hidden; F11 gives the window back as it was", async () => {
    const { user, container } = await reading();
    const app = container.querySelector(".app")!;
    const button = () => within(container.querySelector<HTMLElement>(".reading-layer")!).getByRole("button", { name: "Full screen" });
    expect(app.classList.contains("reading-wide")).toBe(false);

    await user.keyboard("{F11}");
    expect(requestFullscreen).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(app.classList.contains("reading-wide")).toBe(true));
    expect(button().getAttribute("aria-pressed")).toBe("true");
    // (no "Show the menu" while the whole screen is taken: F11 or Escape gives it back)
    expect(screen.queryByRole("button", { name: "Show the menu" })).toBeNull();

    await user.keyboard("{F11}");
    expect(exitFullscreen).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(app.classList.contains("reading-wide")).toBe(false));
    expect(button().getAttribute("aria-pressed")).toBe("false");
  });

  it("Escape gives it back, the menu as it was before; so does leaving the book for the library", async () => {
    const { user, container, tablist } = await reading();
    const app = container.querySelector(".app")!;
    // the menu hidden first: Escape from the whole screen leaves it hidden
    await user.click(screen.getByRole("button", { name: "Hide the menu" }));
    await user.click(screen.getByRole("button", { name: "Full screen" }));
    expect(requestFullscreen).toHaveBeenCalledTimes(1);
    await user.keyboard("{Escape}");
    expect(exitFullscreen).toHaveBeenCalledTimes(1);
    expect(app.classList.contains("reading-wide")).toBe(true);
    await user.click(screen.getByRole("button", { name: "Show the menu" }));

    await user.keyboard("{F11}");
    expect(requestFullscreen).toHaveBeenCalledTimes(2);
    await user.click(within(tablist).getByRole("tab", { name: "Home" }));
    await waitFor(() => expect(exitFullscreen).toHaveBeenCalledTimes(2));
    expect(app.classList.contains("reading-wide")).toBe(false);
    // F11 on the library is not the reader's
    await user.keyboard("{F11}");
    expect(requestFullscreen).toHaveBeenCalledTimes(2);
  });
});

describe("margins and the space between lines", () => {
  it("are chosen beside the size of the text, kept, and given to the engine", async () => {
    const { backend, user, container } = await reading();
    const layer = container.querySelector<HTMLElement>(".reading-layer")!;
    const view = viewOf(layer);
    // the usual ones, as before
    expect(view.renderer.attributes.get("gap")).toBe("6%");
    expect(view.renderer.attributes.get("margin")).toBe("40px");
    expect(view.renderer.attributes.get("max-inline-size")).toBe("616px");
    expect(view.renderer.styles).toMatch(/line-height: 1\.55;/);

    await user.click(within(layer).getByRole("button", { name: "Display" }));
    const margins = within(layer).getByRole("radiogroup", { name: "Margins" });
    const spacing = within(layer).getByRole("radiogroup", { name: "Line spacing" });
    expect(within(margins).getByRole("radio", { name: "Usual" }).getAttribute("aria-checked")).toBe("true");
    // (after the size of the text, before the typeface)
    const labels = [...layer.querySelectorAll(".reading-look .foot-label")].map((label) => label.textContent);
    expect(labels.slice(0, 5)).toEqual(["Paper", "Text size", "Margins", "Line spacing", "Typeface"]);

    await user.click(within(margins).getByRole("radio", { name: "Wide" }));
    await waitFor(() => expect(view.renderer.attributes.get("gap")).toBe("10%"));
    expect(view.renderer.attributes.get("margin")).toBe("64px");
    expect(view.renderer.attributes.get("max-inline-size")).toBe("528px");
    expect(backend.asked("reading_save_look").slice(-1)[0].look).toMatchObject({ margins: "wide", spacing: "usual", size: 110 });

    await user.click(within(spacing).getByRole("radio", { name: "Loose" }));
    await waitFor(() => expect(view.renderer.styles).toMatch(/line-height: 1\.8;/));
    expect(backend.asked("reading_save_look").slice(-1)[0].look).toMatchObject({ margins: "wide", spacing: "loose" });
    expect(within(spacing).getByRole("radio", { name: "Loose" }).getAttribute("aria-checked")).toBe("true");
  });

  it("kept from before are those the book opens with", async () => {
    const { container } = await reading(["uuid-3"], { paper: "cream", size: 130, margins: "narrow", spacing: "tight" });
    const view = viewOf(container.querySelector(".reading-layer")!);
    expect(view.renderer.attributes.get("gap")).toBe("3%");
    expect(view.renderer.attributes.get("margin")).toBe("24px");
    expect(view.renderer.attributes.get("max-inline-size")).toBe("806px");
    expect(view.renderer.styles).toMatch(/line-height: 1\.35;/);
  });
});

describe("the paper of a book of pages", () => {
  const stageOf = (layer: HTMLElement) => layer.querySelector<HTMLElement>(".reading-stage")!;
  /** The paper marked as chosen in the Display panel of the book shown, among those offered. */
  async function papers(user: ReturnType<typeof userEvent.setup>, layer: HTMLElement) {
    if (!within(layer).queryByRole("radiogroup", { name: "Paper" })) await user.click(within(layer).getByRole("button", { name: "Display" }));
    const offered = within(within(layer).getByRole("radiogroup", { name: "Paper" })).getAllByRole("radio");
    return { offered: offered.map((radio) => radio.textContent), chosen: offered.filter((radio) => radio.getAttribute("aria-checked") === "true").map((radio) => radio.textContent) };
  }

  it.each(["PDF", "CBZ"])("is a light one when the others are read at night (%s); Night chosen there is for such books alone", async (format) => {
    const { backend, user, container, tablist } = await reading(["uuid-3", "uuid-5"], { paper: "night" }, { "uuid-3": format });
    const comic = await shownLayer(container);
    expect(backend.asked("book_file")[0]).toMatchObject({ id: 3, format });
    expect(stageOf(comic).dataset).toMatchObject({ paper: "eink", format: format.toLowerCase() });
    expect(viewOf(comic).renderer.styles).toMatch(/color-scheme: light;/);
    expect(await papers(user, comic)).toEqual({ offered: ["E-ink", "Cream", "Night"], chosen: ["E-ink"] });

    // an EPUB beside it is still at night; a paper chosen there leaves the comic's as it was
    await user.click(within(tablist).getByRole("tab", { name: /^Book 005/ }));
    const novel = await shownLayer(container);
    await within(novel).findByRole("button", { name: "Next page" });
    expect(stageOf(novel).dataset).toMatchObject({ paper: "night", format: "epub" });
    expect((await papers(user, novel)).chosen).toEqual(["Night"]);
    await user.click(within(novel).getByRole("radio", { name: "Cream" }));
    await user.click(within(novel).getByRole("radio", { name: "Night" }));
    expect(stageOf(novel).dataset.paper).toBe("night");
    expect(stageOf(comic).dataset.paper).toBe("eink");

    // Night chosen in the comic is shown, marked and kept, for books of pages
    await user.click(within(tablist).getByRole("tab", { name: /^Book 003/ }));
    await user.click(within(comic).getByRole("radio", { name: "Night" }));
    expect(stageOf(comic).dataset.paper).toBe("night");
    expect((await papers(user, comic)).chosen).toEqual(["Night"]);
    expect(backend.asked("reading_save_look").slice(-1)[0].look).toMatchObject({ paper: "night", pagesPaper: "night" });
    // and a light one again leaves the novel at night
    await user.click(within(comic).getByRole("radio", { name: "Cream" }));
    expect(stageOf(comic).dataset.paper).toBe("cream");
    expect(stageOf(novel).dataset.paper).toBe("night");
    expect(backend.asked("reading_save_look").slice(-1)[0].look).toMatchObject({ paper: "night", pagesPaper: "cream" });
  });

  it("is a light one too when the theme worn brings the night one", async () => {
    localStorage.setItem("armarius.theme", "neon");
    const { backend, user, container, tablist } = await reading(["uuid-3", "uuid-5"], {}, { "uuid-3": "PDF" });
    const comic = await shownLayer(container);
    expect(stageOf(comic).dataset.paper).toBe("eink");
    await user.click(within(tablist).getByRole("tab", { name: /^Book 005/ }));
    const novel = await shownLayer(container);
    await within(novel).findByRole("button", { name: "Next page" });
    expect(stageOf(novel).dataset.paper).toBe("night");

    await user.click(within(tablist).getByRole("tab", { name: /^Book 003/ }));
    expect((await papers(user, comic)).chosen).toEqual(["E-ink"]);
    await user.click(within(comic).getByRole("radio", { name: "Cream" }));
    expect(stageOf(comic).dataset.paper).toBe("cream");
    expect(stageOf(novel).dataset.paper).toBe("night");
    const { look } = backend.asked("reading_save_look").slice(-1)[0] as { look: object };
    expect(look).toMatchObject({ paper: "eink", pagesPaper: "cream" });
    expect(look).not.toHaveProperty("themePaper");
  });
});

describe("the ground of a page", () => {
  // (a page whose scheme is not that of the box it is in is given an opaque ground by the web view:
  // a novel at night under a light theme was a darker rectangle on its paper)
  it("is its paper under every theme: the page's box is light or dark as the page is", () => {
    const rules = rulesOf(stylesheet());
    const box = (selector: string) => rules.filter((rule) => rule.selector === selector).flatMap((rule) => rule.decls["color-scheme"] ?? []);
    for (const paper of PAPERS) {
      const own = box(`.reading-stage[data-paper="${paper}"] .reading-page`);
      const scheme = [...box(".reading-page"), ...own].slice(-1)[0];
      expect(pageStyles({ ...DEFAULT_LOOK, paper }), paper).toContain(`color-scheme: ${scheme};`);
    }
  });
});

describe("the panels in a low window (session 57b)", () => {
  /** The declarations of a rule of the stylesheet, by its selector alone, comments left out. */
  function rule(selector: string): string {
    const css = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const found = css.match(new RegExp(`(?:^|})\\s*${escaped}\\s*\\{([^}]*)\\}`));
    expect(found, selector).toBeTruthy();
    return found![1];
  }

  it("scroll inside the stage whatever its height: neither is taller than the stage", () => {
    // the display: from 8 px under the bar, at most the stage's height less 16 px, the rest scrolled
    const look = rule(".reading-look");
    expect(look).toMatch(/max-height:\s*calc\(100% - 16px\)/);
    expect(look).toMatch(/overflow-y:\s*auto/);
    expect(look).toMatch(/top:\s*8px/);
    // the contents: the whole height of the stage, scrolled
    const contents = rule(".reading-contents");
    expect(contents).toMatch(/top:\s*0/);
    expect(contents).toMatch(/bottom:\s*0/);
    expect(contents).toMatch(/overflow-y:\s*auto/);
    // and the stage they are drawn in is the box they are measured against
    expect(rule(".reading-stage")).toMatch(/position:\s*relative/);
  });

  it("take the focus when opened: the keys scroll them instead of turning the page; Escape gives the focus back", async () => {
    const { user, container } = await reading();
    const layer = container.querySelector<HTMLElement>(".reading-layer")!;
    const display = within(layer).getByRole("button", { name: "Display" });
    display.focus();
    await user.keyboard("{Enter}");
    const panel = within(layer).getByRole("group", { name: "Display" });
    await waitFor(() => expect(document.activeElement).toBe(panel));

    await user.keyboard("{ArrowDown}{PageDown}{ArrowRight} ");
    expect(engine.turned).toEqual([]);
    // Tab goes through its choices
    await user.tab();
    expect(panel.contains(document.activeElement)).toBe(true);
    await user.keyboard("{ArrowDown}");
    expect(engine.turned).toEqual([]);

    await user.keyboard("{Escape}");
    expect(within(layer).queryByRole("group", { name: "Display" })).toBeNull();
    expect(document.activeElement).toBe(display);
    // the panel closed, the keys turn the page again
    await user.keyboard("{ArrowDown}");
    expect(engine.turned).toEqual(["next"]);
  });
});

describe("a book whose file is another than the one its place was kept in", () => {
  // (a place kept in a book laid out in advance has no path in its page, and the path of another edition may lead nowhere: the engine throws at both)
  it.each(["epubcfi(/6/40)", "epubcfi(/6/40!/4/900/1:12)"])("opens at the part read (%s)", async (cfi) => {
    engine.replaced = true;
    const backend = new Backend(madeUpBooks()).answer("reading_memory", () => ({ tabs: ["uuid-3"], active: "uuid-3", places: { "uuid-3": { format: "EPUB", cfi, fraction: 0.4 } } }));
    backend.answer("book_file", () => new ArrayBuffer(8));
    backend.install();
    const { container } = render(<App />);
    await waitFor(() => expect(container.querySelector<HTMLInputElement>(".reading-progress")?.disabled).toBe(false));
    expect(screen.queryByText("This book cannot be shown.")).toBeNull();
    expect(engine.work.filter((work) => ["init", "goToFraction"].includes(work))).toEqual(["init", "goToFraction"]);
    expect(container.querySelector(".reading-percent")?.textContent).toMatch(/40/);
    // (the beginning of the chapter, said meanwhile, is not the place kept)
    await waitFor(() => expect(backend.asked("reading_save_place")).toHaveLength(1));
    expect(backend.asked("reading_save_place")[0]).toMatchObject({ place: { fraction: 0.4 } });
  });
});

describe("a book with several files the reader shows", () => {
  it("is read in the one chosen on its page: opened again there, at the same part of the book, and in that one from then on", async () => {
    // Book 003 has an EPUB and a PDF; it was left in its EPUB, at 40 %
    const books = madeUpBooks().map((book) => (book.uuid === "uuid-3" ? { ...book, formats: ["EPUB", "PDF"] } : book));
    const backend = new Backend(books).answer("reading_memory", () => ({
      tabs: ["uuid-3"],
      active: "uuid-3",
      places: { "uuid-3": { format: "EPUB", cfi: "epubcfi(/6/40)", fraction: 0.4 } },
      look: {},
    }));
    backend.answer("book_file", () => new ArrayBuffer(8));
    backend.answer("book_cover_search", () => ({ covers: [], recommended: null, current: { w: 600, h: 900 }, warnings: [] }));
    backend.install();
    const user = userEvent.setup();
    const { container } = render(<App />);
    const tablist = await screen.findByRole("tablist", { name: "Open books" });
    await within(await shownLayer(container)).findByRole("button", { name: "Next page" });
    // (the file it was left in, at the very place it was left)
    expect(backend.asked("book_file")).toEqual([{ id: 3, format: "EPUB" }]);
    expect(engine.work).toContain("init");
    expect(engine.work).not.toContain("goToFraction");

    // its page: "Read" opens the EPUB, which is said under it; a book with one file says nothing
    await user.click(within(tablist).getByRole("tab", { name: "Home" }));
    await user.click(container.querySelector<HTMLElement>('nav [data-page="library"]')!);
    await user.click(await screen.findByRole("button", { name: /^Sort by:/ }));
    await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
    await user.click(await screen.findByRole("button", { name: /^(Read)?Book 003(?!\d)/ }));
    await screen.findByRole("heading", { level: 1, name: "Book 003" });
    await user.click(screen.getByRole("button", { name: "File to read: EPUB" }));
    expect((await screen.findByRole("menuitemcheckbox", { name: "Read the EPUB file" })).getAttribute("aria-checked")).toBe("true");
    const pdf = screen.getByRole("menuitemcheckbox", { name: "Read the PDF file" });
    expect(pdf.getAttribute("aria-checked")).toBe("false");

    // the PDF chosen: the book is opened again, in that file, at the part of the book reached (a
    // place in the EPUB is none in the PDF)
    engine.work = [];
    await user.click(pdf);
    await waitFor(() =>
      expect(backend.asked("book_file")).toEqual([
        { id: 3, format: "EPUB" },
        { id: 3, format: "PDF" },
      ]),
    );
    const layer = await shownLayer(container);
    await within(layer).findByRole("button", { name: "Next page" });
    expect(layer.querySelector(".reading-stage")?.getAttribute("data-format")).toBe("pdf");
    expect(container.querySelectorAll(".reading-layer")).toHaveLength(1);
    expect(engine.work).toContain("goToFraction");
    expect(engine.work).not.toContain("init");
    expect(shownPercent(container)).toMatch(/^40\s?%$/);
    // the place kept is in the PDF: the file it is read in the next time
    await waitFor(() => expect(backend.asked("reading_save_place").slice(-1)).toMatchObject([{ book: "uuid-3", place: { format: "PDF", fraction: 0.4 } }]));

    // back on its page: the PDF is the one named, and "Continue" shows the book as it is,
    // nothing read again
    await user.click(within(tablist).getByRole("tab", { name: "Library" }));
    expect(screen.getByRole("button", { name: "File to read: PDF" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /^Continue \(/ }));
    expect(await shownLayer(container)).toBe(layer);
    expect(backend.asked("book_file")).toHaveLength(2);
  });
});
