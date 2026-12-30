// @vitest-environment jsdom
// Long titles and large numbers (lot C of docs/DESIGN-AUDIT.md): eight books open, a title of
// 370 characters, a name without a space, 34 authors, 64 tags, a series of 151 volumes. What a
// browser alone lays out (widths, lines) was measured in the preview, and is in the journal; here,
// what is drawn, what the keyboard does and what the stylesheet says.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import i18n from "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { rulesOf, stylesheet } from "./testing/stylesheet";
import { ReadingTabs } from "./components/ReadingTabs";
import { BookCard } from "./components/BookCard";
import { fmtIndex } from "./library";
import { seriesText } from "./sorting";
import type { Book, LibraryView } from "./types";

afterEach(async () => {
  cleanup();
  if (i18n.language !== "en") await i18n.changeLanguage("en");
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const LIB = { thumbsDir: "", importedAt: "" } as unknown as LibraryView;
const rules = rulesOf(stylesheet());
/** What the sheet says of a selector, its plain rules put together (none of a theme's, nor of a media query's). */
const said = (selector: string) => Object.assign({}, ...rules.filter((rule) => !rule.media && rule.selector.split(/,\s*/).includes(selector)).map((rule) => rule.decls)) as Record<string, string>;

/** Opens the window on the library, ordered by title, then the page of the book `title`. */
async function openBook(title: string, books: Book[]) {
  const backend = new Backend(books);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books? · /);
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  await user.click(await screen.findByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) }));
  await screen.findByRole("heading", { level: 1, name: title });
  return { backend, user };
}
const page = () => document.querySelector<HTMLElement>(".book-page")!;

