// @vitest-environment jsdom
// The first minute (session 52 of the audit), seen as on a computer that never had Armarius: from
// the first start to the wall in two or three clicks, then the theme, for a calibre library, a
// folder of loose files and an empty folder; one thing at a time (lot G of docs/DESIGN-AUDIT.md); and the empty pages, each a sentence and the button that begins it.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import i18n from "i18next";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { Book, LibraryFound } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const REPORT = { kept: 0, moved: 0, missingFiles: [], failed: [], duplicates: [], cancelled: false, seconds: 4 };

/**
 * A window with no library yet, on a computer where `proposed` are the folders found; the folder
 * chosen holds `found`, and is taken in as the Rust side does: the library sent first, then its
 * books, then the report.
 */
function firstStart(found: Omit<LibraryFound, "files" | "bytes" | "toMove">, books: Book[], proposed: unknown[] = []) {
  const backend = new Backend([]);
  let library = false;
  backend.answer("get_library", () => (library ? backend.view() : null));
  backend.answer("library_proposed", () => proposed);
  backend.answer("plugin:dialog|open", () => found.target);
  backend.answer("library_inspect", () => ({ files: found.books, bytes: 1e6, toMove: 0, ...found }));
  backend.answer("library_adopt", async () => {
    library = true;
    await backend.emit("library-adopt-view", { ...backend.view(), takingIn: true });
    backend.books.push(...books);
    await backend.emit("library-changed", { whole: false, books, gone: [] });
    return { kind: found.kind, books: books.length, view: backend.view(), ...REPORT };
  });
  backend.install();
  const user = userEvent.setup();
  // every click counted, from the first start
  let clicks = 0;
  const click = async (element: Element) => {
    clicks++;
    await user.click(element);
  };
  render(<App />);
  return { backend, user, click, clicks: () => clicks };
}

