// @vitest-environment jsdom
// What the reader's tools stand on (session RD0 of the audit): a tool is an entry of one list
// (`reader/tools.ts`), and everything it asked for is there with no other file changed. One made
// for this test is put in the list, with a button, a key, a panel read late, a part drawn over the
// page and two things to do with a passage; another is a button that is on or off.
//
// - Its button and its key open its panel, which takes the focus; Escape closes it.
// - It is offered to the books it is for, and to no other.
// - A passage selected in a page shows the small bar, with what the tool offers; with nothing
//   offered, nothing shows; the page turned, Escape or a thing done puts it away.
// - A book is opened at a place given (`readBook`), and one already open goes there.
// - Every tool that has a key is in the list of the keys that Settings shows.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import { BookReader } from "./components/BookReader";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, layPage, resetEngine, viewOf } from "./testing/foliate";
import { SHORTCUTS } from "./keys";
import { DEFAULT_LOOK, type ReadingPlace, type ReadingStart } from "./reading";
import type { Passage, Reader } from "./reader/reader";
import type { ReaderTool } from "./reader/tools";
import { useReadingTabs } from "./useReadingTabs";
import { LibraryEvents } from "./libraryEvents";
import { Lines } from "./lines";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

/** What the tool made for the test was given. */
const given = vi.hoisted(() => ({ passages: [] as { does: string; passage: Passage; reader: Reader }[], over: 0, offered: true }));

vi.mock("./reader/tools", async (original) => {
  const { TOOLS } = await original<typeof import("./reader/tools")>();
  const { late } = await import("./reader/late");
  const Words = ({ reader }: { reader: Reader }) => (
    <button type="button" onClick={() => reader.keep("made", "kept")}>
      {`${reader.book.title}, ${String(reader.kept.made ?? "nothing")}, ${reader.start?.find ?? "no words"}`}
    </button>
  );
  const Over = ({ reader }: { reader: Reader }) => {
    given.over += 1;
    return <output>{`over ${reader.book.title}: ${String(reader.kept.made ?? "nothing")}`}</output>;
  };
  const does = (name: string) => (reader: Reader, passage: Passage) => void given.passages.push({ does: name, passage, reader });
  const made: ReaderTool[] = [
    {
      name: "made",
      label: "reading.read",
      button: "end",
      key: { key: "Y", ctrl: true },
      offered: (reader) => !reader.fixed && given.offered,
      panel: { body: late(async () => ({ default: Words })), className: "reading-look" },
      over: Over,
      passage: [
        { name: "write", label: "reading.paper", does: does("write") },
        { name: "colour", label: "reading.papers.cream", className: "swatch", does: does("colour") },
      ],
    },
    { name: "mark", label: "reading.size", button: "end", key: { key: "b" }, act: (reader) => reader.keep("mark", !reader.kept.mark), on: (reader) => !!reader.kept.mark },
  ];
  return { TOOLS: [...TOOLS, ...made] };
});

beforeEach(() => {
  resetEngine();
  Object.assign(given, { passages: [], over: 0, offered: true });
});
afterEach(() => {
  takeInstalled();
});

/** Book 003 open in the reader alone, at 40 %. */
async function reading(start: ReadingStart | null = null, place: ReadingPlace | null = { format: "EPUB", cfi: "epubcfi(/6/40)", fraction: 0.4 }) {
  const backend = new Backend();
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.install();
  const user = userEvent.setup();
  const onArrived = vi.fn();
  const book = madeUpBooks()[2];
  const nothing = () => {};
  const drawn = (start: ReadingStart | null) => (
    <BookReader
      {...{ book, format: "EPUB", place, start, onArrived, look: DEFAULT_LOOK, wide: false, shown: true }}
      onLook={nothing}
      onPlace={nothing}
      onBookChanged={nothing}
      onWide={nothing}
      onClose={nothing}
    />
  );
  const { container, rerender } = render(drawn(start));
  await screen.findByRole("button", { name: "Next page" });
  return { user, container, view: viewOf(container), onArrived, ask: (start: ReadingStart | null) => rerender(drawn(start)) };
}

