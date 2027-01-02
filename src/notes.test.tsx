// @vitest-environment jsdom
// The highlights, notes and bookmarks of a book, in the reader (session RD3 of the audit), on the
// stand-in for the program's commands (`notesLocally.ts`); the engine's places and what it draws
// over the text are its own (`withRealPlaces`), its pages are not laid out.
//
// - While the program does not know the commands, nothing is offered nor said of notes.
// - Each gesture reaches its command, and what is kept is drawn; what fails is said, and what was
//   typed is not lost.
// - A highlight is drawn again when its page is laid out again; a note is found again in another
//   file, or stays in the list; what is removed comes back by "Undo".
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import { BookReader } from "./components/BookReader";
import { SaidNow } from "./components/Messages";
import { Shortcuts } from "./components/Shortcuts";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, layDrawnPage, resetEngine, viewOf, withRealPlaces, type FakeView } from "./testing/foliate";
import { DEFAULT_LOOK } from "./reading";
import type { Note } from "./notes";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

const ONE = "<p>The lamp stood on the sill of the narrow house.</p><p>Nobody had lit it since the winter.</p>";
const TWO = "<p>In the morning the boats came back.</p><p>The harbour master counted them twice.</p>";
const THREE = "<p>There was one more than had left.</p>";
const PARTS = [ONE, TWO, THREE];
const BOOK = 3;

beforeEach(resetEngine);
afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** Book 003 open in the reader, at its first page, its text real. */
async function reading({ known = true, parts = PARTS, format = "EPUB", notes = [] as Partial<Note>[], lay = 0 as number | null } = {}) {
  const backend = new Backend();
  backend.notes.on = known;
  for (const note of notes) backend.notes.add(BOOK, note);
  backend.answer("book_file", () => new ArrayBuffer(8));
  // (the notes are read once the engine has its parts: the page is laid out by the test)
  const release = known ? backend.hold("notes_get") : async () => {};
  backend.install();
  const user = userEvent.setup();
  const nothing = () => {};
  const { container, unmount } = render(
    <>
      <BookReader
        {...{ book: madeUpBooks()[2], format, place: null, start: null, onArrived: nothing, look: DEFAULT_LOOK, wide: false, shown: true }}
        onLook={nothing}
        onPlace={nothing}
        onBookChanged={nothing}
        onWide={nothing}
        onClose={nothing}
      />
      <SaidNow />
    </>,
  );
  await screen.findByRole("button", { name: "Next page" });
  const view = viewOf(container);
  withRealPlaces(view, parts);
  let page = null as ReturnType<typeof layDrawnPage> | null;
  if (lay !== null && !engine.fixed) page = await show(view, parts, lay);
  await act(release);
  if (known) await screen.findByRole("button", { name: "Notes" });
  return { backend, user, container, view, page: page!, unmount };
}

/** Shows a part of the book: its page is laid out, and the engine says where it is. */
async function show(view: FakeView, parts: string[], index: number) {
  let page!: ReturnType<typeof layDrawnPage>;
  await act(async () => {
    page = layDrawnPage(view, parts[index], index);
    say(view, page.doc, index, 0, page.doc.querySelectorAll("p").length);
  });
  return page;
}

/** The engine says where it is: the page shown goes from one paragraph to the one before another. */
function say(view: FakeView, doc: Document, index: number, from: number, to: number) {
  const range = doc.createRange();
  range.setStart(doc.querySelectorAll("p")[from].firstChild!, 0);
  range.setEndAfter(doc.querySelectorAll("p")[to - 1]);
  const at = { fraction: (index + 0.5) / 3, cfi: view.getCFI(index, range), range, section: { current: index, total: 3 }, tocItem: { label: "One", href: "one.xhtml" } };
  view.lastLocation = at;
  view.dispatchEvent(new CustomEvent("relocate", { detail: at }));
}

/** Selects words of a page, as the mouse does. */
async function select(doc: Document, words: string) {
  const text = [...doc.querySelectorAll("p")].map((p) => p.firstChild as Text).find((node) => node.data.includes(words))!;
  const from = text.data.indexOf(words);
  doc.dispatchEvent(new Event("pointerdown"));
  await act(async () => {
    doc.getSelection()!.setBaseAndExtent(text, from, text, from + words.length);
    doc.dispatchEvent(new Event("selectionchange"));
    doc.dispatchEvent(new Event("pointerup"));
  });
  return screen.findByRole("toolbar", { name: words });
}