/** The wall shown, with the library's head. */
async function onTheWall() {
  expect(await screen.findByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
}

/** The third question, at the head of the wall: a theme chosen, shown at once (the three of Settings › Look, session 57b). */
/** The library is said ready, once: closed, the theme is asked in its place. */
async function closeReady(click: (e: Element) => Promise<void>, books: number) {
  const said = await screen.findByText(new RegExp(`^Your library is ready: ${books} books`));
  expect(screen.queryByRole("region", { name: "Which theme?" })).toBeNull();
  await click(within(said.closest(".banner") as HTMLElement).getByRole("button", { name: "Close" }));
}

async function chooseTheme(click: (e: Element) => Promise<void>) {
  const question = await screen.findByRole("region", { name: "Which theme?" });
  expect(
    within(question)
      .getAllByRole("radio")
      .map((r) => r.textContent),
  ).toEqual(["Light theme", "Dark theme", "Terminal theme", "Light terminal theme", "Neon City", "The Grid", "Omarchy", "Grimoire", "Follow the system"]);
  await click(within(question).getByRole("radio", { name: "Terminal theme" }));
  expect(within(question).getByRole("radio", { name: "Terminal theme" }).getAttribute("aria-checked")).toBe("true");
  expect(localStorage.getItem("armarius.theme")).toBe("terminal");
}

describe("the first minute: from the first start to the wall in three clicks", () => {
  it("a calibre library, proposed first among the folders found", async () => {
    const books = madeUpBooks(6);
    const { backend, click, clicks } = firstStart({ target: "C:/Users/Reader/Calibre Library", kind: "calibre", books: 6 }, books, [
      { target: "C:/Users/Reader/Calibre Library", kind: "calibre", books: 6 },
      { target: "C:/Users/Reader/Documents/eBooks", kind: "books", books: null },
    ]);
    const proposed = await screen.findByRole("list", { name: "Found on this computer" });
    const folders = within(proposed).getAllByRole("button");
    expect(folders.map((f) => f.textContent)).toEqual(["Calibre Librarycalibre library · 6 booksC:/Users/Reader/Calibre Library", "eBooksBook filesC:/Users/Reader/Documents/eBooks"]);
    // (the system's dialog is still there, quieter)
    expect(screen.getByRole("button", { name: "Choose another folder…" }).className).toBe("secondary");

    // 1. the folder: what Armarius found, and what it will do
    await click(folders[0]);
    expect(await screen.findByText("This is a library kept by another program: 6 books.")).toBeTruthy();
    expect(folders[0].getAttribute("aria-pressed")).toBe("true");
    expect(backend.asked("library_inspect")).toEqual([{ target: "C:/Users/Reader/Calibre Library" }]);
    // 2. taken in: the wall, its books coming
    await click(screen.getByRole("button", { name: "Use this folder" }));
    await onTheWall();
    await waitFor(() => expect(screen.getAllByRole("button", { name: /^(Read)?Book 00\d/ })).toHaveLength(6));
    expect(clicks()).toBe(2);
    // 3. what was taken in, read and closed; then the theme, in its place
    await closeReady(click, 6);
    await chooseTheme(click);
    expect(clicks()).toBe(4);
    expect(backend.asked("plugin:dialog|open")).toHaveLength(0);
    // the question can be closed: Settings › Look has the same looks
    await userEvent.click(within(screen.getByRole("region", { name: "Which theme?" })).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("region", { name: "Which theme?" })).toBeNull();
  });

  it("a folder of loose files, chosen in the system's dialog", async () => {
    const { backend, click, clicks } = firstStart({ target: "D:/Downloads/books", kind: "books", books: 4 }, madeUpBooks(4));
    // nothing proposed: the folder is chosen in the system's dialog, the page's one main button
    const choose = await screen.findByRole("button", { name: "Choose the folder…" });
    expect(choose.className).toBe("primary");
    expect(screen.queryByRole("list", { name: "Found on this computer" })).toBeNull();
    await click(choose);
    expect(await screen.findByText("4 books found in this folder.")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Use this folder" }));
    await onTheWall();
    await closeReady(click, 4);
    await chooseTheme(click);
    expect(clicks()).toBe(4);
    expect(backend.asked("library_adopt")).toEqual([{ target: "D:/Downloads/books", columns: [] }]);
  });

  it("an empty folder: the wall says what comes there, with its one button", async () => {
    const { backend, click, clicks } = firstStart({ target: "D:/My library", kind: "empty", books: 0 }, []);
    await click(await screen.findByRole("button", { name: "Choose the folder…" }));
    expect(await screen.findByText("This folder is empty: a new library starts here.")).toBeTruthy();
    await click(screen.getByRole("button", { name: "Use this folder" }));
    await onTheWall();
    await chooseTheme(click);
    expect(clicks()).toBe(3);
    expect(await screen.findByText("Your books will appear here: add them, or drop files or folders onto this window.")).toBeTruthy();
    // one "Add books…" on the page, under the sentence
    const add = screen.getAllByRole("button", { name: "Add books…" });
    expect(add).toHaveLength(1);
    expect(add[0].closest(".beginning")).toBeTruthy();
    expect(backend.asked("library_adopt")).toHaveLength(1);
  });
});

describe("one thing at a time (lot G of docs/DESIGN-AUDIT.md)", () => {
  const CALIBRE = { target: "C:/Users/Reader/Calibre Library", kind: "calibre", books: 6 } as const;
  const READY = /^Your library is ready: 6 books/;

  it("the library is said ready once, then the theme is asked", async () => {
    const { user } = firstStart(CALIBRE, madeUpBooks(6));
    await user.click(await screen.findByRole("button", { name: "Choose the folder…" }));
    await user.click(await screen.findByRole("button", { name: "Use this folder" }));
    await onTheWall();
    const said = await screen.findAllByText(READY);
    expect(said).toHaveLength(1);
    // (kept in the list of messages, not shown a second time over the page)
    expect(document.querySelector(".toast")).toBeNull();
    expect(screen.queryByRole("region", { name: "Which theme?" })).toBeNull();
    await user.click(within(said[0].closest(".banner") as HTMLElement).getByRole("button", { name: "Close" }));
    const question = await screen.findByRole("region", { name: "Which theme?" });
    expect(screen.queryByText(READY)).toBeNull();
    // the keyboard goes with it
    await waitFor(() => expect(question.contains(document.activeElement)).toBe(true));
  });

  it("while the books come, neither is on the wall", async () => {
    const { backend, user } = firstStart(CALIBRE, madeUpBooks(6));
    let end = () => {};
    backend.answer("library_adopt", async () => {
      backend.answer("get_library", () => backend.view());
      await backend.emit("library-adopt-view", { ...backend.view(), takingIn: true });
      await new Promise<void>((done) => (end = done));
      return { kind: "calibre", books: 6, view: backend.view(), ...REPORT };
    });
    await user.click(await screen.findByRole("button", { name: "Choose the folder…" }));
    await user.click(await screen.findByRole("button", { name: "Use this folder" }));
    await onTheWall();
    expect(screen.queryByRole("region", { name: "Which theme?" })).toBeNull();
    await act(async () => end());
    expect(await screen.findByText(READY)).toBeTruthy();
  });

  it("the welcome is one sentence and the folders; the menu waits for the folder", async () => {
    const { user } = firstStart({ target: "D:/My library", kind: "empty", books: 0 }, []);
    await screen.findByRole("button", { name: "Choose the folder…" });
    const welcome = document.querySelector<HTMLElement>(".welcome")!;
    expect([...welcome.querySelectorAll("p")].map((p) => p.textContent)).toEqual([
      "Armarius finds every book in it and keeps its own small files there. Nothing is copied, nothing is deleted.",
      "No books yet? Choose an empty folder: your library starts there.",
    ]);
    const menu = screen.getByRole("navigation", { name: "Main navigation" });
    const live = within(menu)
      .getAllByRole<HTMLButtonElement>("button")
      .filter((b) => !b.disabled && b.closest(".nav"));
    expect(live.map((b) => b.textContent)).toEqual([]);
    expect(within(menu).getByRole<HTMLButtonElement>("button", { name: "Settings" }).disabled).toBe(false);
    // where the folder should be is said when it is a choice: for a library that begins
    await user.click(screen.getByRole("button", { name: "Choose the folder…" }));
    expect(await screen.findByText(/^Tip: choose a folder that is backed up online/)).toBeTruthy();
  });
});

describe("the empty pages say what comes there, with the one button that begins it", () => {
  /** The window open on a library of these books. */
  async function opened(books: Book[]) {
    const backend = new Backend(books);
    backend.answer("devices", () => []);
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Library" });
    const go = async (name: string) => {
      await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: new RegExp(`^${name}\\b`) }));
    };
    return { backend, user, go };
  }

  it("in an empty library: series, authors and tags lead to adding books; shelves to the box that makes one", async () => {
    const { backend, user, go } = await opened([]);
    for (const [page, said] of [
      ["Series", "Your series will appear here: organizing your books finds the series each one belongs to."],
      ["Authors", "The authors of your books will appear here, each with their books."],
      ["Tags", "Your tags will appear here: organizing your books proposes some, and you can add your own."],
    ]) {
      await go(page);
      const sentence = await screen.findByText(said);
      expect(within(sentence.closest(".beginning") as HTMLElement).getByRole("button", { name: "Add books…" })).toBeTruthy();
    }
    await user.click(screen.getByRole("button", { name: "Add books…" }));
    await waitFor(() => expect(backend.asked("plugin:dialog|open")).toHaveLength(1));

    await go("Shelves");
    expect(await screen.findByText("Your shelves will appear here: name one, then put the books you choose on it.")).toBeTruthy();
    // (what a shelf and a smart shelf are is said once there are shelves)
    expect(screen.queryByText(/A smart shelf keeps a search/)).toBeNull();
    expect(screen.getByRole("textbox", { name: "Name of the shelf" })).toBeTruthy();
  });

  it("Home: a sentence and “Add books…”; the Library: no order, group, filter nor e-reader for no book", async () => {
    const { backend, user, go } = await opened([]);
    backend.readers = [];
    for (const name of [/^Sort by/, /^Group by/, /^Filters/]) expect(screen.queryByRole("button", { name })).toBeNull();
    expect(screen.queryByRole("radiogroup", { name: "Show as" })).toBeNull();
    expect(document.querySelector(".library-head .chips, .library-head .chip, .reader-legend")).toBeNull();
    await go("Home");
    const sentence = await screen.findByText("The books you are reading and the latest added will appear here: start by adding some.");
    await user.click(within(sentence.closest(".beginning") as HTMLElement).getByRole("button", { name: "Add books…" }));
    await waitFor(() => expect(backend.asked("plugin:dialog|open")).toHaveLength(1));
  });

  it("the Library's head has its controls once there are books, and Home no such sentence", async () => {
    const { go } = await opened(madeUpBooks(3));
    expect(await screen.findByRole("button", { name: /^Sort by/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Filters/ })).toBeTruthy();
    await go("Home");
    await screen.findByRole("heading", { name: "Recently added" });
    expect(document.querySelector(".beginning")).toBeNull();
  });

  it("with books but no series nor tag: organizing begins them", async () => {
    const books = madeUpBooks(6).map((b) => ({ ...b, series: null, tags: [] }));
    const { go } = await opened(books);
    await go("Series");
    const sentence = await screen.findByText("Your series will appear here: organizing your books finds the series each one belongs to.");
    await userEvent.click(within(sentence.closest(".beginning") as HTMLElement).getByRole("button", { name: "Organize my library" }));
    expect(await screen.findByRole("heading", { level: 1, name: "To organize" })).toBeTruthy();
    await go("Tags");
    expect(await screen.findByText("Your tags will appear here: organizing your books proposes some, and you can add your own.")).toBeTruthy();
  });

  it("no e-reader: one sentence and “Search again”; which readers work is said once searched again", async () => {
    const { backend, user, go } = await opened(madeUpBooks(3));
    await go("E-reader");
    const sentence = await screen.findByText(/^Plug in your e-reader with its USB cable/);
    expect(screen.queryByText(/^Recognized: Kobo/)).toBeNull();
    const asked = backend.asked("devices").length;
    await user.click(within(sentence.closest(".beginning") as HTMLElement).getByRole("button", { name: "Search again" }));
    await waitFor(() => expect(backend.asked("devices").length).toBeGreaterThan(asked));
    expect(await screen.findByText(/^Recognized: Kobo/)).toBeTruthy();
    await act(async () => {});
  });
});