/** Selects the first words of a page, as the mouse does: the button down, the words, the button up. */
async function select(doc: Document, words: number, lines = [{ left: 40, top: 300, right: 240, bottom: 320 }]) {
  const text = doc.querySelector("p")!.firstChild!;
  // (jsdom lays no text out: a passage is the lines given, one of them 40 pixels from the page's left and 300 down)
  const { Range } = doc.defaultView as unknown as typeof globalThis;
  Range.prototype.getClientRects = () => lines as unknown as DOMRectList;
  doc.dispatchEvent(new Event("pointerdown"));
  await act(async () => {
    doc.getSelection()!.setBaseAndExtent(text, 0, text, words);
    doc.dispatchEvent(new Event("selectionchange"));
    doc.dispatchEvent(new Event("pointerup"));
  });
}

describe("a tool put in the list", () => {
  it("has its button beside the others, which opens its panel and closes it; the panel has the focus and is given the reader", async () => {
    const { user, container } = await reading();
    const sides = [...container.querySelectorAll(".reading-tools")].map((side) =>
      within(side as HTMLElement)
        .getAllByRole("button")
        .map((button) => button.textContent),
    );
    expect(sides).toEqual([
      ["Contents", "Search"],
      ["Display", "Read", "Text size", "Hide the menu", "Full screen"],
    ]);
    const button = screen.getByRole("button", { name: "Read" });
    expect(button.getAttribute("title")).toBe("Read (Ctrl+Y)");
    expect(button.getAttribute("aria-keyshortcuts")).toBe("Control+Y");

    await user.click(button);
    expect(button.getAttribute("aria-pressed")).toBe("true");
    const panel = screen.getByRole("group", { name: "Read" });
    await waitFor(() => expect(document.activeElement).toBe(panel));
    // what it keeps is there for its panel and for what it draws over the page, and stays once the panel is closed
    await user.click(await within(panel).findByRole("button", { name: "Book 003, nothing, no words" }));
    expect(screen.getByRole("status", { name: "" }).textContent).toBe("over Book 003: kept");
    await user.click(button);
    expect(screen.queryByRole("group", { name: "Read" })).toBeNull();
    expect(screen.getByText("over Book 003: kept")).toBeTruthy();
  });

  it("answers its key, in the window and in the book's own page; Escape closes its panel and gives the focus back", async () => {
    const { user, view } = await reading();
    const doc = layPage(view, "<p>The lamp stood on the sill.</p>");
    const next = screen.getByRole("button", { name: "Next page" });
    next.focus();
    await user.keyboard("{Control>}y{/Control}");
    expect(screen.getByRole("group", { name: "Read" })).toBeTruthy();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("group", { name: "Read" })).toBeNull();
    expect(document.activeElement).toBe(next);

    fireEvent.keyDown(doc.body, { key: "y", ctrlKey: true });
    expect(screen.getByRole("group", { name: "Read" })).toBeTruthy();
    // one panel at a time: another tool's takes its place
    await user.click(screen.getByRole("button", { name: "Display" }));
    expect(screen.queryByRole("group", { name: "Read" })).toBeNull();
    expect(screen.getByRole("group", { name: "Display" })).toBeTruthy();
  });

  it("with no panel does what it does, by its button and by its key, and says whether it is on", async () => {
    const { user } = await reading();
    const button = screen.getByRole("button", { name: "Text size" });
    expect(button.getAttribute("aria-pressed")).toBe("false");
    await user.click(button);
    expect(button.getAttribute("aria-pressed")).toBe("true");
    await user.keyboard("b");
    expect(button.getAttribute("aria-pressed")).toBe("false");
    // (not that key held with another)
    await user.keyboard("{Control>}b{/Control}{Alt>}b{/Alt}");
    expect(button.getAttribute("aria-pressed")).toBe("false");
  });

  it("is offered to the books it is for alone: not to one whose pages do not flow", async () => {
    engine.fixed = true;
    const { user } = await reading();
    expect(screen.queryByRole("button", { name: "Read" })).toBeNull();
    expect(screen.getByRole("button", { name: "Display" })).toBeTruthy();
    await user.keyboard("{Control>}y{/Control}");
    expect(screen.queryByRole("group", { name: "Read" })).toBeNull();
    expect(screen.queryByText(/^over /)).toBeNull();
  });
});

