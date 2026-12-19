// @vitest-environment jsdom
// Several books chosen at once (session N4 of the audit, the maintainer's point 10 on 0.8.0): on
// the E-reader page Shift and a click ticks every line from the last one clicked, in the order
// shown, passing over the lines the reader cannot take; a run whose line clicked was ticked is
// taken out; Shift and the arrows, Shift and Space do the same; a click with Shift selects no text.
// The same beside an author's books, and in the list of books to organize. Drawn whole on the
// stand-in for Tauri (`testing/backend.ts`): no real e-reader is sent anything here.
import "./testing/window";
import { stylesheet } from "./testing/stylesheet";
import { afterEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { ReaderDevice } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const KOBO: ReaderDevice = {
  root: "E:\\",
  transport: "disk",
  key: "kobo-1",
  name: "Kobo Libra 2",
  profile: "kobo",
  recognised: "auto",
  formats: ["KEPUB", "EPUB", "PDF"],
  booksFolder: "",
  firmware: null,
  freeBytes: 1e10,
  totalBytes: 3e10,
  onDevice: [],
};

/** Books 001 to 040; those named in `djvu` have only a format the reader cannot take. */
function library(djvu: number[] = []) {
  const backend = new Backend(madeUpBooks(40).map((b) => (djvu.includes(b.id) ? { ...b, formats: ["DJVU"] } : b)));
  backend.plugged = [KOBO];
  backend.answer("device_shelf", () => ({ books: [], markedRead: [], latestFirmware: null, marked: [] }));
  return backend;
}

const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });

/** The window on the E-reader page, its list in the order of titles. */
async function openReader(backend = library()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(menuColumn()).getByRole("button", { name: "E-reader" }));
  await user.click(await screen.findByRole("button", { name: "Title" }));
  await waitFor(() => expect(boxes()).toHaveLength(40));
  await waitFor(() => expect(boxes()[0].getAttribute("aria-label") ?? labelOf(boxes()[0])).toMatch(/Book 001/));
  return { backend, user };
}

/** The boxes of the list, in the order shown. */
const boxes = () => [...document.querySelectorAll<HTMLInputElement>(".reader-list input[type=checkbox]")];
const labelOf = (box: HTMLInputElement) => box.closest("label")!.textContent ?? "";
/** The box of line `n` (1 is the first). */
const line = (n: number) => boxes()[n - 1];
/** The numbers of the lines ticked. */
const ticked = () => boxes().flatMap((b, i) => (b.checked ? [i + 1] : []));
const span = (a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => a + i);
const sendButton = () => screen.getByRole("button", { name: /^Send \d+ books?$/ });

async function shiftClick(user: ReturnType<typeof userEvent.setup>, target: HTMLElement) {
  await user.keyboard("{Shift>}");
  await user.click(target);
  await user.keyboard("{/Shift}");
}

