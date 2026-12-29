// @vitest-environment jsdom
// "Search" in the book being read (session RD2 of the audit), on the stand-in of the engine: what
// the engine finds is given by each test (`finds`). The engine's own search is in
// `bookSearch.test.ts`.
//
// - Ctrl+F opens it on its box; the places found are listed by chapter, with the words around.
// - A place pressed is gone to, and the panel stays; Enter goes to the next one.
// - "Stop" stops it and keeps what was found; a new search stops the one before.
// - Closed, it takes its marks off the page; opened again it has the last words.
// - Not offered for a comic. "Nothing found" is said, and a search that fails.
// - `readBook(book, { find })` opens it with the words and goes to the first place at or after the
//   one given, else the last before it.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import { BookReader } from "./components/BookReader";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, resetEngine, viewOf, type FakeView } from "./testing/foliate";
import { DEFAULT_LOOK, type ReadingStart } from "./reading";
import type { SearchAnswer, SearchOptions } from "./vendor/foliate-js/view.js";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

const place = (part: number, n: number, match = "lamp", label = `Chapter ${part}`) => ({
  cfi: `epubcfi(/6/${part * 2}!/4/${n * 2}/1:4)`,
  label,
  excerpt: { pre: "the ", match, post: ` stood ${part}.${n}` },
});
const chapter = (part: number, count: number, label?: string): SearchAnswer => ({
  index: part - 1,
  label: `Chapter ${part}`,
  subitems: Array.from({ length: count }, (_, n) => place(part, n + 1, "lamp", label)),
});

/** What the engine was asked, search after search, and how often it was told to forget. */
let asked: SearchOptions[] = [];
let cleared = 0;

/** Has the engine answer that to every search; `wait` holds it after the first answer until it is let go. */
function finds(view: FakeView, answers: SearchAnswer[], wait?: Promise<void>) {
  Object.assign(view, {
    clearSearch: () => void (cleared += 1),
    search: async function* (options: SearchOptions) {
      asked.push(options);
      for (const [n, answer] of answers.entries()) {
        if (n === 1) await wait;
        yield answer;
      }
      yield "done" as const;
    },
  });
}

beforeEach(() => {
  resetEngine();
  asked = [];
  cleared = 0;
});
afterEach(() => {
  takeInstalled();
  vi.restoreAllMocks();
});

async function reading({ start = null, format = "EPUB", before }: { start?: ReadingStart | null; format?: string; before?: (view: FakeView) => void } = {}) {
  const backend = new Backend();
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.install();
  const user = userEvent.setup();
  const nothing = () => {};
  // (the view is made while the book opens: what it answers is set as soon as it is there)
  if (before) {
    const create = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation(((name: string, options?: ElementCreationOptions) => {
      const element = create(name, options);
      if (name === "foliate-view") before(element as unknown as FakeView);
      return element;
    }) as typeof document.createElement);
  }
  const drawn = (start: ReadingStart | null) => (
    <BookReader
      {...{ book: madeUpBooks()[2], format, place: { format, cfi: "epubcfi(/6/40)", fraction: 0.4 }, start, look: DEFAULT_LOOK, wide: false, shown: true }}
      onArrived={nothing}
      onLook={nothing}
      onPlace={nothing}
      onBookChanged={nothing}
      onWide={nothing}
      onClose={nothing}
    />
  );
  const { container, rerender } = render(drawn(start));
  await screen.findByRole("button", { name: "Next page" });
  return { user, container, view: viewOf(container), ask: (start: ReadingStart | null) => rerender(drawn(start)) };
}

const panel = () => screen.getByRole("group", { name: "Search" });
const box = () => within(panel()).getByRole("searchbox", { name: "Words to find in this book" });
const status = () => within(panel()).getByRole("status").textContent;
const listed = () => [...panel().querySelectorAll("section")].map((group) => [group.querySelector("h3")!.textContent, ...[...group.querySelectorAll("li")].map((line) => line.textContent)]);
const shown = () => panel().querySelector("[aria-current]")?.textContent ?? null;

