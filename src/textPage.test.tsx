// @vitest-environment jsdom
// "In the text" (docs/TEXT.md, session TX2): the text's index turned on, stopped and removed, a
// search in every book answered and paged, a place opened in the reader, the Library's line.
// Drawn whole on the stand-in for Tauri, whose index is `madeUpText.ts`: what the words find in
// real books, their order and the reading of the files are the Rust side's (session TX1). The
// reading engine is stood in for too (jsdom lays no page out): what it was opened at is seen.
import "./testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { TextAnswer, TextQuestion } from "./textSearch";
import { asksField, worthAsking } from "./textSearch";

vi.mock("./vendor/foliate-js/view.js", () => ({
  makeBook: async () => ({ toc: [], dir: "ltr", sections: [] }),
}));

/** `<foliate-view>`, as `BookReader` uses it: where it goes is said, nothing is laid out. */
class FakeView extends HTMLElement {
  renderer = Object.assign(new EventTarget(), { setAttribute() {}, setStyles() {}, pages: 10, page: 1 });
  history = Object.assign(new EventTarget(), { canGoBack: false, back() {} });
  isFixedLayout = false;
  lastLocation: unknown = null;
  async open() {}
  private at(fraction: number) {
    this.lastLocation = { fraction };
    this.dispatchEvent(new CustomEvent("relocate", { detail: { fraction, cfi: `epubcfi(/6/${Math.round(fraction * 100)})`, tocItem: { label: "One", href: "one.xhtml" } } }));
  }
  async init({ lastLocation }: { lastLocation?: string | null }) {
    this.at(lastLocation ? 0.4 : 0);
  }
  async goToFraction(fraction: number) {
    this.at(fraction);
  }
  async goTo() {}
  async next() {}
  async prev() {}
  close() {}
}
if (!customElements.get("foliate-view")) customElements.define("foliate-view", FakeView);

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** The window on `count` books, all EPUBs; `ready`: their text's index made already. */
async function open({ count = 24, ready = false } = {}) {
  const backend = new Backend(madeUpBooks(count));
  if (ready) Object.assign(backend.text, { on: true, done: count });
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.install();
  const user = userEvent.setup();
  const { container } = render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user, container };
}
type Opened = Awaited<ReturnType<typeof open>>;

const menu = () => within(screen.getByRole("navigation"));
async function toText({ user }: Opened) {
  await user.click(menu().getByRole("button", { name: "In the text" }));
  await screen.findByRole("heading", { level: 1, name: "In the text" });
}
const box = () => screen.getByRole("searchbox", { name: "Words to find in the text of the books" });
const found = () => [...document.querySelectorAll<HTMLElement>(".text-book")];
const placesOf = (book: Element) => [...book.querySelectorAll<HTMLElement>(".text-place")];
const asked = (backend: Backend) => backend.asked("text_find").map((a) => (a as { question: TextQuestion }).question);
/** What the text was asked, the index's own state left out. */
const ofTheText = (backend: Backend) => backend.calls.filter((c) => ["text_find", "text_places"].includes(c.cmd));
/** The Rust side reads so many books more. */
const reads = (backend: Backend, more: number) => act(async () => void backend.text.read(backend.books, more));

describe("the words worth looking for", () => {
  it("are of three letters, or of one sign where words are written without spaces", () => {
    for (const query of ["sea", "a sea", '"the sea"', "海", "ночь", "sea -dragon"]) expect(worthAsking(query), query).toBe(true);
    for (const query of ["", "  ", "a", "of it", "-dragon", '""', "…!?"]) expect(worthAsking(query), query).toBe(false);
    expect(asksField("author:lark")).toBe(true);
    expect(asksField("lantern")).toBe(false);
  });
});