describe("the books to send to the e-reader", () => {
  it("Shift and a click ticks a run of twenty lines; the button says how many", async () => {
    const { user } = await openReader();
    await user.click(line(3));
    expect(sendButton().textContent).toBe("Send 1 book");
    await shiftClick(user, line(22));
    expect(ticked()).toEqual(span(3, 22));
    expect(sendButton().textContent).toBe("Send 20 books");
    // the run redrawn from the same line: shorter
    await shiftClick(user, line(12));
    expect(ticked()).toEqual(span(3, 12));
    expect(sendButton().textContent).toBe("Send 10 books");
  });

  it("passes over the lines the reader cannot take", async () => {
    const { user } = await openReader(library([5, 6, 17]));
    expect([line(5).disabled, line(6).disabled, line(17).disabled, line(4).disabled]).toEqual([true, true, true, false]);
    await user.click(line(1));
    await shiftClick(user, line(20));
    expect(ticked()).toEqual(span(1, 20).filter((n) => ![5, 6, 17].includes(n)));
    expect(sendButton().textContent).toBe("Send 17 books");
  });

  it("runs upwards, from the last line clicked", async () => {
    const { user } = await openReader();
    await user.click(line(30));
    await shiftClick(user, line(11));
    expect(ticked()).toEqual(span(11, 30));
    expect(sendButton().textContent).toBe("Send 20 books");
  });

  it("takes the whole run out when the line clicked was ticked", async () => {
    const { user } = await openReader();
    await user.click(line(1));
    await shiftClick(user, line(20));
    // one line taken out alone, then with Shift a ticked line further down: the run goes
    await user.click(line(5));
    expect(sendButton().textContent).toBe("Send 19 books");
    await shiftClick(user, line(15));
    expect(ticked()).toEqual([...span(1, 4), ...span(16, 20)]);
    expect(sendButton().textContent).toBe("Send 9 books");
  });

  it("selects no text of the page with Shift and a click", () => {
    // (jsdom draws no stylesheet: the rule itself is read)
    const css = stylesheet();
    const row = css.match(/^\.reader-row \{([^}]*)\}/m)?.[1] ?? "";
    expect(row).toMatch(/user-select: none;/);
  });

  it("with the keyboard: Shift and the arrows, Shift and Space", async () => {
    const { user } = await openReader();
    line(2).focus();
    await user.keyboard("{Shift>}{ArrowDown}{ArrowDown}{ArrowDown}{/Shift}");
    expect(document.activeElement).toBe(line(5));
    expect(ticked()).toEqual(span(2, 5));
    await user.keyboard("{Shift>}{ArrowUp}{/Shift}");
    expect(ticked()).toEqual(span(2, 4));
    // an arrow alone moves without ticking; Space ticks the line alone
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(document.activeElement).toBe(line(8));
    await user.keyboard(" ");
    expect(ticked()).toEqual([...span(2, 4), 8]);
    // then Shift and Space further down: the run from there
    await user.keyboard("{ArrowDown}{ArrowDown}{Shift>} {/Shift}");
    expect(ticked()).toEqual([...span(2, 4), ...span(8, 10)]);
    expect(sendButton().textContent).toBe("Send 6 books");
  });

  it("sends the run chosen", async () => {
    const { backend, user } = await openReader();
    await user.click(line(1));
    await shiftClick(user, line(3));
    await user.click(sendButton());
    await waitFor(() => expect(backend.asked("device_send")).toHaveLength(1));
    const titles = (backend.asked("device_send")[0].books as number[]).map((id) => backend.books.find((b) => b.id === id)!.title).sort();
    expect(titles).toEqual(["Book 001", "Book 002", "Book 003"]);
  });
});

describe("an author's books, side by side", () => {
  it("Shift and a click on the covers ticks the run, backwards too, and takes it out", async () => {
    const { user } = await openReader();
    await user.type(screen.getByPlaceholderText("An author or a series…"), "Ada Lark");
    await screen.findByRole("heading", { name: "Library and e-reader, side by side" });
    // Ada Lark wrote one book in four: Book 001, 005, 009…, ten in all
    const tiles = () =>
      screen
        .getAllByRole("button", { pressed: false })
        .concat(screen.queryAllByRole("button", { pressed: true }))
        .filter((b) => b.classList.contains("compare-ghost"));
    await waitFor(() => expect(tiles()).toHaveLength(10));
    const tile = (title: string) => tiles().find((b) => b.title === title)!;
    const chosen = () =>
      tiles()
        .filter((b) => b.getAttribute("aria-pressed") === "true")
        .map((b) => b.title)
        .sort();
    // (in the author's reading order: the covers' order on the page)
    const shown = tiles()
      .sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1))
      .map((b) => b.title);
    const between = (a: number, b: number) => shown.slice(a, b + 1).sort();
    // a cover pressed with Shift selects no text
    expect(fireEvent.mouseDown(tile(shown[0]), { shiftKey: true })).toBe(false);
    expect(fireEvent.mouseDown(tile(shown[0]))).toBe(true);
    await user.click(tile(shown[8]));
    await shiftClick(user, tile(shown[2]));
    expect(chosen()).toEqual(between(2, 8));
    expect(sendButton().textContent).toBe("Send 7 books");
    // one taken out alone, then with Shift a ticked cover: the run between them goes
    await user.click(tile(shown[3]));
    await shiftClick(user, tile(shown[6]));
    expect(chosen()).toEqual([shown[2], shown[7], shown[8]].sort());
    expect(sendButton().textContent).toBe("Send 3 books");
  });
});

describe("the books to organize", () => {
  it("Shift and a click ticks the run of rows", async () => {
    const backend = new Backend(madeUpBooks(40));
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    await user.click(within(menuColumn()).getByRole("button", { name: /^To organize/ }));
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    await screen.findByRole("heading", { name: "Books to organize" });
    await waitFor(() => expect(boxes().length).toBeGreaterThanOrEqual(25));
    // (the next fifty never organized come ticked: here the forty of the library)
    await waitFor(() => expect(ticked()).toHaveLength(40));
    await user.click(screen.getByRole("button", { name: "Untick all" }));
    await user.click(line(4));
    await shiftClick(user, line(23));
    expect(ticked()).toEqual(span(4, 23));
    expect(screen.getByRole("button", { name: "Search the sources for 20 books" })).toHaveProperty("disabled", false);
  });
});
