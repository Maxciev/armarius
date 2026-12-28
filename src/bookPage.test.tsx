// @vitest-environment jsdom
// A book's page (session 40 of the audit, drawn again by session 49), drawn from `<App />` on the
// stand-in for Tauri: opened from its cover, it reads as a title page (title, author, series, one
// line of year, publisher and language, the rating, the tags), then its files, its summary and the
// other volumes of its series. Under the cover "Read" is the one main button; the rest is in "⋯".
// Every action the page had before session 49 is at two clicks at most; a book with nothing but a
// title looks finished too.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { answer } from "./testing/question";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { Book, ReaderDevice } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** Opens the window on the library, ordered by title, then the page of the book `title`. */
async function openBook(title: string, backend = new Backend(madeUpBooks(24))) {
  backend.install();
  // what the sources hold of a book's cover: nothing, said at once
  backend.answer("book_cover_search", () => ({ covers: [], recommended: null, current: { w: 600, h: 900 }, warnings: [] }));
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
const side = () => document.querySelector<HTMLElement>(".book-side")!;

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

describe("a book's page", () => {
  it("reads as a title page, then its files", async () => {
    // Book 004: Dmitri Ash, the second of "Lanterns", as madeUpBooks makes it
    const { backend } = await openBook("Book 004");
    const book = backend.books.find((b) => b.title === "Book 004")!;
    expect(screen.getByRole("button", { name: book.authors[0] })).toBeTruthy();
    expect(page().querySelector(".book-series")!.textContent).toBe(`${book.series} #2`);
    // one line: the year, (no publisher), the language
    expect(page().querySelector(".book-edition")!.textContent).toBe("1993 · English");
    // the tags are links to their page
    expect(within(page()).getByRole("button", { name: book.tags[0] })).toBeTruthy();
    // the files, each with its size and its menu; "Attach a file…" under them
    const files = within(page().querySelector<HTMLElement>(".book-files")!);
    expect(files.getByText("EPUB")).toBeTruthy();
    expect(files.getByText("1 MB")).toBeTruthy();
    expect(files.getByRole("button", { name: "More actions · EPUB" })).toBeTruthy();
    expect(files.getByRole("button", { name: "Attach a file…" })).toBeTruthy();
    // "Read" is the page's one main button; "Edit" is a quiet one
    expect([...page().querySelectorAll(".primary")].map((b) => b.textContent)).toEqual(["Read"]);
    expect(screen.getByRole("button", { name: "Edit" }).className).toContain("secondary");
    // (one file the reader shows: no choice of the file to read is offered)
    expect(within(side()).queryByRole("button", { name: /^File to read/ })).toBeNull();
    // no summary, nothing said of one
    expect(screen.queryByRole("heading", { name: "Summary" })).toBeNull();
    // the page asked the book's own details, by its number: not the library
    expect(backend.asked("book_details").map((args) => args.id)).toContain(book.id);
  });

  it("marks the book read, says so with Undo, and Ctrl+Z takes the mark back", async () => {
    const { backend, user } = await openBook("Book 002");
    const book = backend.books.find((b) => b.title === "Book 002")!;
    expect(book.read).toBeUndefined();
    await user.click(screen.getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(backend.asked("book_set_read")).toEqual([{ id: book.id, read: true }]));
    expect(await screen.findByRole("button", { name: "Mark as not read" })).toBeTruthy();
    // the message at the bottom of the page says what was done, with its Undo
    expect(await within(document.querySelector<HTMLElement>(".said-place")!).findByRole("button", { name: "Undo" })).toBeTruthy();

    await user.click(document.body);
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.find((b) => b.id === book.id)!.read).toBeUndefined());
    expect(await screen.findByRole("button", { name: "Mark as read" })).toBeTruthy();
  });

  it("a PDF made into a CBZ: what its pages lose is said before, and after when some were drawn", async () => {
    const backend = new Backend(madeUpBooks(24));
    const id = 2;
    backend.answer("convert_offers", () => [
      ["PDF", "EPUB"],
      ["PDF", "CBZ"],
    ]);
    backend.answer("book_details", () => ({
      book: backend.books.find((b) => b.id === id)!,
      description: null,
      publisher: null,
      identifiers: {},
      files: [{ name: "Book 002.pdf", format: "PDF", size: 1e6 }],
      sources: {},
      history: 0,
      folder: "D:/Books/Bruno Vale/Book 2",
    }));
    let drawnPages = 155;
    backend.answer("convert_book", () => ({ book: id, file: { name: "Book 002.cbz", format: "CBZ", size: 1e6 }, drawnPages }));
    const { user } = await openBook("Book 002", backend);
    const said = () => document.querySelector(".said-place")?.textContent ?? "";
    const convert = async () => {
      await user.click(await waitFor(() => within(page()).getByRole<HTMLButtonElement>("button", { name: "More actions · PDF" })));
      await user.click(await screen.findByRole("menuitem", { name: /^Convert to CBZ/ }));
    };
    await user.click(await waitFor(() => within(page()).getByRole("button", { name: "More actions · PDF" })));
    expect((await screen.findByRole("menuitem", { name: /^Convert to CBZ/ })).textContent).toContain(
      "The pages become pictures: their text can no longer be selected or searched. The PDF is kept beside the CBZ.",
    );
    await user.keyboard("{Escape}");
    await convert();
    await waitFor(() => expect(said()).toContain("The CBZ file was added to the book. 155 pages were drawn as pictures: any text on them can no longer be selected or searched."));
    // every page a picture already: nothing was drawn, and nothing more is said
    drawnPages = 0;
    await convert();
    await waitFor(() => expect(backend.asked("convert_book")).toHaveLength(2));
    await waitFor(() => expect(said()).not.toContain("drawn as pictures"));
    expect(said()).toContain("The CBZ file was added to the book.");
  });

  it("a CBR made into a CBZ: its pictures are copied, which is said before; nothing is lost to say after", async () => {
    const backend = new Backend(madeUpBooks(24));
    const id = 2;
    backend.answer("convert_offers", () => [["CBR", "CBZ"]]);
    backend.answer("book_details", () => ({
      book: backend.books.find((b) => b.id === id)!,
      description: null,
      publisher: null,
      identifiers: {},
      files: [{ name: "Book 002.cbr", format: "CBR", size: 1e6 }],
      sources: {},
      history: 0,
      folder: "D:/Books/Bruno Vale/Book 2",
    }));
    backend.answer("convert_book", () => ({ book: id, file: { name: "Book 002.cbz", format: "CBZ", size: 1e6 }, drawnPages: 0 }));
    const { user } = await openBook("Book 002", backend);
    await user.click(await waitFor(() => within(page()).getByRole<HTMLButtonElement>("button", { name: "More actions · CBR" })));
    const entry = await screen.findByRole("menuitem", { name: /^Convert to CBZ/ });
    expect(entry.textContent).toContain("The pictures are copied as they are, in the order of the pages. The CBR is kept beside the CBZ.");
    expect(entry.textContent).not.toContain("can no longer be selected");
    await user.click(entry);
    await waitFor(() => expect(backend.asked("convert_book")).toEqual([{ id, from: "CBR", to: "CBZ" }]));
    await waitFor(() => expect(document.querySelector(".said-place")?.textContent ?? "").toContain("The CBZ file was added to the book."));
    expect(document.querySelector(".said-place")?.textContent ?? "").not.toContain("drawn as pictures");
  });

  it("opens its author's books, and its series' page", async () => {
    const { backend, user } = await openBook("Book 004");
    const book = backend.books.find((b) => b.title === "Book 004")!;
    await user.click(screen.getByRole("button", { name: book.authors[0] }));
    expect(await screen.findByRole("heading", { level: 1, name: book.authors[0] })).toBeTruthy();
    cleanup();
    const again = await openBook("Book 004");
    await again.user.click(within(document.querySelector<HTMLElement>(".book-series")!).getByRole("button", { name: new RegExp(book.series!) }));
    expect(await screen.findByRole("heading", { level: 1, name: book.series! })).toBeTruthy();
  });

  it("opens a tag's page: the Library, filtered on it", async () => {
    const { backend, user } = await openBook("Book 002");
    await user.click(within(page()).getByRole("button", { name: "history" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
    await waitFor(() => expect((backend.asked("library_ask").slice(-1)[0].question as { filters: { tags?: string[] } }).filters.tags).toEqual(["history"]));
  });

  it("sets the rating with a click, and the star set takes it away", async () => {
    const backend = new Backend(madeUpBooks(24));
    backend.answer("book_update", (args) => {
      const edit = args.edit as { rating: number | null };
      backend.books = backend.books.map((b) => (b.id === args.id ? { ...b, rating: edit.rating ? edit.rating * 2 : null } : b));
      return backend.books.find((b) => b.id === args.id);
    });
    const { user } = await openBook("Book 002", backend);
    const rating = screen.getByRole("radiogroup", { name: "My rating" });
    await user.click(within(rating).getByRole("radio", { name: "4 stars" }));
    await waitFor(() => expect(backend.asked("book_update")).toHaveLength(1));
    const edit = backend.asked("book_update")[0].edit as Record<string, unknown>;
    // the rest of the card is sent back as it was: its authors and tags as lists
    expect(edit).toMatchObject({ title: "Book 002", authors: ["Bruno Vale"], tags: ["history"], rating: 4 });
    await waitFor(() => expect(within(rating).getByRole("radio", { name: "4 stars" }).getAttribute("aria-checked")).toBe("true"));
    await user.click(within(rating).getByRole("radio", { name: "4 stars" }));
    await waitFor(() => expect((backend.asked("book_update")[1]?.edit as Record<string, unknown>)?.rating).toBeNull());
  });

  it("shows the other volumes of its series, and opens one", async () => {
    // "Lanterns": books 4, 10, 16 and 22, its volumes 2, 4, 6 and 8
    const { user } = await openBook("Book 010");
    const volumes = await screen.findByRole("region", { name: "Lanterns" });
    await waitFor(() =>
      expect(
        within(volumes)
          .getAllByRole("button", { name: /^\d\. Book/ })
          .map((b) => b.getAttribute("aria-label")),
      ).toEqual(["2. Book 004", "6. Book 016", "8. Book 022"]),
    );
    expect(volumes.querySelector("[aria-current]")?.getAttribute("title")).toBe("Book 010");
    await user.click(within(volumes).getByRole("button", { name: "6. Book 016" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Book 016" })).toBeTruthy();
    // "Back" still leads where the first page was opened from
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
  });

  it("folds a long summary, and unfolds it; names its identifiers", async () => {
    const backend = new Backend(madeUpBooks(24));
    const long = Array.from({ length: 16 }, (_, n) => `<p>Paragraph ${n + 1} of a summary long enough to be folded on the page.</p>`).join("");
    backend.answer("book_details", (args) => {
      const book = backend.books.find((b) => b.id === args.id)!;
      return { book, description: long, publisher: "Gollancz", identifiers: { isbn: "9780552131063", goodreads: "1234" }, files: [], sources: {}, history: 0, folder: "D:/Books/x" };
    });
    const { user } = await openBook("Book 002", backend);
    const summary = page().querySelector<HTMLElement>(".book-summary")!;
    expect(summary.hasAttribute("data-folded")).toBe(true);
    await user.click(screen.getByRole("button", { name: "Read on" }));
    expect(summary.hasAttribute("data-folded")).toBe(false);
    expect(screen.getByRole("button", { name: "Fold" }).getAttribute("aria-expanded")).toBe("true");
    // the identifiers, by their names, in "Where this comes from"
    const about = page().querySelector<HTMLElement>(".book-about")!;
    expect([...about.querySelectorAll("dt")].map((d) => d.textContent)).toEqual(["ISBN", "Goodreads"]);
    expect(page().querySelector(".book-edition")!.textContent).toBe("1991 · Gollancz · English");
  });

  it("Escape goes back to the wall", async () => {
    const { user } = await openBook("Book 004");
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Book 004(?!\d)/ })).toBeTruthy();
  });
});

describe("a cover on a white page", () => {
  it("is offered without its page, though large in pixels", async () => {
    const backend = new Backend(madeUpBooks(24));
    backend.answer("book_enhance_status", () => ({ supported: true, installed: true, downloadBytes: 0, cover: { w: 1240, h: 1752 }, small: true, blurry: false, margins: true, engine: true }));
    const { user } = await openBook("Book 002", backend);
    await user.click(within(page()).getByRole("button", { name: "Change the cover…" }));
    expect(await screen.findByText("This cover has blank margins around it (1,240 × 1,752 px with them). Armarius can remove them and sharpen the cover, on this computer.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Sharpen this cover" }));
    await waitFor(() => expect(backend.asked("enhance_add")).toHaveLength(1));
  });

  it("asks for no engine when only the page is to go, even where there is none", async () => {
    const backend = new Backend(madeUpBooks(24));
    backend.answer("book_enhance_status", () => ({ supported: false, installed: false, downloadBytes: 45e6, cover: { w: 2000, h: 3000 }, small: true, blurry: false, margins: true, engine: false }));
    const { user } = await openBook("Book 002", backend);
    await user.click(within(page()).getByRole("button", { name: "Change the cover…" }));
    expect(await screen.findByText(/^This cover has blank margins around it/)).toBeTruthy();
    expect(screen.queryByText(/Real-ESRGAN/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Sharpen this cover" }));
    await waitFor(() => expect(backend.asked("enhance_add")).toEqual([{ jobs: [{ book: 2, download: false }], onlySmall: false }]));
  });
});

describe("every action of the page, at two clicks at most", () => {
  /**
   * The actions the page had before session 49, each reached by the clicks given (never more than
   * two), and what shows it was done.
   */
  it("on the page itself", async () => {
    const backend = new Backend(madeUpBooks(24));
    const id = 2;
    backend.plugged = [KOBO];
    backend.spares.set(id, ["extras/cover-reserve.jpg"]);
    backend.shelves.push({ id: "shelf-1", name: "Summer", search: null, pinned: true, books: [], created: "2026-12-01T00:00:00Z" });
    backend.answer("convert_offers", () => [["EPUB", "AZW3"]]);
    backend.answer("book_enhance_status", () => ({ supported: true, installed: true, downloadBytes: 0, cover: { w: 600, h: 900 }, small: true, blurry: false, margins: false, engine: true }));
    const details = backend.answer.bind(backend);
    // (a book changed before: "Undo the last change" is offered)
    details("book_details", () => {
      const book = backend.books.find((b) => b.id === id)!;
      return {
        book,
        description: null,
        publisher: null,
        identifiers: {},
        files: [{ name: "Book 002.epub", format: "EPUB", size: 1e6 }],
        sources: {},
        history: 1,
        folder: "D:/Books/Bruno Vale/Book 2",
      };
    });
    const { user } = await openBook("Book 002", backend);
    const clicks = async (...path: (() => HTMLElement | Promise<HTMLElement>)[]) => {
      expect(path.length).toBeLessThanOrEqual(2);
      for (const step of path) await user.click(await step());
    };
    const button =
      (name: string | RegExp, within_: () => HTMLElement = page) =>
      () =>
        within(within_()).getByRole("button", { name });
    const item = (name: string | RegExp) => () => screen.findByRole("menuitem", { name });
    const ticked = (name: string) => () => screen.findByRole("menuitemcheckbox", { name });
    const moreButton = button("More actions", side);

    // marked read, from under the cover
    await clicks(button("Mark as read"));
    await waitFor(() => expect(backend.asked("book_set_read")).toHaveLength(1));
    // sent to the reader plugged in
    await clicks(await waitFor(() => button("Send to Kobo Libra 2")));
    await waitFor(() => expect(backend.asked("device_send")).toEqual([{ root: "E:\\", books: [id], convert: false, convertPages: false }]));
    // put on a shelf, and a shelf made
    await clicks(moreButton, ticked("Summer"));
    await waitFor(() => expect(backend.asked("shelf_put")).toEqual([{ id: "shelf-1", books: [id], on: true }]));
    await clicks(moreButton, item("New shelf…"));
    expect(await screen.findByRole("textbox", { name: "Name of the shelf" })).toBeTruthy();
    await user.click(within(side()).getByRole("button", { name: "Cancel" }));
    // its folder shown, its last change undone
    await clicks(moreButton, item("Show the book’s folder"));
    await waitFor(() => expect(backend.asked("plugin:opener|reveal_item_in_dir")).toEqual([{ paths: ["D:/Books/Bruno Vale/Book 2"] }]));
    await clicks(moreButton, item("Undo the last change"));
    await waitFor(() => expect(backend.asked("book_undo")).toEqual([{ id }]));
    // removed: asked first
    await clicks(moreButton, item("Remove from the library…"));
    await answer(user, "Cancel");
    expect(backend.asked("book_remove")).toEqual([]);
    // a file: shown in its folder, converted
    await clicks(button("More actions · EPUB"), item("Show the file in its folder"));
    await waitFor(() => expect(backend.asked("plugin:opener|reveal_item_in_dir").slice(-1)).toEqual([{ paths: ["D:/Books/Bruno Vale/Book 2/Book 002.epub"] }]));
    await clicks(button("More actions · EPUB"), item("Convert to AZW3"));
    await waitFor(() => expect(backend.asked("convert_book")).toEqual([{ id, from: "EPUB", to: "AZW3" }]));
    // a file attached
    backend.answer("plugin:dialog|open", () => null);
    await clicks(button("Attach a file…"));
    await waitFor(() => expect(backend.asked("plugin:dialog|open")).toHaveLength(1));
    // the card typed by hand
    await clicks(button("Edit"));
    expect(await screen.findByRole("textbox", { name: "Title" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Cancel" }));

    // the covers: a cover of the reserve used, the cover sharpened, the cover deleted, each with
    // "Change the cover…" first (its search starts with it)
    await clicks(button("Change the cover…"));
    await waitFor(() => expect(backend.asked("book_cover_search")).toHaveLength(1));
    const reserve = async () => (await screen.findByRole("heading", { name: "Covers in reserve" })).parentElement!;
    await clicks(async () => within(await reserve()).getByRole("button", { name: "Use this cover" }));
    await waitFor(() => expect(backend.asked("book_use_spare")).toEqual([{ id, name: "extras/cover-reserve.jpg" }]));
    await clicks(async () => screen.findByRole("button", { name: "Sharpen this cover" }));
    await waitFor(() => expect(backend.asked("enhance_add")).toHaveLength(1));
    await clicks(button("Delete the cover", () => document.querySelector<HTMLElement>(".book-covers")!));
    await waitFor(() => expect(backend.asked("book_delete_cover")).toEqual([{ id, spare: null }]));
  });

  it("and those that open another page", async () => {
    const organize = await openBook("Book 007");
    organize.backend.answer("sort_collect", () => new Promise(() => {}));
    await organize.user.click(within(side()).getByRole("button", { name: "More actions" }));
    await organize.user.click(await screen.findByRole("menuitem", { name: "Organize this book…" }));
    await waitFor(() => expect(organize.backend.asked("sort_collect")).toEqual([{ name: "Book 007", books: [7] }]));
    cleanup();

    const reading = await openBook("Book 003");
    await reading.user.click(within(side()).getByRole("button", { name: "Read" }));
    await waitFor(() => expect(document.querySelector(".reading-layer")).toBeTruthy());
  });
});

describe("a book with nothing but a title", () => {
  it("looks finished: a plain cover with its title, no empty part, and what can be added", async () => {
    const bare: Book = {
      id: 1,
      title: "Untitled notes",
      sort: "Untitled notes",
      authors: [],
      authorSort: "",
      series: null,
      seriesIndex: 1,
      customSeries: [],
      tags: [],
      languages: [],
      formats: [],
      pubdate: null,
      added: null,
      rating: null,
      hasCover: false,
      hasComments: false,
      path: "Unknown/Untitled notes",
      uuid: "uuid-1",
    } as unknown as Book;
    const backend = new Backend([bare, ...madeUpBooks(3).map((b) => ({ ...b, id: b.id + 1 }))]);
    backend.answer("book_details", (args) => {
      const book = backend.books.find((b) => b.id === args.id)!;
      return { book, description: null, publisher: null, identifiers: {}, files: [], sources: {}, history: 0, folder: "D:/Books/Unknown/Untitled notes" };
    });
    await openBook("Untitled notes", backend);
    // the cover: a plain binding with the title on it
    expect(page().querySelector(".book-plain-cover")?.textContent).toBe("Untitled notes");
    // no empty part: no author, series, line, summary, "where this comes from", series' volumes
    for (const part of [".book-authors", ".book-series", ".book-edition", ".book-tags", ".book-summary-part", ".book-about", ".book-volumes", ".book-file-list"])
      expect(page().querySelector(part)).toBeNull();
    expect(page().textContent).not.toMatch(/undefined|null|NaN/);
    // what can be added: a rating, a file, the card, a cover
    expect(screen.getByRole("radiogroup", { name: "My rating" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Attach a file…" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Edit" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Change the cover…" })).toBeTruthy();
    // nothing to read yet: "Read" greyed, and why
    expect((screen.getByRole("button", { name: "Read" }) as HTMLButtonElement).disabled).toBe(true);
  });
});