describe("the index of the text", () => {
  it("is off: the page says what it costs, and nothing is asked of the text", async () => {
    const at = await open();
    await toText(at);
    expect(await screen.findByRole("heading", { name: "The text of your books is not indexed yet" })).toBeTruthy();
    expect(screen.getByText(/^Books with text in this library: 24\. The index would take about .+ on this computer, and about .+ to create/)).toBeTruthy();
    expect(screen.queryByRole("searchbox", { name: /text of the books/ })).toBeNull();
    // words typed in the library's box ask nothing of the text either
    await at.user.click(menu().getByRole("button", { name: /^Library/ }));
    await at.user.type(screen.getByRole("searchbox"), "book");
    await screen.findByText(/^\d+ books for “book”/);
    await act(() => new Promise((over) => setTimeout(over, 600)));
    expect(ofTheText(at.backend)).toEqual([]);
    expect(at.backend.asked("set_text_index")).toEqual([]);
  });

  it("is turned on from the page, says how far it is, stops and goes on", async () => {
    const at = await open();
    await toText(at);
    await at.user.click(screen.getByRole("button", { name: "Create the index" }));
    await screen.findByText(/^Reading the books: 0 of 24/);
    expect(at.backend.asked("set_text_index")).toEqual([{ on: true }]);

    await reads(at.backend, 10);
    expect(screen.getByText(/^Reading the books: 10 of 24/)).toBeTruthy();
    // under way too, from any page
    await at.user.click(menu().getByRole("button", { name: /^Library/ }));
    expect(screen.getAllByRole("progressbar", { name: /Reading the text of the books/ })).toHaveLength(1);
    await toText(at);

    await at.user.click(within(screen.getByRole("main")).getByRole("button", { name: "Pause" }));
    await screen.findByText(/^Paused: 10 of 24 books read/);
    expect(at.backend.asked("text_index_pause")).toEqual([{ paused: true }]);
    await at.user.click(screen.getByRole("button", { name: "Resume" }));
    await screen.findByText(/^Reading the books: 10 of 24/);
    await reads(at.backend, 14);
    expect(screen.queryByText(/^Reading the books/)).toBeNull();
    expect(screen.getByText(/^Books in the index: 24\. It takes .+ on this computer\.$/)).toBeTruthy();
    expect(screen.queryByRole("progressbar", { name: /Reading the text of the books/ })).toBeNull();
  });

  it("that could not be turned on says why, and stays offered", async () => {
    const at = await open();
    at.backend.answer("set_text_index", () => {
      throw { code: "io", detail: "the disk is full" };
    });
    await toText(at);
    await at.user.click(screen.getByRole("button", { name: "Create the index" }));
    expect(await screen.findByText(/The index could not be created\./)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Create the index" }).hasAttribute("disabled")).toBe(false);
  });

  it("whose state cannot be read says so, and is asked again", async () => {
    const at = await open();
    at.backend.answer("text_index", () => {
      throw { code: "io", detail: "no such file" };
    });
    // (another reading of the state: the window asked it once as it opened)
    const { readTextIndex } = await import("./textSearch");
    await act(() => readTextIndex());
    await toText(at);
    expect((await screen.findByRole("alert")).textContent).toContain("The state of the text index could not be read.");
    const before = at.backend.asked("text_index").length;
    await at.user.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(at.backend.asked("text_index").length).toBe(before + 1));
  });

  it("is removed from Settings › My library, once confirmed", async () => {
    const at = await open({ ready: true });
    await at.user.click(menu().getByRole("button", { name: "Settings" }));
    await at.user.click(await screen.findByRole("button", { name: "My library" }));
    const line = (await screen.findByRole("heading", { name: "The index of the books’ text" })).closest("section")!;
    expect(line.textContent).toMatch(/Books in the index: 24\. It takes .+ on this computer/);
    await at.user.click(within(line).getByRole("button", { name: "Remove the index" }));
    expect(at.backend.asked("set_text_index")).toEqual([]);
    await at.user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove the index" }));
    await waitFor(() => expect(at.backend.asked("set_text_index")).toEqual([{ on: false }]));
    // offered again there
    expect(await screen.findByRole("button", { name: "Create the index" })).toBeTruthy();
  });
});