const marks = (drawn: SVGElement) => [...drawn.querySelectorAll("g > g")].map((g) => /fill: var\(--([\w-]+)\)/.exec(g.getAttribute("style") ?? "")?.[1]);
const puts = (backend: Backend) => backend.asked("note_put").map((args) => args.note as Partial<Note>);
const press = (doc: Document, x: number, y = 310) => act(async () => void fireEvent.click(doc.querySelector("p")!, { clientX: x, clientY: y }));

describe("while the program does not know the notes", () => {
  it("the reader offers no highlight, no note, no bookmark, and their keys do nothing", async () => {
    const { backend, user, page, container } = await reading({ known: false });
    expect(backend.asked("notes_get")).toEqual([{ id: BOOK }]);
    expect(screen.queryByRole("button", { name: "Notes" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Bookmark" })).toBeNull();
    const { doc } = page;
    const text = doc.querySelector("p")!.firstChild!;
    await act(async () => {
      doc.getSelection()!.setBaseAndExtent(text, 0, text, 8);
      doc.dispatchEvent(new Event("selectionchange"));
      await new Promise((done) => setTimeout(done, 400));
    });
    // (what the bar offers is the dictionary's: it asks nothing of the notes)
    expect(
      within(screen.getByRole("toolbar"))
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Define"]);
    await user.keyboard("{Control>}b{/Control}{Control>}{Shift>}N{/Shift}{/Control}");
    expect(container.querySelector(".reading-panel, .reading-note-box")).toBeNull();
    for (const cmd of ["note_put", "note_remove", "note_restore"]) expect(backend.asked(cmd)).toEqual([]);
    expect(container.querySelector(".said-text")).toBeNull();
  });

  it("a book's page says nothing of notes, and Settings lists none of their keys", async () => {
    const backend = new Backend();
    backend.notes.on = false;
    backend.install();
    const { unmount } = render(<Shortcuts />);
    await waitFor(() => expect(backend.asked("notes_get")).toHaveLength(1));
    await act(async () => {});
    expect(screen.queryByText("The book’s highlights, notes and bookmarks")).toBeNull();
    unmount();
    backend.notes.on = true;
    render(<Shortcuts />);
    expect(await screen.findByText("The book’s highlights, notes and bookmarks")).toBeTruthy();
    expect(screen.getByText("Put a bookmark on the page, or take it off")).toBeTruthy();
  });
});

describe("a passage selected", () => {
  it("is highlighted in one of the five colours: kept with its place and what is around it, then drawn", async () => {
    const { backend, user, page } = await reading();
    const bar = await select(page.doc, "stood on the sill");
    expect(
      within(bar)
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label") ?? b.textContent),
    ).toEqual(["Yellow highlight", "Green highlight", "Blue highlight", "Pink highlight", "Violet highlight", "Note", "Copy"]);
    await user.click(within(bar).getByRole("button", { name: "Blue highlight" }));
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-blue"]));
    const [note] = puts(backend);
    expect(note).toMatchObject({
      kind: "highlight",
      format: "EPUB",
      chapter: "One",
      text: "stood on the sill",
      before: "The lamp ",
      after: " of the narrow house. Nobody had lit it ",
      colour: "blue",
      words: "",
      by: null,
    });
    expect(note.cfi).toMatch(/^epubcfi\(\/6\/2!/);
    expect(note.id).toBeUndefined();
    // its part of the book: the first of three, a little after its start
    expect(note.fraction).toBeGreaterThan(0);
    expect(note.fraction).toBeLessThan(0.1);
    expect(screen.queryByRole("toolbar")).toBeNull();

    // the same passage, another colour: the same note
    await user.click(within(await select(page.doc, "stood on the sill")).getByRole("button", { name: "Pink highlight" }));
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-pink"]));
    expect(backend.notes.of.get(BOOK)).toHaveLength(1);
  });

  it("is written about: the words are kept a moment after they are typed, and when the box closes", async () => {
    const { backend, user, page } = await reading();
    await user.click(within(await select(page.doc, "The lamp")).getByRole("button", { name: "Note" }));
    const box = await screen.findByRole("dialog", { name: "Note" });
    const area = within(box).getByRole("textbox", { name: "Your note" });
    expect(document.activeElement).toBe(area);
    // (nothing is kept of a note not written yet)
    expect(puts(backend)).toEqual([]);
    expect(within(box).queryByRole("button", { name: "Remove" })).toBeNull();
    await user.type(area, "Whose is it?");
    await waitFor(() => expect(puts(backend)).toHaveLength(1), { timeout: 3000 });
    expect(puts(backend)[0]).toMatchObject({ kind: "note", text: "The lamp", words: "Whose is it?", colour: "yellow" });
    await user.type(area, " The captain’s.");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Note" })).toBeNull());
    // the second is the same note
    expect(puts(backend).slice(-1)[0]).toMatchObject({ id: "note-1", words: "Whose is it? The captain’s." });
    expect(backend.notes.of.get(BOOK)).toHaveLength(1);
    // its colour, and the line under it that says something is written
    expect(marks(page.drawn)).toEqual(["note-yellow", "paper-ink"]);
  });

  it("closed with nothing written, leaves nothing", async () => {
    const { backend, user, page } = await reading();
    await user.click(within(await select(page.doc, "The lamp")).getByRole("button", { name: "Note" }));
    await user.click(within(await screen.findByRole("dialog", { name: "Note" })).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Note" })).toBeNull());
    expect(puts(backend)).toEqual([]);
  });

  it("is copied", async () => {
    const { user, page, backend } = await reading();
    await user.click(within(await select(page.doc, "The lamp")).getByRole("button", { name: "Copy" }));
    await user.click(screen.getByRole("button", { name: "Notes" }));
    await waitFor(async () => expect(await navigator.clipboard.readText()).toBe("The lamp"));
    expect(puts(backend)).toEqual([]);
  });

  it("too long to be kept, or in a file of notes that cannot be written, is said and nothing is drawn", async () => {
    const { backend, user, page } = await reading();
    backend.notes.faults.set(BOOK, "notesChanged");
    await user.click(within(await select(page.doc, "The lamp")).getByRole("button", { name: "Green highlight" }));
    expect((await screen.findAllByText(/Another program is changing this book’s notes/)).length).toBeGreaterThan(0);
    expect(marks(page.drawn)).toEqual([]);
  });
});

describe("a highlight pressed", () => {
  const LAMP: Partial<Note> = { text: "The lamp", after: " stood on the sill", colour: "yellow" };

  it("opens its box: another colour, words, and Remove, which Undo takes back", async () => {
    const { backend, user, page } = await reading({ notes: [LAMP] });
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-yellow"]));
    await press(page.doc, 60);
    let box = await screen.findByRole("dialog", { name: "Note" });
    expect(within(box).getByRole("radio", { name: "Yellow highlight" }).getAttribute("aria-checked")).toBe("true");
    await user.click(within(box).getByRole("radio", { name: "Violet highlight" }));
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-violet"]));
    expect(puts(backend)).toEqual([expect.objectContaining({ id: "note-1", colour: "violet" })]);

    // a press in the page closes it; a press on the highlight opens it again
    await act(async () => void page.doc.dispatchEvent(new Event("pointerdown")));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Note" })).toBeNull());
    await press(page.doc, 60);
    box = await screen.findByRole("dialog", { name: "Note" });
    await user.click(within(box).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(backend.asked("note_remove")).toEqual([{ id: BOOK, note: "note-1" }]));
    await waitFor(() => expect(marks(page.drawn)).toEqual([]));
    expect(screen.queryByRole("dialog", { name: "Note" })).toBeNull();
    await user.click((await screen.findAllByRole("button", { name: "Undo" }))[0]);
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-violet"]));
    expect(backend.asked("note_restore")).toEqual([{ id: BOOK, note: "note-1" }]);
  });

  it("near the edge of the page, does not turn it; a press beside it does", async () => {
    const { page } = await reading({ notes: [LAMP] });
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-yellow"]));
    engine.turned = [];
    await press(page.doc, 45);
    await screen.findByRole("dialog", { name: "Note" });
    expect(engine.turned).toEqual([]);
    await press(page.doc, 45, 500);
    expect(engine.turned).toEqual(["prev"]);
  });

  it("under a link of the book, leaves the press to the link", async () => {
    const parts = ['<p>The lamp stood<a href="#n1">1</a> on the sill of the narrow house.</p>', TWO, THREE];
    const { page } = await reading({ parts, notes: [{ text: "The lamp stood1 on the sill" }] });
    await waitFor(() => expect(page.drawn.querySelector("rect")).toBeTruthy());
    const at = { clientX: 100, clientY: 310 };
    await act(async () => void fireEvent.click(page.doc.querySelector("a")!, at));
    expect(screen.queryByRole("dialog", { name: "Note" })).toBeNull();
    await act(async () => void fireEvent.click(page.doc.querySelector("p")!, at));
    expect(await screen.findByRole("dialog", { name: "Note" })).toBeTruthy();
  });

  it("keeps the words typed when they cannot be written, and writes them once they can", async () => {
    const { backend, user, page } = await reading({ notes: [LAMP] });
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-yellow"]));
    await press(page.doc, 60);
    const area = within(await screen.findByRole("dialog", { name: "Note" })).getByRole("textbox");
    await user.type(area, "Mine");
    backend.notes.faults.set(BOOK, "badNotes");
    await user.keyboard("{Escape}");
    expect((await screen.findAllByText("The note was not saved.")).length).toBeGreaterThan(0);
    expect((screen.getByRole("textbox", { name: "Your note" }) as HTMLTextAreaElement).value).toBe("Mine");
    backend.notes.faults.clear();
    await user.click(screen.getByRole("textbox", { name: "Your note" }));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Your note" })).toBeNull());
    expect(backend.notes.of.get(BOOK)![0]).toMatchObject({ words: "Mine", kind: "note" });
  });

  it("keeps what is being typed when the page is turned, and when the book is closed", async () => {
    const { backend, user, page, view, unmount } = await reading({ notes: [LAMP] });
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-yellow"]));
    await press(page.doc, 60);
    await user.type(await screen.findByRole("textbox", { name: "Your note" }), "One");
    // (the arrows and the space bar are the words': they turn nothing)
    engine.turned = [];
    await user.keyboard("{ArrowLeft}{ArrowRight} ");
    expect(engine.turned).toEqual([]);
    const next = await show(view, PARTS, 1);
    await waitFor(() => expect(backend.notes.of.get(BOOK)![0].words).toBe("One"));
    expect(screen.queryByRole("textbox", { name: "Your note" })).toBeNull();

    await user.click(within(await select(next.doc, "the boats")).getByRole("button", { name: "Note" }));
    await user.type(await screen.findByRole("textbox", { name: "Your note" }), "Two");
    unmount();
    await waitFor(() => expect(backend.notes.of.get(BOOK)?.[1]?.words).toBe("Two"));
  });
});

describe("what is drawn", () => {
  it("is drawn again when its page is laid out again, and not on another page", async () => {
    const { view, page } = await reading({
      notes: [
        { text: "Nobody had lit it", colour: "green" },
        { text: "The harbour master", fraction: 0.4, colour: "pink", words: "Who?" },
      ],
    });
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-green"]));
    const second = await show(view, PARTS, 1);
    await waitFor(() => expect(marks(second.drawn)).toEqual(["note-pink", "paper-ink"]));
    const back = await show(view, PARTS, 0);
    await waitFor(() => expect(marks(back.drawn)).toEqual(["note-green"]));
  });

  it("is what another program changed, once it says so; of another book, nothing is read", async () => {
    const { backend, page } = await reading({ notes: [{ text: "Nobody had lit it", colour: "green" }] });
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-green"]));
    backend.notes.add(BOOK, { text: "The lamp", after: " stood on the sill", colour: "blue" });
    await act(async () => void (await backend.emit("notes-changed", [BOOK + 1])));
    expect(backend.asked("notes_get")).toHaveLength(1);
    await act(async () => void (await backend.emit("notes-changed", [BOOK])));
    await waitFor(() => expect(marks(page.drawn).sort()).toEqual(["note-blue", "note-green"]));
    // (the system lost track of what changed: all is read again)
    await act(async () => void (await backend.emit("library-changed", { whole: true, books: [], gone: [] })));
    await waitFor(() => expect(backend.asked("notes_get")).toHaveLength(3));
  });
});

describe("a bookmark", () => {
  it("is put on the page shown by Ctrl+B and taken off by the button; the page's corner says it", async () => {
    const { backend, user, container, view, page } = await reading();
    const corner = () => container.querySelector(".reading-corner-mark");
    say(view, page.doc, 0, 0, 1);
    expect(corner()).toBeNull();
    await user.keyboard("{Control>}b{/Control}");
    await waitFor(() => expect(corner()).toBeTruthy());
    const button = screen.getByRole("button", { name: "Bookmark" });
    expect(button.getAttribute("aria-pressed")).toBe("true");
    expect(puts(backend)).toEqual([expect.objectContaining({ kind: "bookmark", text: "", colour: null, words: "", before: "", after: "The lamp stood on the sill of the narrow" })]);

    // the next page of the chapter has none; back on the first, it is there
    await act(async () => say(view, page.doc, 0, 1, 2));
    expect(corner()).toBeNull();
    await act(async () => say(view, page.doc, 0, 0, 1));
    expect(corner()).toBeTruthy();
    await user.click(button);
    await waitFor(() => expect(corner()).toBeNull());
    expect(backend.asked("note_remove")).toEqual([{ id: BOOK, note: "note-1" }]);
  });
});

describe("the panel of the notes", () => {
  const NOTES: Partial<Note>[] = [
    { text: "counted them twice", before: "The harbour master ", fraction: 0.6, chapter: "Two", colour: "pink", words: "Why twice?", kind: "note" },
    { text: "The lamp", after: " stood on the sill", fraction: 0.01, chapter: "One", colour: "yellow" },
    { kind: "bookmark", after: "There was one more than had left.", before: "counted them twice.", fraction: 0.67, chapter: "Three" },
    { text: "a passage that this file does not have at all", fraction: 0.9, colour: "green" },
  ];
  const rows = () =>
    within(screen.getByRole("group", { name: "Notes" }))
      .getAllByRole("listitem")
      .map((row) => row.textContent);

  it("lists them in the book's order, all or a kind; each leads to its place, one not found to its part of the book", async () => {
    const { user } = await reading({ notes: NOTES });
    await user.keyboard("{Control>}{Shift>}N{/Shift}{/Control}");
    expect(await screen.findByRole("group", { name: "Notes" })).toBeTruthy();
    await waitFor(() => expect(rows()[3]).toContain("Not found in this file"));
    expect(rows()).toEqual([
      expect.stringMatching(/^One · 1\s?%The lamp/),
      expect.stringMatching(/^Two · 60\s?%counted them twiceWhy twice\?/),
      expect.stringMatching(/^Bookmark · Three · 67\s?%There was one more/),
      expect.stringMatching(/^90\s?%a passage that/),
    ]);
    expect(rows().filter((row) => row?.includes("Not found"))).toHaveLength(1);
    await user.click(screen.getByRole("radio", { name: "Bookmarks (1)" }));
    expect(rows()).toHaveLength(1);
    await user.click(screen.getByRole("radio", { name: "All (4)" }));

    engine.gone = [];
    await user.click(screen.getByRole("button", { name: /counted them twice/ }));
    await waitFor(() => expect(engine.gone).toEqual([expect.stringMatching(/^epubcfi\(\/6\/4!/)]));
    expect(screen.queryByRole("group", { name: "Notes" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Notes" }));
    await user.click(await screen.findByRole("button", { name: /a passage that/ }));
    await waitFor(() => expect(engine.work.slice(-1)[0]).toBe("goToFraction"));
  });

  it("removes one, and Undo puts it back in its place", async () => {
    const { user, backend } = await reading({ notes: NOTES });
    await user.click(screen.getByRole("button", { name: "Notes" }));
    await waitFor(() => expect(rows()).toHaveLength(4));
    await user.click(within(screen.getAllByRole("listitem")[1]).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(backend.asked("note_remove")).toEqual([{ id: BOOK, note: "note-1" }]);
    await user.click((await screen.findAllByRole("button", { name: "Undo" }))[0]);
    await waitFor(() => expect(rows()[1]).toContain("Why twice?"));
  });

  it("opens one to be written again, and a note on the page", async () => {
    const { user, backend, container } = await reading({ notes: NOTES });
    await user.click(screen.getByRole("button", { name: "Notes" }));
    await user.click(within((await screen.findAllByRole("listitem"))[0]).getByRole("button", { name: "Edit" }));
    expect(within(await screen.findByRole("dialog", { name: "Note" })).getByRole("textbox")).toBeTruthy();
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("button", { name: "Notes" }));
    await user.click(await screen.findByRole("button", { name: "Note on this page" }));
    await user.type(within(await screen.findByRole("dialog", { name: "Note" })).getByRole("textbox"), "Read to here");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(puts(backend)).toEqual([expect.objectContaining({ kind: "note", text: "", colour: null, words: "Read to here" })]));
    await waitFor(() => expect(container.querySelector(".reading-corner-note")).toBeTruthy());
    // emptied, it is taken away
    await user.click(container.querySelector(".reading-corner-note")!);
    await user.clear(within(await screen.findByRole("dialog", { name: "Note" })).getByRole("textbox"));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(backend.asked("note_remove")).toHaveLength(1));
  });

  it("says why the notes could not be read", async () => {
    const { user, backend } = await reading();
    backend.notes.faults.set(BOOK, "badNotes");
    await act(async () => void (await backend.emit("notes-changed", [BOOK])));
    await user.click(screen.getByRole("button", { name: "Notes" }));
    expect((await screen.findByRole("alert")).textContent).toContain("The file of this book’s notes (notes.json, in its folder) cannot be read.");
  });
});

describe("a note made in another file of the book", () => {
  it("is found by its text, in another part of it, and drawn there; its own place is not believed", async () => {
    const made: Partial<Note> = { format: "AZW3", cfi: "epubcfi(/6/2!/4/2/1:4)", text: "The harbor-master counted", before: "came back. ", after: " them twice", fraction: 0.45, colour: "blue" };
    const { view, backend } = await reading({ notes: [{ ...made, text: "The harbour-master counted" }], lay: null });
    const page = await show(view, PARTS, 1);
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-blue"]));
    // (found, not written again: the note stays the other file's)
    expect(puts(backend)).toEqual([]);
  });

  it("made in a file since replaced by another of the same format, is checked before it is believed", async () => {
    const first = await reading();
    await first.user.click(within(await select(first.page.doc, "Nobody had lit it")).getByRole("button", { name: "Green highlight" }));
    await waitFor(() => expect(puts(first.backend)).toHaveLength(1));
    const note = puts(first.backend)[0];
    first.unmount();
    resetEngine();
    // the new file has a paragraph more before it
    const parts = [`<p>A new preface, by someone else.</p>${ONE}`, TWO, THREE];
    const { page, view } = await reading({ parts, notes: [note] });
    await waitFor(() => expect(marks(page.drawn)).toEqual(["note-green"]));
    engine.gone = [];
    await first.user.click(screen.getByRole("button", { name: "Notes" }));
    await first.user.click(await screen.findByRole("button", { name: /Nobody had lit it/ }));
    await waitFor(() => expect(engine.gone).toHaveLength(1));
    expect(engine.gone[0]).not.toBe(note.cfi);
    expect(view.resolveCFI(engine.gone[0] as string).anchor!(page.doc)!.toString()).toBe("Nobody had lit it");
  });
});

describe("a page noted in another format of the book", () => {
  const rows = () =>
    within(screen.getByRole("group", { name: "Notes" }))
      .getAllByRole("listitem")
      .map((row) => row.textContent);
  const parts = (view: FakeView) => vi.spyOn(view, "goToFraction");

  it("in a PDF, leads in the EPUB to the same part of the book, and says so; a passage that is not there is still not found", async () => {
    const page: Partial<Note> = { format: "PDF", cfi: "epubcfi(/6/86)", fraction: 0.42, text: "", chapter: null };
    const { user, view, backend } = await reading({
      notes: [
        { ...page, kind: "note", words: "Seen on paper" },
        { ...page, kind: "bookmark", fraction: 0.7 },
        { format: "PDF", text: "a passage that this file does not have at all", fraction: 0.9 },
      ],
    });
    const gone = parts(view);
    await user.click(screen.getByRole("button", { name: "Notes" }));
    await waitFor(() =>
      expect(rows()).toEqual([expect.stringMatching(/^around 42%Seen on paper/), expect.stringMatching(/^Bookmark · around 70%/), expect.stringMatching(/^90%a passage.*Not found in this file/)]),
    );
    expect(screen.getAllByText("Not found in this file")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: /Seen on paper/ }));
    await waitFor(() => expect(gone.mock.calls).toEqual([[0.42]]));
    // (gone to, not written again: its place is the PDF's)
    expect(puts(backend)).toEqual([]);
  });

  it("in an EPUB, leads in the PDF to the page that has the same words, else to the same part of the book", async () => {
    engine.fixed = true;
    const made: Partial<Note> = { format: "EPUB", cfi: "epubcfi(/6/4!/4/2/1:0)", text: "", chapter: "Two" };
    const { user, view } = await reading({
      format: "PDF",
      notes: [
        { ...made, kind: "bookmark", before: "", after: "In the morning the boats came back.", fraction: 0.34 },
        { ...made, kind: "note", before: "", after: "Words this printing left out of it", fraction: 0.5, words: "Which edition?" },
        { ...made, kind: "bookmark", fraction: 0.66 },
      ],
    });
    const gone = parts(view);
    await user.click(screen.getByRole("button", { name: "Notes" }));
    await waitFor(() => expect(rows()).toEqual([expect.stringMatching(/^Bookmark · Two · 34%/), expect.stringMatching(/^Two · around 50%/), expect.stringMatching(/^Bookmark · Two · around 66%/)]));
    expect(screen.queryByText("Not found in this file")).toBeNull();
    await user.click(screen.getByRole("button", { name: /Which edition/ }));
    await waitFor(() => expect(gone.mock.calls).toEqual([[0.5]]));
  });
});

describe("a book whose pages do not flow", () => {
  it("has bookmarks and notes on a page, and says why nothing is highlighted", async () => {
    engine.fixed = true;
    const { user, view, backend, container } = await reading({
      format: "PDF",
      notes: [{ kind: "note", format: "PDF", cfi: "epubcfi(/6/6)", fraction: 0.9, text: "", words: "Blue ink", chapter: null }],
    });
    await act(async () => {
      const at = { fraction: 0.5, cfi: "epubcfi(/6/4)", section: { current: 1, total: 3 } };
      view.lastLocation = at;
      view.dispatchEvent(new CustomEvent("relocate", { detail: at }));
    });
    await user.keyboard("{Control>}b{/Control}");
    await waitFor(() => expect(container.querySelector(".reading-corner-mark")).toBeTruthy());
    expect(puts(backend)).toEqual([expect.objectContaining({ kind: "bookmark", format: "PDF", cfi: "epubcfi(/6/4)", text: "" })]);
    await user.click(screen.getByRole("button", { name: "Notes" }));
    const panel = await screen.findByRole("group", { name: "Notes" });
    expect(within(panel).getByText(/no passage can be highlighted/)).toBeTruthy();
    expect(within(panel).getByRole("button", { name: "Note on this page" })).toBeTruthy();
    // (without a chapter, a place is told by its page)
    expect(within(panel).getByRole("button", { name: /^Page 3 · 90%Blue ink/ })).toBeTruthy();
  });
});

describe("a book's page", () => {
  it("says how many notes the book has, opens it on them, and counts them again when they change", async () => {
    const backend = new Backend(madeUpBooks(24));
    const book = backend.books.find((b) => b.title === "Book 003")!;
    backend.notes.add(book.id, { text: "The lamp" });
    backend.answer("book_file", () => new ArrayBuffer(8));
    backend.answer("book_cover_search", () => ({ covers: [], recommended: null, current: { w: 600, h: 900 }, warnings: [] }));
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books? · /);
    const open = async (title: string) => {
      await user.click(await screen.findByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) }));
      await screen.findByRole("heading", { level: 1, name: title });
    };
    await open("Book 003");
    expect(await screen.findByRole("button", { name: "Notes (1)" })).toBeTruthy();
    backend.notes.add(book.id, { kind: "bookmark" });
    await act(async () => void (await backend.emit("notes-changed", [book.id])));
    await user.click(await screen.findByRole("button", { name: "Notes (2)" }));
    expect(await screen.findByRole("group", { name: "Notes" })).toBeTruthy();
  });
});