describe("searching in the book being read", () => {
  it("opens on its box with Ctrl+F, and lists the places by chapter with the words around", async () => {
    const { user, view } = await reading();
    finds(view, [{ progress: 0.5 }, chapter(1, 2), chapter(4, 1), { progress: 1 }]);
    await user.keyboard("{Control>}f{/Control}");
    await waitFor(() => expect(document.activeElement).toBe(box()));
    await user.keyboard(" the  lamp {Enter}");
    await waitFor(() => expect(status()).toBe("Places found: 3"));
    expect(asked).toHaveLength(1);
    expect(asked[0]).toMatchObject({ query: "the  lamp", matchWholeWords: false, matchCase: false });
    expect(listed()).toEqual([
      ["Chapter 1", "the lamp stood 1.1", "the lamp stood 1.2"],
      ["Chapter 4", "the lamp stood 4.1"],
    ]);
    expect(panel().querySelectorAll("mark")).toHaveLength(3);
    // nothing was gone to by itself
    expect(engine.gone).toEqual([]);
  });

  it("goes to a place pressed and stays open; Enter goes to the next, Shift+Enter back, round at the end", async () => {
    const { user, view } = await reading();
    finds(view, [chapter(1, 1), chapter(4, 1)]);
    await user.keyboard("{Control>}f{/Control}");
    await user.type(box(), "lamp{Enter}");
    await waitFor(() => expect(status()).toBe("Places found: 2"));
    await user.click(screen.getByRole("button", { name: "the lamp stood 4.1" }));
    expect(engine.gone).toEqual(["epubcfi(/6/8!/4/2/1:4)"]);
    expect(shown()).toBe("the lamp stood 4.1");
    expect(panel().textContent).toContain("2 of 2");
    await user.click(box());
    await user.keyboard("{Enter}");
    expect(shown()).toBe("the lamp stood 1.1");
    await user.keyboard("{Shift>}{Enter}{/Shift}");
    expect(shown()).toBe("the lamp stood 4.1");
    expect(asked).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Next place" }));
    expect(shown()).toBe("the lamp stood 1.1");
  });

  it("asks for whole words and for the same capitals, and looks again when a switch is turned", async () => {
    const { user, view } = await reading();
    finds(view, [chapter(1, 1)]);
    await user.keyboard("{Control>}f{/Control}");
    await user.click(within(panel()).getByRole("button", { name: "Whole words" }));
    expect(asked).toEqual([]);
    await user.type(box(), "Lamp{Enter}");
    await waitFor(() => expect(asked).toHaveLength(1));
    await user.click(within(panel()).getByRole("button", { name: "Match capitals" }));
    await waitFor(() => expect(asked).toHaveLength(2));
    expect(asked.map(({ matchWholeWords, matchCase }) => [matchWholeWords, matchCase])).toEqual([
      [true, false],
      [true, true],
    ]);
  });

  it("stops when asked, and keeps what was found", async () => {
    let letGo = () => {};
    const { user, view } = await reading();
    finds(view, [chapter(1, 1), chapter(4, 1)], new Promise<void>((go) => (letGo = go)));
    // (each answer hands the window back)
    vi.spyOn(performance, "now").mockImplementation(
      (
        (n = 0) =>
        () =>
          (n += 1000)
      )(),
    );
    await user.keyboard("{Control>}f{/Control}");
    await user.type(box(), "lamp{Enter}");
    expect(status()).toBe("Searching…");
    expect(within(panel()).getByRole("progressbar", { name: "Searching…" })).toBeTruthy();
    await user.click(within(panel()).getByRole("button", { name: "Stop" }));
    expect(status()).toMatch(/^Stopped\. Places found so far: /);
    await act(async () => letGo());
    expect(listed().flat()).not.toContain("Chapter 4");
    expect(within(panel()).queryByRole("progressbar")).toBeNull();
  });

  it("says when nothing is found, and when the search fails", async () => {
    const { user, view } = await reading();
    finds(view, [{ progress: 1 }]);
    await user.keyboard("{Control>}f{/Control}");
    await user.type(box(), "whale{Enter}");
    await waitFor(() => expect(status()).toBe("Nothing found."));
    Object.assign(view, {
      // eslint-disable-next-line require-yield -- it fails before it finds anything
      search: async function* () {
        throw new Error("a damaged chapter");
      },
    });
    await user.type(box(), "s{Enter}");
    await waitFor(() => expect(status()).toBe("The search could not go through the whole book."));
    expect(within(panel()).queryByRole("progressbar")).toBeNull();
  });

  it("lists five hundred places at most, and says there are more", async () => {
    const { user, view } = await reading();
    finds(view, [chapter(1, 400), chapter(2, 400), chapter(3, 400)]);
    await user.keyboard("{Control>}f{/Control}");
    await user.type(box(), "a{Enter}");
    await waitFor(() => expect(status()).toMatch(/^500 places shown, and there are more/));
    expect(panel().querySelectorAll("li")).toHaveLength(500);
  });

  it("closed by Escape from its box, takes the marks off the page; opened again, has the last words", async () => {
    const { user, view } = await reading();
    finds(view, [chapter(1, 1)]);
    const opener = screen.getByRole("button", { name: "Search" });
    await user.click(opener);
    await user.type(box(), "lamp{Enter}");
    await waitFor(() => expect(status()).toBe("Places found: 1"));
    const before = cleared;
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("group", { name: "Search" })).toBeNull();
    expect(cleared).toBe(before + 1);
    expect(document.activeElement).toBe(opener);
    await user.click(opener);
    expect(box()).toHaveProperty("value", "lamp");
    expect(asked).toHaveLength(1);
    await user.click(within(panel()).getByRole("button", { name: "Close the search" }));
    expect(screen.queryByRole("group", { name: "Search" })).toBeNull();
  });

  it("leaves the page its wheel, and keeps its own", async () => {
    const { user, container } = await reading();
    await user.keyboard("{Control>}f{/Control}");
    expect(container.querySelector(".reading-shade")).toBeNull();
    fireEvent.wheel(box(), { deltaY: 100 });
    expect(engine.turned).toEqual([]);
    fireEvent.wheel(container.querySelector(".reading-page")!, { deltaY: 100 });
    expect(engine.turned).toEqual(["next"]);
  });

  it("names the pages of a book without contents, and is offered for a PDF but not for a comic", async () => {
    engine.fixed = true;
    const { user, view } = await reading({ format: "PDF" });
    finds(view, [chapter(3, 1, ""), chapter(4, 1, "")]);
    Object.assign(view, { resolveCFI: () => ({ index: 0 }) });
    await user.keyboard("{Control>}f{/Control}");
    await user.type(box(), "lamp{Enter}");
    await waitFor(() => expect(listed().map(([name]) => name)).toEqual(["Page 3", "Page 4"]));
  });

  it("is not offered for a comic", async () => {
    engine.fixed = true;
    const { user } = await reading({ format: "CBZ" });
    expect(screen.queryByRole("button", { name: "Search" })).toBeNull();
    await user.keyboard("{Control>}f{/Control}");
    expect(screen.queryByRole("group", { name: "Search" })).toBeNull();
  });
});