describe("a search in the text", () => {
  it("shows the books, their places and the words around them, 25 books at a time", async () => {
    const at = await open({ count: 60, ready: true });
    await toText(at);
    await at.user.type(box(), "la");
    expect(await screen.findByText("Type at least three letters.")).toBeTruthy();
    expect(asked(at.backend)).toEqual([]);
    await at.user.type(box(), "ntern");
    await screen.findByText(/^\d+ books contain “lantern” in their text$/);
    // (how often words being typed are asked is `SearchLine`'s: `finding.test.ts`)
    expect(asked(at.backend).slice(-1)).toEqual([{ query: "lantern", filters: {}, cursor: null }]);
    const total = Number(/^\d+/.exec(screen.getByText(/books contain “lantern”/).textContent!)![0]);
    expect(total).toBeGreaterThan(25);
    expect(found()).toHaveLength(25);
    const first = placesOf(found()[0])[0];
    expect(first.querySelector("mark")!.textContent).toBe("lantern");
    expect(first.textContent).toMatch(/^\d+\. .+\d+\s?%.*The lantern swung once over the black water/);
    // the books' lines came
    await waitFor(() => expect(within(found()[0]).getByRole("button", { name: /^Book \d{3}$/ })).toBeTruthy());

    await at.user.click(screen.getByRole("button", { name: "More books" }));
    await waitFor(() => expect(found()).toHaveLength(Math.min(50, total)));
    expect(asked(at.backend).slice(-1)[0].cursor).not.toBeNull();
    const titles = found().map((b) => b.querySelector("[data-book]")?.getAttribute("data-book"));
    expect(new Set(titles).size).toBe(titles.length);
  });

  it("says that no book holds the words", async () => {
    const at = await open({ ready: true });
    await toText(at);
    await at.user.type(box(), "zeppelin");
    expect(await screen.findByText("No book contains “zeppelin” in its text.")).toBeTruthy();
    expect(found()).toEqual([]);
  });

  it("shows every place of a book when asked", async () => {
    const at = await open({ count: 60, ready: true });
    await toText(at);
    await at.user.type(box(), "the");
    const more = (await screen.findAllByRole("button", { name: /^\d+ more places? in this book$/ }))[0];
    const book = more.closest(".text-book")!;
    const left = Number(/^\d+/.exec(more.textContent!)![0]);
    expect(placesOf(book)).toHaveLength(3);
    await at.user.click(more);
    await waitFor(() => expect(placesOf(book)).toHaveLength(3 + left));
    expect(at.backend.asked("text_places")).toMatchObject([{ query: "the" }]);
    // the keyboard goes on from the first place that came
    expect(document.activeElement).toBe(placesOf(book)[3]);
  });

  it("follows the library's filters", async () => {
    const at = await open({ ready: true });
    await at.user.click(menu().getByRole("button", { name: /^Tags/ }));
    await at.user.click(await screen.findByRole("button", { name: /^history/ }));
    await screen.findByRole("heading", { name: "Library" });
    await toText(at);
    await at.user.type(box(), "the");
    await waitFor(() => expect(found().length).toBeGreaterThan(0));
    expect(asked(at.backend).slice(-1)[0].filters).toMatchObject({ tags: ["history"] });
    expect(found().length).toBeLessThanOrEqual(6);
  });

  it("answers with the books already read, and is asked again once the index is whole", async () => {
    const at = await open();
    Object.assign(at.backend.text, { on: true, done: 4 });
    await reads(at.backend, 0);
    await toText(at);
    await at.user.type(box(), "the");
    await waitFor(() => expect(found()).toHaveLength(4));
    const before = asked(at.backend).length;
    await reads(at.backend, 10);
    // (a book read does not ask again: the answer would move under the eyes)
    expect(asked(at.backend)).toHaveLength(before);
    await reads(at.backend, 10);
    await waitFor(() => expect(found().length).toBeGreaterThan(4));
    expect(asked(at.backend)).toHaveLength(before + 1);
  });

  it("whose index is removed meanwhile offers it again, and shows no error", async () => {
    const at = await open({ ready: true });
    await toText(at);
    at.backend.text.on = false;
    await at.user.type(box(), "lantern");
    expect(await screen.findByRole("button", { name: "Create the index" })).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("drops an answer to words no longer wanted, and says one that fails", async () => {
    const at = await open({ ready: true });
    await toText(at);
    let late!: (answer: TextAnswer) => void;
    at.backend.answer("text_find", (args) => {
      const { query } = (args as { question: TextQuestion }).question;
      if (query === "lantern") return new Promise<TextAnswer>((give) => (late = give));
      throw { code: "io", detail: "torn" };
    });
    await at.user.type(box(), "lantern");
    await waitFor(() => expect(late).toBeTruthy());
    await at.user.clear(box());
    await act(async () => late({ books: [{ id: 1, places: [], more: 0 }], total: 1, next: null, corrected: [] }));
    expect(found()).toEqual([]);
    expect(screen.getByText(/^Every word must appear\./)).toBeTruthy();
    await at.user.type(box(), "ledger");
    expect((await screen.findByRole("alert")).textContent).toContain("The search in the text failed.");
  });
});

describe("a place found", () => {
  const savedAt = (backend: Backend) => backend.asked("reading_save_place") as { book: string; place: { format: string; fraction: number } }[];
  const percent = (container: HTMLElement) => container.querySelector(".reading-layer:not([data-away]) .reading-percent")?.textContent;

  it("opens the reader at its part, and at another one when the book is open already", async () => {
    const at = await open({ count: 60, ready: true });
    await toText(at);
    await at.user.type(box(), "the");
    await waitFor(() => expect(found()[0]?.querySelector("[data-book]")).toBeTruthy());
    const id = found()[0].querySelector("[data-book]")!.getAttribute("data-book");
    const shares = placesOf(found()[0]).map((p) => p.querySelector(".text-place-where .muted")!.textContent!);
    const plain = (share: string) => share.replace(/\s/g, "");
    await at.user.click(placesOf(found()[0])[1]);
    await waitFor(() => expect(plain(percent(at.container) ?? "")).toBe(plain(shares[1])));
    expect(savedAt(at.backend)[0]).toMatchObject({ book: `uuid-${id}`, place: { format: "EPUB" } });

    // back to what was found: still there, nothing asked again
    const before = asked(at.backend).length;
    await at.user.click(within(screen.getByRole("tablist", { name: "Open books" })).getByRole("tab", { name: "Library" }));
    await waitFor(() => expect(found().length).toBeGreaterThan(0));
    expect(asked(at.backend)).toHaveLength(before);
    await at.user.click(placesOf(found()[0])[2]);
    await waitFor(() => expect(plain(percent(at.container) ?? "")).toBe(plain(shares[2])));
    expect(at.container.querySelectorAll(".reading-layer")).toHaveLength(1);
  });

  it("of a book in no format the reader shows is read there, not opened", async () => {
    const at = await open({ ready: true });
    at.backend.books = at.backend.books.map((book) => ({ ...book, formats: ["DOCX"] }));
    await act(() => at.backend.emit("library-changed", { whole: true, books: [], gone: [] }));
    await toText(at);
    await at.user.type(box(), "the");
    await waitFor(() => expect(found()[0]?.querySelector("[data-book]")).toBeTruthy());
    expect(placesOf(found()[0])[0].tagName).toBe("DIV");
  });
});

describe("the ways there", () => {
  it("the Library's line, once the index is ready: the same words, in the text", async () => {
    const at = await open({ ready: true });
    await at.user.type(screen.getByRole("searchbox"), "lantern");
    const line = await screen.findByRole("button", { name: /^Also in the text of \d+ books?$/ });
    const total = /\d+/.exec(line.textContent!)![0];
    await at.user.click(line);
    await screen.findByRole("heading", { level: 1, name: "In the text" });
    expect((box() as HTMLInputElement).value).toBe("lantern");
    expect(await screen.findByText(new RegExp(`^${total} books? contains? “lantern”`))).toBeTruthy();
  });

  it("the Library's line is not there while the index is being made, nor for a field", async () => {
    const at = await open();
    Object.assign(at.backend.text, { on: true, done: 4 });
    await reads(at.backend, 0);
    await at.user.type(screen.getByRole("searchbox"), "lantern");
    await act(() => new Promise((over) => setTimeout(over, 700)));
    expect(ofTheText(at.backend)).toEqual([]);
    await reads(at.backend, 20);
    expect(await screen.findByRole("button", { name: /^Also in the text of/ })).toBeTruthy();
    await at.user.clear(screen.getByRole("searchbox"));
    const before = asked(at.backend).length;
    await at.user.type(screen.getByRole("searchbox"), "author:lark");
    await act(() => new Promise((over) => setTimeout(over, 700)));
    expect(asked(at.backend)).toHaveLength(before);
    expect(screen.queryByRole("button", { name: /^Also in the text of/ })).toBeNull();
  });

  it("Ctrl+Shift+F, its box ready to be typed in, and the palette", async () => {
    const at = await open({ ready: true });
    await at.user.keyboard("{Control>}{Shift>}F{/Shift}{/Control}");
    await screen.findByRole("heading", { level: 1, name: "In the text" });
    await waitFor(() => expect(document.activeElement).toBe(box()));
    await at.user.click(menu().getByRole("button", { name: /^Library/ }));
    await at.user.keyboard("{Control>}k{/Control}");
    await at.user.click(await screen.findByRole("option", { name: /In the text/ }));
    expect(await screen.findByRole("heading", { level: 1, name: "In the text" })).toBeTruthy();
  });

  it("the library's own box, typed in from there, leads back to the Library", async () => {
    const at = await open({ ready: true });
    await toText(at);
    await at.user.type(document.querySelector<HTMLInputElement>("input[type=search]:not(#text-box)")!, "book");
    expect(await screen.findByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
  });
});