describe("a passage selected in a page", () => {
  it("shows a small bar beside it with what the tools offer; the tool is given the passage and its place", async () => {
    const { user, view } = await reading();
    const doc = layPage(view, "<p>The lamp stood on the sill.</p>", 2);
    expect(screen.queryByRole("toolbar")).toBeNull();
    await select(doc, 8);
    const bar = await screen.findByRole("toolbar", { name: "The lamp" });
    expect(within(bar).getAllByRole("button")).toHaveLength(2);
    // (a thing with a look of its own is named, not written)
    expect(within(bar).getByRole("button", { name: "Cream" }).textContent).toBe("");
    // in the stage of 1,000 by 700 the tests give, a bar as large has no room beside the passage: it
    // stays inside, 8 pixels from the corner
    expect([bar.style.left, bar.style.top]).toEqual(["8px", "8px"]);

    await user.click(within(bar).getByRole("button", { name: "Paper" }));
    expect(given.passages).toHaveLength(1);
    const { does, passage, reader } = given.passages[0];
    expect([does, passage.text, passage.index]).toEqual(["write", "The lamp", 2]);
    expect(passage.box).toEqual({ left: 40, top: 300, right: 240, bottom: 320 });
    expect(reader.view!.getCFI(passage.index, passage.range)).toBe("epubcfi(/6/6)");
    // done: the bar is put away
    expect(screen.queryByRole("toolbar")).toBeNull();
  });

  it("is where the passage shows: not beside the part of it that is on the page before", async () => {
    const { user, view } = await reading();
    const doc = layPage(view, "<p>The lamp stood on the sill.</p>");
    // (a page 600 wide in the middle of the stage: what is left of 200 is hidden)
    Object.assign(view.renderer, { size: 600, sideProp: "width" });
    await select(doc, 8, [
      { left: 20, top: 650, right: 180, bottom: 670 },
      { left: 230, top: 40, right: 500, bottom: 60 },
    ]);
    await user.click(within(await screen.findByRole("toolbar")).getByRole("button", { name: "Paper" }));
    expect(given.passages[0].passage.box).toEqual({ left: 230, top: 40, right: 500, bottom: 60 });
  });

  it("puts the bar away when the page is turned, when nothing is selected any more, and at Escape", async () => {
    const { user, view } = await reading();
    const doc = layPage(view, "<p>The lamp stood on the sill.</p>");
    await select(doc, 8);
    await screen.findByRole("toolbar");
    await act(async () => void (await view.goToFraction(0.5)));
    expect(screen.queryByRole("toolbar")).toBeNull();

    await select(doc, 14);
    await screen.findByRole("toolbar", { name: "The lamp stood" });
    await act(async () => {
      doc.getSelection()!.removeAllRanges();
      doc.dispatchEvent(new Event("selectionchange"));
    });
    expect(screen.queryByRole("toolbar")).toBeNull();

    await select(doc, 8);
    await screen.findByRole("toolbar");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("toolbar")).toBeNull();
  });

  it("shows nothing when no tool offers anything for it", async () => {
    given.offered = false;
    const { view } = await reading();
    const doc = layPage(view, "<p>The lamp stood on the sill.</p>");
    await select(doc, 8);
    await act(async () => void (await new Promise((done) => setTimeout(done, 300))));
    expect(screen.queryByRole("toolbar")).toBeNull();
    expect(document.querySelector(".reading-passage")).toBeNull();
  });
});

