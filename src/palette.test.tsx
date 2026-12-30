// @vitest-environment jsdom
// The palette's actions and the list of the shortcuts (lot G of docs/DESIGN-AUDIT.md), from
// `<App />` with only Tauri stood in for, by the keyboard alone: what is done to the book whose page
// is open, to the books chosen, to the one the keyboard is on; the themes; "?" from anywhere.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { forgetPlugged } from "./plugged";
import { forgetAll } from "./messages";
import type { ReaderDevice } from "./types";

beforeEach(() => {
  localStorage.clear();
  forgetPlugged();
  forgetAll();
});
afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

type User = ReturnType<typeof userEvent.setup>;

async function open(backend = new Backend(madeUpBooks(12))) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user };
}

const card = (id: number) => document.querySelector<HTMLElement>(`main.content [data-book="${id}"]`)!;
/** The keyboard on a book of the wall. */
async function on(id: number) {
  await waitFor(() => expect(card(id)).toBeTruthy());
  await act(async () => card(id).focus());
}

/** The palette opened, and words typed in it. */
async function palette(user: User, words = "") {
  await user.keyboard("{Control>}k{/Control}");
  const box = await screen.findByRole("dialog", { name: "Pages and actions" });
  if (words) await user.keyboard(words);
  return box;
}
const names = (box: HTMLElement) =>
  within(box)
    .queryAllByRole("option")
    .map((o) => o.querySelector("span")!.textContent);
const option = (box: HTMLElement, name: string) => within(box).findByRole("option", { name: new RegExp(`^${name}`) });

const KOBO = { root: "K:/", name: "Kobo Clara", kind: "Kobo", key: "kobo:1", profile: "kobo" } as unknown as ReaderDevice;

describe("the palette: what is done to a book", () => {
  it("the book the keyboard is on: named beside each action, marked as read by Enter", async () => {
    const { backend, user } = await open();
    await on(2);
    const box = await palette(user, "mark as read");
    expect((await option(box, "Mark as read")).textContent).toContain("Book 002");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("books_to_each")).toEqual([{ books: [{ id: 2, uuid: "uuid-2" }], what: "read" }]));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("“conv” offers the formats, and converts the books chosen", async () => {
    const { backend, user } = await open();
    await on(2);
    await user.keyboard(" ");
    await on(3);
    await user.keyboard(" ");
    const box = await palette(user, "conv");
    await waitFor(() => expect(names(box)).toEqual(["Convert to EPUB", "Convert to KEPUB", "Convert to AZW3"]));
    expect((await option(box, "Convert to KEPUB")).textContent).toContain("2 books");
    // (they all have an EPUB: said, and not done)
    expect((await option(box, "Convert to EPUB")).getAttribute("aria-disabled")).toBe("true");
    // (the first that can be done is the one chosen)
    const chosen = within(box).getByRole("option", { selected: true });
    expect(chosen.textContent).toContain("KEPUB");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("convert_books")).toHaveLength(1));
    expect(backend.asked("convert_books")[0]).toMatchObject({ to: "KEPUB" });
    expect((backend.asked("convert_books")[0].books as { id: number }[]).map((b) => b.id).sort()).toEqual([2, 3]);
  });

  it("with no book open nor chosen: the actions are named, off, with what to do first", async () => {
    const { backend, user } = await open();
    await act(async () => (document.activeElement as HTMLElement | null)?.blur());
    // (not in the list before a word is typed)
    const box = await palette(user);
    expect(names(box)).not.toContain("Convert to EPUB");
    await user.keyboard("conv");
    const convert = await option(box, "Convert to EPUB");
    expect(convert.getAttribute("aria-disabled")).toBe("true");
    expect(convert.textContent).toContain("Open or select a book first");
    await user.keyboard("{Enter}");
    await user.click(convert);
    expect(screen.getByRole("dialog", { name: "Pages and actions" })).toBeTruthy();
    expect(backend.asked("convert_books")).toHaveLength(0);
  });

  it("the book whose page is open: its own buttons, and the page shows what changed", async () => {
    const { backend, user } = await open();
    await on(2);
    await user.keyboard("{Enter}");
    const page = await waitFor(() => {
      const layer = document.querySelector<HTMLElement>(".book-layer")!;
      expect(within(layer).getByRole("button", { name: "Mark as read" })).toBeTruthy();
      return layer;
    });
    await palette(user, "mark as read");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("book_set_read")).toEqual([{ id: 2, read: true, on: null }]));
    expect(await within(page).findByRole("button", { name: "Mark as unread" })).toBeTruthy();
    // "Edit": the page's form, its title ready to be typed in
    await palette(user, "edit");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(document.activeElement).toBe(page.querySelector(".book-form input")));
    // (a card being typed in: nothing else is done to it from the palette)
    const box = await palette(user, "mark as");
    expect(names(box)).toEqual([]);
  });

  it("sends to the e-reader plugged in, by the way of its button", async () => {
    const backend = new Backend(madeUpBooks(12));
    backend.plugged = [KOBO];
    const { user } = await open(backend);
    await on(2);
    const box = await palette(user, "send");
    expect((await option(box, "Send to Kobo Clara")).textContent).toContain("Book 002");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(backend.asked("device_send")).toHaveLength(1));
    expect(backend.asked("device_send")[0]).toMatchObject({ root: "K:/", books: [2] });
  });

  it("removes only once the same question was answered, and comes last", async () => {
    const { backend, user } = await open();
    await on(2);
    const box = await palette(user);
    await option(box, "Remove from the library");
    expect(names(box).slice(-1)[0]).toBe("Remove from the library…");
    await user.keyboard("remove from");
    await user.keyboard("{Enter}");
    const question = await screen.findByRole("dialog", { name: /Book 002/ });
    expect(backend.asked("books_to_each")).toHaveLength(0);
    await user.click(within(question).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.asked("books_to_each")).toHaveLength(0);
  });
});