describe("the reading tabs", () => {
  const books = madeUpBooks(8);
  const keys = books.map((book) => book.uuid!);
  const drawn = (more: Partial<Parameters<typeof ReadingTabs>[0]> = {}) => {
    new Backend(books).install();
    const onSelect = vi.fn();
    const onClose = vi.fn();
    const props = { lib: LIB, books, active: keys[2], page: { name: "Series" }, progress: Object.fromEntries(keys.map((key) => [key, 0.4])), onSelect, onClose, ...more };
    const { container, rerender } = render(<ReadingTabs {...props} />);
    return { container, onSelect, onClose, again: (next: Partial<typeof props>) => rerender(<ReadingTabs {...props} {...next} />) };
  };
  const wide = (element: Element, client: number, scroll: number) => {
    Object.defineProperty(element, "clientWidth", { configurable: true, value: client });
    Object.defineProperty(element, "scrollWidth", { configurable: true, value: scroll });
  };

  it("the list of tabs holds tabs alone; the crosses stand beside it, each named", () => {
    const { container, onClose } = drawn();
    const list = screen.getByRole("tablist", { name: "Open books" });
    expect(within(list).getAllByRole("tab")).toHaveLength(9);
    expect(within(list).queryAllByRole("button")).toEqual([]);
    const crosses = screen.getAllByRole("button", { name: /^Close “/ });
    expect(crosses).toHaveLength(8);
    // (each in the column of its tab)
    const column = (element: Element) => (element as HTMLElement).style.gridColumn;
    expect(crosses.map(column)).toEqual([...container.querySelectorAll(".tab")].slice(1).map(column));
    fireEvent.click(crosses[4]);
    expect(onClose).toHaveBeenCalledWith(keys[4]);
  });

  it("the first tab has the name of the page it shows", () => {
    drawn();
    expect(screen.getAllByRole("tab")[0].textContent).toBe("Series");
  });

  it("is one stop of Tab, with the cross of the tab the keyboard is on; the arrows go from tab to tab, and turn no page", async () => {
    const { onSelect, onClose, again } = drawn();
    const heard = vi.fn();
    window.addEventListener("keydown", heard);
    const user = userEvent.setup();
    await user.tab();
    expect(document.activeElement).toBe(screen.getAllByRole("tab")[3]);
    heard.mockClear();
    await user.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(screen.getAllByRole("tab")[4]);
    await user.keyboard("{End}");
    expect(document.activeElement).toBe(screen.getAllByRole("tab")[8]);
    await user.keyboard("{ArrowRight}{Home}{ArrowRight}");
    expect(document.activeElement).toBe(screen.getAllByRole("tab")[1]);
    // (the reader hears the arrows at the window)
    expect(heard).not.toHaveBeenCalled();
    window.removeEventListener("keydown", heard);
    // going from tab to tab opens nothing: Enter does
    expect(onSelect).not.toHaveBeenCalled();
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledWith(keys[0]);
    await user.tab();
    expect(document.activeElement?.getAttribute("aria-label")).toBe(`Close “${books[0].title}”`);
    await user.tab({ shift: true });
    await user.keyboard("{Delete}");
    expect(onClose).toHaveBeenCalledWith(keys[0]);
    // (the book is still there: nothing is left to do once the strip is drawn again)
    again({});
    // out of the strip and back: on the tab shown
    act(() => (document.activeElement as HTMLElement).blur());
    await user.tab();
    expect(document.activeElement).toBe(screen.getAllByRole("tab")[3]);
  });

  it("scrolls with an arrow at each end when the tabs do not fit, and only then", () => {
    const { container, again } = drawn();
    const strip = container.querySelector(".tabs")!;
    const row = container.querySelector(".tabs-row")!;
    wide(strip, 840, 840);
    wide(row, 840, 840);
    again({});
    expect(container.querySelectorAll(".tabs-more")).toHaveLength(0);
    wide(row, 784, 1348);
    again({});
    const [before, after] = [...container.querySelectorAll<HTMLButtonElement>(".tabs-more")];
    expect([before.disabled, after.disabled]).toEqual([true, false]);
    // (for the mouse: the keyboard has the arrows, and each tab comes into sight)
    expect([before.tabIndex, after.tabIndex]).toEqual([-1, -1]);
    const by = vi.fn();
    row.scrollBy = by;
    fireEvent.click(after);
    expect(by.mock.calls[0][0].left).toBeGreaterThan(156);
  });

  it("keeps the tab shown in sight when the window is made narrower", () => {
    const told: (() => void)[] = [];
    const still = window.ResizeObserver;
    window.ResizeObserver = class {
      constructor(callback: () => void) {
        told.push(callback);
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    } as unknown as typeof ResizeObserver;
    try {
      const { container } = drawn();
      const row = container.querySelector(".tabs-row")!;
      const at = (element: Element, left: number, right: number) => (element.getBoundingClientRect = () => ({ left, right }) as DOMRect);
      at(row, 0, 500);
      at(container.querySelector("[data-active]")!, 640, 796);
      expect(row.scrollLeft).toBe(0);
      act(() => told.forEach((callback) => callback()));
      expect(row.scrollLeft).toBe(296);
      // (the first tab: to the very beginning, its arrow leads nowhere any more)
      screen.getAllByRole("tab")[3].focus();
      fireEvent.keyDown(document.activeElement!, { key: "Home" });
      expect(row.scrollLeft).toBe(0);
    } finally {
      window.ResizeObserver = still;
    }
  });

  it("lets the percent go first when the room is short, and still says it under the pointer", () => {
    const { container, again } = drawn();
    const strip = container.querySelector(".tabs")!;
    // (the first tab is as wide as the test's window, 1,000 pixels)
    wide(strip, 2600, 2600);
    again({});
    expect(strip.hasAttribute("data-tight")).toBe(false);
    wide(strip, 2300, 2300);
    again({});
    expect(strip.hasAttribute("data-tight")).toBe(true);
    expect(said(".tabs[data-tight] .tab-progress").display).toBe("none");
    expect(screen.getAllByRole("tab")[1].title).toMatch(/^.+ · 40\s?%$/);
  });

  it("gives every book's tab one smallest width, whatever the window's", () => {
    expect(said(".tabs-row")["grid-auto-columns"]).toMatch(/^minmax\(156px,/);
    expect(rules.filter((rule) => rule.media && /\.tab\b/.test(rule.selector) && "min-width" in rule.decls)).toEqual([]);
  });

  it("in the window: the page under the book names the first tab, and the menu lights nothing while a book is shown", async () => {
    const backend = new Backend(madeUpBooks(24)).answer("reading_memory", () => ({ tabs: ["uuid-7"], active: null }));
    backend.install();
    backend.answer("book_file", () => new Promise(() => {}));
    const user = userEvent.setup();
    const { container } = render(<App />);
    const tabs = await screen.findByRole("tablist", { name: "Open books" });
    const first = () => within(tabs).getAllByRole("tab")[0].textContent;
    const lit = () => [...container.querySelectorAll("nav.sidebar .active .nav-name")].map((name) => name.textContent);
    expect(first()).toBe("Home");
    await user.click(within(container.querySelector<HTMLElement>("nav.sidebar")!).getByRole("button", { name: /^Series/ }));
    expect(first()).toBe("Series");
    expect(lit()).toEqual(["Series"]);
    await user.click(within(tabs).getByRole("tab", { name: /^Book 007/ }));
    expect(first()).toBe("Series");
    expect(lit()).toEqual([]);
    await user.click(within(tabs).getByRole("tab", { name: "Series" }));
    expect(lit()).toEqual(["Series"]);
  });
});

describe("a cover drawn without its picture", () => {
  it("begins its title at the top, on a set number of lines, and breaks a name without a space", () => {
    const [book] = madeUpBooks(1);
    const { container } = render(<BookCard src={null} book={{ ...book, title: "W".repeat(63) }} />);
    expect(container.querySelector(".cover-missing > span")?.textContent).toBe("W".repeat(63));
    expect(said(".cover-missing")["align-items"]).toBe("flex-start");
    expect(said(".cover-missing > span")).toMatchObject({ "-webkit-line-clamp": expect.stringMatching(/^\d$/), overflow: "hidden", "overflow-wrap": "anywhere" });
    // the same on a book's page and in its series' strip
    expect(said(".book-plain-title")).toMatchObject({ "-webkit-line-clamp": expect.stringMatching(/^\d$/), overflow: "hidden" });
    expect(said(".book-volume-plain > span")).toMatchObject({ "-webkit-line-clamp": expect.stringMatching(/^\d$/), overflow: "hidden" });
  });

  it("a title of one long word is cut with “…” under its cover, as a series' name on its card", () => {
    expect(said(".book-title")).toMatchObject({ "-webkit-line-clamp": "2", "overflow-wrap": "anywhere" });
    expect(said(".series-name")).toMatchObject({ "-webkit-line-clamp": "2", "overflow-wrap": "anywhere", overflow: "hidden" });
  });
});

describe("a volume's number", () => {
  it("is a name, not a quantity: no separator of thousands", async () => {
    expect([fmtIndex(3199), fmtIndex(1000.25)]).toEqual(["3199", "1000.25"]);
    await i18n.changeLanguage("fr");
    expect([fmtIndex(3199), fmtIndex(1000.25)]).toEqual(["3199", "1000,25"]);
  });

  it("comes after the name of an Arabic series, on the side the page is read towards", async () => {
    await i18n.changeLanguage("fr");
    // (the name set apart: the line keeps the way of "n°", not the name's)
    expect(seriesText(i18n.t, "حكايات البحيرة", 1)).toBe("\u200e\u2068حكايات البحيرة\u2069 n° 1");
    expect(seriesText(i18n.t, "Les Annales", 1)).toBe("Les Annales n° 1");
  });
});

describe("a table's cells, heads and edges", () => {
  beforeEach(() => localStorage.setItem("armarius.library.view", "table"));

  it("say the whole of what is cut under the pointer, and nothing of what is not", async () => {
    new Backend(madeUpBooks(6)).install();
    render(<App />);
    await screen.findAllByRole("row");
    await waitFor(() => expect(document.querySelector(".book-table-row .table-cell")?.textContent).toMatch(/^Book/));
    const [title, author] = document.querySelectorAll<HTMLElement>(".book-table-row .table-cell");
    Object.defineProperty(title, "scrollWidth", { configurable: true, value: 1400 });
    Object.defineProperty(author, "scrollWidth", { configurable: true, value: 1000 });
    fireEvent.mouseOver(title);
    fireEvent.mouseOver(author);
    expect(title.title).toBe(title.textContent);
    expect(author.title).toBe("");
    // (read whole since: its column was widened)
    Object.defineProperty(title, "scrollWidth", { configurable: true, value: 1000 });
    fireEvent.mouseOver(title);
    expect(title.title).toBe("");
  });

  it("every edge says its value before any was moved", async () => {
    new Backend(madeUpBooks(6)).install();
    render(<App />);
    await screen.findAllByRole("columnheader");
    const edges = document.querySelectorAll(".book-table [role=separator]");
    expect(edges.length).toBeGreaterThan(3);
    for (const edge of edges) {
      expect(Number(edge.getAttribute("aria-valuenow"))).toBeGreaterThan(0);
      expect(edge.getAttribute("aria-valuemax")).toBe("100");
    }
  });

  it("a row begins where its head does: no margin of a button's own", () => {
    expect(said(".book-table-row").padding).toBe("0");
    // (a number's head ends where the numbers do: its arrow is before it)
    expect(said(".book-table .book-table-head .table-number")["flex-direction"]).toBe("row-reverse");
  });
});

describe("a book's page", () => {
  const names = (count: number, word: string) => Array.from({ length: count }, (_, n) => `${word} ${String(n + 1).padStart(2, "0")}`);

  it("shows every author, each holding its comma", async () => {
    const books = madeUpBooks(3);
    books[1] = { ...books[1], authors: names(34, "Author") };
    await openBook("Book 002", books);
    const authors = page().querySelectorAll(".book-author");
    expect(authors).toHaveLength(34);
    expect(authors[0].textContent).toBe("Author 01,");
    expect(authors[33].textContent).toBe("Author 34");
    expect(page().querySelector(".book-authors")?.textContent).toBe(names(34, "Author").join(", "));
    expect(said(".book-author")["white-space"]).toBe("nowrap");
  });

  it("shows six tags, then how many others, which unfold and fold again", async () => {
    const books = madeUpBooks(3);
    books[1] = { ...books[1], tags: names(64, "Tag") };
    const { user } = await openBook("Book 002", books);
    const tags = () => [...page().querySelectorAll(".book-tags .book-tag:not(.book-tags-more)")].map((tag) => tag.textContent);
    expect(tags()).toEqual(names(6, "Tag"));
    const more = within(page()).getByRole("button", { name: "58 others" });
    expect(more.getAttribute("aria-expanded")).toBe("false");
    await user.click(more);
    expect(tags()).toEqual(names(64, "Tag"));
    // (the same button, where the keyboard still is)
    expect(document.activeElement).toBe(more);
    expect(more.textContent).toBe("Show less");
    await user.click(more);
    expect(tags()).toHaveLength(6);
  });

  it("shows six tags or fewer without a word more", async () => {
    const books = madeUpBooks(3);
    books[1] = { ...books[1], tags: names(6, "Tag") };
    await openBook("Book 002", books);
    expect(page().querySelectorAll(".book-tags li")).toHaveLength(6);
  });

  it("holds every volume of the series in one stop of Tab, at the one shown; the arrows go from one to the next", async () => {
    const books = madeUpBooks(151).map((book, n) => ({ ...book, series: "Long Street", seriesIndex: n + 1 }));
    const { user } = await openBook("Book 020", books);
    const strip = await screen.findByRole("region", { name: "Long Street" });
    await waitFor(() => expect(strip.querySelectorAll(".book-volume")).toHaveLength(151));
    const stops = () => [...strip.querySelectorAll<HTMLElement>(".book-volume-cover")].filter((cover) => cover.tabIndex === 0);
    expect(stops()).toHaveLength(1);
    expect(stops()[0].getAttribute("aria-current")).toBe("page");
    stops()[0].focus();
    await user.keyboard("{ArrowRight}");
    expect(stops()).toHaveLength(1);
    expect(document.activeElement).toBe(stops()[0]);
    await waitFor(() => expect(stops()[0].getAttribute("aria-label")).toBe("21. Book 021"));
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("heading", { level: 1, name: "Book 021" })).toBeTruthy();
  });
});