describe("a book opened at a place given", () => {
  it("opens there, not where it was left; its words are handed to the tools", async () => {
    const { user, onArrived } = await reading({ href: "two.xhtml#a", fraction: 0.7, find: "the lamp" });
    expect(engine.gone).toEqual(["two.xhtml#a"]);
    expect(engine.work).not.toContain("init");
    expect(engine.work).not.toContain("goToFraction");
    expect(onArrived).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Read" }));
    expect(await screen.findByRole("button", { name: "Book 003, nothing, the lamp" })).toBeTruthy();
  });

  it("opens at the part of the book given when the address is not in the file; with words alone, where it was left", async () => {
    const { container } = await reading({ href: "nowhere", fraction: 0.7 });
    expect(container.querySelector(".reading-percent")?.textContent).toMatch(/^70\s?%$/);
    expect(engine.work).not.toContain("init");
  });

  it("with words alone, opens where it was left", async () => {
    const { container } = await reading({ find: "the lamp" });
    expect(container.querySelector(".reading-percent")?.textContent).toMatch(/^40\s?%$/);
    expect(engine.work).toContain("init");
  });

  it("goes there when it is open already, once for each time it is asked, and stays where it is after", async () => {
    const { container, onArrived, ask } = await reading();
    const percent = () => container.querySelector(".reading-percent")?.textContent;
    const asked = { fraction: 0.7 };
    ask(asked);
    await waitFor(() => expect(percent()).toMatch(/^70\s?%$/));
    expect(onArrived).toHaveBeenCalledTimes(1);
    engine.work = [];
    ask(null);
    ask(null);
    await act(async () => {});
    expect(engine.work).toEqual([]);
    ask({ fraction: 0.2 });
    await waitFor(() => expect(percent()).toMatch(/^20\s?%$/));
    expect(engine.opened).toBe(1);
  });
});

describe("the place a book is asked at, kept by the tabs", () => {
  it("is kept until the reader has gone there, and only when one was asked", () => {
    new Backend().install();
    const [lines, events] = [new Lines(async () => []), new LibraryEvents()];
    const { result } = renderHook(() => useReadingTabs(null, { current: null }, lines, events, () => {}));
    const [, , book] = madeUpBooks();
    act(() => result.current.readBook(book));
    expect(result.current.askedStarts).toEqual({});
    act(() => result.current.readBook(book, { format: "epub" }));
    expect([result.current.askedStarts, result.current.askedFormats]).toEqual([{}, { "uuid-3": "EPUB" }]);
    act(() => result.current.readBook(book, { fraction: 0.7, find: "the lamp" }));
    expect(result.current.askedStarts).toEqual({ "uuid-3": { fraction: 0.7, find: "the lamp" } });
    act(() => result.current.arrived("uuid-3"));
    expect(result.current.askedStarts).toEqual({});
  });
});

describe("the keys of the reader", () => {
  it("are a group of the list Settings shows, and every tool's key is in it", async () => {
    const group = SHORTCUTS.find(({ group }) => group === "shortcuts.groups.reader")!;
    expect(group.list.map(({ does }) => does)).toEqual(expect.arrayContaining(["reading.nextPage", "reading.previousPage", "reading.fullScreen"]));
    const { TOOLS } = await vi.importActual<typeof import("./reader/tools")>("./reader/tools");
    const listed = group.list.flatMap(({ keys }) => keys.map((held) => held.join("+").toLowerCase()));
    for (const { name, key } of TOOLS) if (key) expect(listed, name).toContain([...(key.ctrl ? ["ctrl"] : []), ...(key.shift ? ["shift"] : []), key.key.toLowerCase()].join("+"));
  });
});