describe("the palette: never another book than the one pointed at", () => {
  it("from a book of the e-reader, whose number is its place there: nothing is offered for the library's", async () => {
    const backend = new Backend(madeUpBooks(12));
    backend.plugged = [
      { ...KOBO, transport: "disk", recognised: "auto", formats: ["EPUB"], booksFolder: "", firmware: null, freeBytes: 1e10, totalBytes: 3e10, onDevice: [] } as unknown as ReaderDevice,
    ];
    const file = (n: number) => ({
      path: `Zoe Quill/Stranger ${n}.epub`,
      title: `Stranger ${n}`,
      authors: ["Zoe Quill"],
      book: null,
      source: "other",
      read: null,
      outdated: [],
      series: null,
      seriesIndex: null,
      format: "EPUB",
      size: 1e6,
    });
    backend.answer("device_shelf", () => ({ books: [file(1), file(2), file(3)], markedRead: [], latestFirmware: null, marked: [], writable: true }));
    const { user } = await open(backend);
    await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: "E-reader" }));
    const row = await waitFor(() => {
      const found = [...document.querySelectorAll<HTMLElement>(".reader-books [data-book]")].find((r) => r.textContent!.includes("Stranger 2"));
      expect(found).toBeTruthy();
      return found!;
    });
    await act(async () => row.focus());
    const box = await palette(user, "mark as read");
    // (named, off, as with no book at all)
    expect((await option(box, "Mark as read")).getAttribute("aria-disabled")).toBe("true");
    expect(box.textContent).not.toContain("Book 0");
    await user.keyboard("{Enter}");
    expect(backend.asked("books_to_each")).toHaveLength(0);
  });
});

describe("the palette: the themes", () => {
  it("each by its name, the one worn ticked, worn at once", async () => {
    const { user } = await open();
    const box = await palette(user, "theme");
    expect(names(box)).toEqual(expect.arrayContaining(["Look › Light theme", "Look › Neon City"]));
    await user.keyboard("{Escape}");
    const again = await palette(user, "neon");
    expect(names(again)).toEqual(["Look › Neon City"]);
    await user.keyboard("{Enter}");
    expect(localStorage.getItem("armarius.theme")).toBe("neon");
    const ticked = await palette(user, "neon");
    expect((await option(ticked, "Look › Neon City")).textContent).toContain("✓");
  });
});

describe("the list of the shortcuts", () => {
  const list = () => screen.findByRole("dialog", { name: "Keyboard shortcuts" });

  it("“?” shows it, says its own key, and gives the keyboard back", async () => {
    const { user } = await open();
    await on(2);
    await user.keyboard("?");
    const dialog = await list();
    expect(dialog.contains(document.activeElement)).toBe(true);
    const line = within(dialog).getByText("Show this list").closest("div")!;
    expect(line.querySelector("kbd")!.textContent).toBe("?");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(card(2)));
    // the key that opened it closes it too
    await user.keyboard("?");
    await list();
    await user.keyboard("?");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("“?” is a letter where one types", async () => {
    const { user } = await open();
    const box = screen.getByRole<HTMLInputElement>("searchbox", { name: "Search" });
    await act(async () => box.focus());
    await user.keyboard("why?");
    expect(box.value).toBe("why?");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("is an entry of the palette, with its key", async () => {
    const { user } = await open();
    const box = await palette(user, "shortcuts");
    expect((await option(box, "Keyboard shortcuts")).querySelector("kbd")!.textContent).toBe("?");
    await user.keyboard("{Enter}");
    expect(await list()).toBeTruthy();
    expect(screen.getByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
  });
});