describe("coming from calibre, said (session 63 of the audit)", () => {
  const COLUMNS = [
    { label: "shelves", name: "Shelves", kind: "text", books: 3 },
    { label: "read_on", name: "Read on", kind: "datetime", books: 1 },
    { label: "owned", name: "Owned on paper", kind: "bool", books: 2 },
  ];
  const SENTENCE = "calibre’s columns “Shelves”, “Read on”, and “Owned on paper” are not carried over: they stay, untouched, in calibre’s own file.";

  /** Settings › My library, opened from the menu. */
  async function myLibrary(user: ReturnType<typeof userEvent.setup>) {
    await user.click(screen.getByRole("button", { name: "Settings" }));
    // (the page's file is read when Settings is first opened: on a busy computer that took more
    // than the second a wait lasts, and the test failed on one run of two of the same commit)
    await user.click(await screen.findByRole("button", { name: "My library" }, { timeout: 4000 }));
    await screen.findByRole("heading", { name: "My library" });
  }

  it("names the columns that stay in calibre's file, in the plan and in Settings › My library", async () => {
    const { backend, user } = firstStart({ target: "C:/Users/Reader/Calibre Library", kind: "calibre", books: 6, columns: COLUMNS }, madeUpBooks(6));
    backend.answer("calibre_columns", () => COLUMNS);
    await user.click(await screen.findByRole("button", { name: "Choose the folder…" }));
    expect(await screen.findByText("This is a library kept by another program: 6 books.")).toBeTruthy();
    // the sentence comes after what Armarius does, before the word on what comes after
    const said = screen.getByText(SENTENCE);
    expect(said.previousElementSibling?.textContent).toMatch(/^Armarius adds one small file/);
    expect(said.nextElementSibling?.textContent).toMatch(/^From then on, use only Armarius/);

    await user.click(screen.getByRole("button", { name: "Use this folder" }));
    await onTheWall();
    await myLibrary(user);
    expect(await screen.findByText(SENTENCE)).toBeTruthy();
    expect(backend.asked("calibre_columns").length).toBeGreaterThan(0);
  });

  it("one column is said in the singular, in German as well", async () => {
    const one = [COLUMNS[1]];
    const { backend, user } = firstStart({ target: "C:/Users/Reader/Calibre Library", kind: "calibre", books: 6, columns: one }, madeUpBooks(6));
    backend.answer("calibre_columns", () => one);
    await user.click(await screen.findByRole("button", { name: "Choose the folder…" }));
    expect(await screen.findByText("calibre’s column “Read on” is not carried over: it stays, untouched, in calibre’s own file.")).toBeTruthy();
    await act(() => i18n.changeLanguage("de"));
    expect(await screen.findByText("Die calibre-Spalte „Read on“ wird nicht übernommen: Sie bleibt unverändert in calibres eigener Datei.")).toBeTruthy();
    await act(() => i18n.changeLanguage("en"));
  });

  it("says nothing of a library without columns of its own, nor of one that is not calibre's", async () => {
    const { backend, user } = firstStart({ target: "C:/Users/Reader/Calibre Library", kind: "calibre", books: 6, columns: [] }, madeUpBooks(6));
    backend.answer("calibre_columns", () => []);
    await user.click(await screen.findByRole("button", { name: "Choose the folder…" }));
    expect(await screen.findByText("This is a library kept by another program: 6 books.")).toBeTruthy();
    expect(screen.queryByText(/not carried over/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Use this folder" }));
    await onTheWall();
    await myLibrary(user);
    await waitFor(() => expect(backend.asked("calibre_columns").length).toBeGreaterThan(0));
    expect(screen.queryByText(/not carried over/)).toBeNull();
  });
});