describe("a book opened at words", () => {
  const four = [chapter(1, 1), chapter(20, 2), chapter(30, 1)];

  it("opens the search with them, and goes to the first place at or after the one given", async () => {
    // (the stand-in is at `/6/70` once gone to seven tenths of the book)
    const { view } = await reading({ start: { fraction: 0.7, find: " the\n lamp " }, before: (view) => finds(view, [...four, chapter(35, 2), chapter(40, 1)]) });
    await waitFor(() => expect(shown()).toBe("the lamp stood 35.1"));
    expect(box()).toHaveProperty("value", "the lamp");
    expect(asked).toHaveLength(1);
    expect(engine.gone).toEqual(["epubcfi(/6/70!/4/2/1:4)"]);
    // the keys stay the page's
    expect(panel().contains(document.activeElement)).toBe(false);
    expect(view.lastLocation).toBeTruthy();
  });

  it("goes to the last place before it when there is none after", async () => {
    await reading({ start: { fraction: 0.7, find: "lamp" }, before: (view) => finds(view, four) });
    await waitFor(() => expect(shown()).toBe("the lamp stood 30.1"));
  });

  it("finds the place in a book where the words come a thousand times before it", async () => {
    await reading({ start: { fraction: 0.7, find: "a" }, before: (view) => finds(view, [chapter(1, 400), chapter(2, 400), chapter(3, 400), chapter(36, 3), chapter(37, 400)]) });
    await waitFor(() => expect(shown()).toBe("the lamp stood 36.1"));
    expect(panel().querySelectorAll("li").length).toBeLessThanOrEqual(500);
  });

  it("looks for others when it is open already, once the place given is reached", async () => {
    const { view, ask } = await reading({ before: (view) => finds(view, [...four, chapter(45, 1)]) });
    expect(screen.queryByRole("group", { name: "Search" })).toBeNull();
    const asking = { fraction: 0.8, find: "lamp" };
    ask(asking);
    await waitFor(() => expect(shown()).toBe("the lamp stood 45.1"));
    ask(null);
    ask({ fraction: 0.1, find: "sill" });
    await waitFor(() => expect(asked.map(({ query }) => query)).toEqual(["lamp", "sill"]));
    await waitFor(() => expect(shown()).toBe("the lamp stood 20.1"));
    expect(view.lastLocation).toBeTruthy();
  });
});
