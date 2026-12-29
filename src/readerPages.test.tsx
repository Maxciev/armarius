// @vitest-environment jsdom
// What session RD8 of the audit adds to the reader for a book whose pages do not flow (a comic, a
// PDF, an EPUB of pages), on the stand-in for the reading engine (`testing/foliate.ts`; the engine's
// own part is in `fixedLayout.test.ts`): how many pages show, which way they turn, how large they are.
//
// - Each is chosen in "Display", given to the engine, and kept for that book alone.
// - A comic's own details give the direction until one is chosen; the keys and the strips follow it.
// - A page larger than the window is moved by the wheel and the arrows, and turned from its edges.
// - The foot counts the two pages shown, and a comic read to its last two is read.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import "./i18n";
import { BookReader } from "./components/BookReader";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, layPage, resetEngine, viewOf } from "./testing/foliate";
import { fitAfter, readBookLook, readMemory, type BookLook, type ReadingPlace } from "./reading";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

beforeEach(() => {
  resetEngine();
  engine.fixed = true;
});
afterEach(() => {
  cleanup();
  takeInstalled();
});

interface Given {
  format?: string;
  own?: BookLook;
  /** What the comic's details say (`reading_hints`); an error when they cannot be read. */
  hint?: "ltr" | "rtl" | null | Error;
}

async function reading({ format = "CBZ", own: chosen = {}, hint = null }: Given = {}) {
  const backend = new Backend();
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.answer("reading_hints", () => {
    if (hint instanceof Error) throw hint;
    return { direction: hint };
  });
  const book = madeUpBooks()[2];
  backend.answer("book_mark_reading", ({ percent }) => ({ ...book, read: Number(percent) >= 99 ? "read" : "reading" }));
  backend.install();
  const owns: BookLook[] = [];
  const places: ReadingPlace[] = [];
  const nothing = () => {};
  const look = readMemory(null).look;
  function Shown() {
    const [own, setOwn] = useState(chosen);
    const onOwn = (next: BookLook) => {
      owns.unshift(next);
      setOwn(next);
    };
    return (
      <BookReader
        {...{ book, format, place: null, start: null, look, own, onOwn, wide: false, shown: true }}
        onLook={nothing}
        onArrived={nothing}
        onPlace={(place) => places.unshift(place)}
        onBookChanged={nothing}
        onWide={nothing}
        onClose={nothing}
      />
    );
  }
  const { container, unmount } = render(<Shown />);
  await waitFor(() => expect(container.querySelector<HTMLInputElement>(".reading-progress")!.disabled).toBe(false));
  const view = viewOf(container);
  return { user: userEvent.setup(), container, view, given: view.renderer.attributes, owns, places, backend, unmount };
}

const open = (user: ReturnType<typeof userEvent.setup>) => user.click(screen.getByRole("button", { name: "Display" }));
const choice = (group: string, name: string) => within(screen.getByRole("radiogroup", { name: group })).getByRole("radio", { name });
const checked = (group: string) =>
  within(screen.getByRole("radiogroup", { name: group }))
    .getAllByRole("radio")
    .filter((radio) => radio.getAttribute("aria-checked") === "true")
    .map((radio) => radio.textContent);
/** The last thing the engine was asked to turn. */
const last = () => engine.turned[engine.turned.length - 1];
/** The wheel left alone long enough for what it does next to be another gesture. */
const rest = () => new Promise((done) => setTimeout(done, 230));
/** The page is larger than the window: 900 of its 2,000 pixels show; `aside`: how many times it can be moved each way. */
function larger(view: ReturnType<typeof viewOf>, aside = { left: 0, right: 0 }) {
  Object.defineProperty(view.renderer, "scrolled", { value: true });
  Object.assign(view.renderer, { size: 900, viewSize: 2000, start: 0, aside: (to: "left" | "right") => aside[to]-- > 0 });
}

describe("Display, in a book whose pages do not flow", () => {
  it("gives one page, two, or as the window allows, kept for this book alone", async () => {
    const { user, given, owns } = await reading();
    // (nothing chosen: nothing asked of the engine, which shows the book as it always did)
    expect([given.get("spread"), given.get("direction"), given.get("zoom")]).toEqual([undefined, undefined, undefined]);
    await open(user);
    expect(checked("Pages")).toEqual(["As the window allows"]);
    for (const [name, pages, spread] of [
      ["Two pages", "two", "both"],
      ["One page", "one", "none"],
      ["As the window allows", "auto", "auto"],
    ]) {
      await user.click(choice("Pages", name));
      expect([owns[0], given.get("spread"), checked("Pages")]).toEqual([{ pages }, spread, [name]]);
    }
    // what is for the text of a book is not offered
    expect(screen.queryByRole("radiogroup", { name: "Typeface" })).toBeNull();
    expect(screen.queryByText("Text size")).toBeNull();
  });

  it("says what the book does until something is chosen", async () => {
    engine.book = { rendition: { layout: "pre-paginated", spread: "none" } };
    const { user } = await reading({ format: "EPUB" });
    await open(user);
    expect([checked("Pages"), checked("Direction"), checked("Page size")]).toEqual([["One page"], ["Left to right"], ["Whole page"]]);
  });

  it("makes the page as wide as the window, or larger by steps, and whole again", async () => {
    const { user, view, given, owns } = await reading({ format: "PDF", own: { pages: "one" } });
    await open(user);
    const [smaller, greater] = [screen.getByRole("button", { name: "Smaller" }), screen.getByRole("button", { name: "Larger" })];
    expect([checked("Page size"), smaller.hasAttribute("disabled")]).toEqual([["Whole page"], true]);
    await user.click(greater);
    await user.click(greater);
    expect([owns[0], given.get("zoom")]).toEqual([{ pages: "one", fit: 1.5 }, "1.5"]);
    expect(screen.getByText("150%")).toBeTruthy();
    expect(checked("Page size")).toEqual([]);

    await user.click(choice("Page size", "Full width"));
    expect([owns[0], given.get("zoom"), checked("Page size")]).toEqual([{ pages: "one", fit: "width" }, "fit-width", ["Full width"]]);
    // larger, from as wide as the window makes it
    view.renderer.times = 2.2;
    await user.click(greater);
    expect(owns[0].fit).toBe(2.5);
    for (let i = 0; i < 2; i++) await user.click(greater);
    expect([owns[0].fit, greater.hasAttribute("disabled")]).toEqual([4, true]);
    await user.click(choice("Page size", "Whole page"));
    expect([owns[0].fit, given.get("zoom")]).toEqual([undefined, "fit-page"]);
  });

  it("is not in a book whose pages flow, which asks nothing of the kind", async () => {
    engine.fixed = false;
    const { user, given, backend } = await reading({ format: "EPUB", own: { pages: "two", direction: "rtl", fit: 2 } });
    await open(user);
    expect(screen.queryByRole("radiogroup", { name: "Direction" })).toBeNull();
    expect([given.get("spread"), given.get("direction"), given.get("zoom")]).toEqual([undefined, undefined, undefined]);
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(engine.turned).toEqual(["next"]);
    expect(backend.asked("reading_hints")).toEqual([]);
  });
});

describe("the direction of a comic", () => {
  it("is its own details', until one is chosen; the keys and the strips are swapped", async () => {
    const { user, given, owns, backend } = await reading({ hint: "rtl" });
    expect(backend.asked("reading_hints")).toEqual([{ id: 3, format: "CBZ" }]);
    expect(given.get("direction")).toBe("rtl");
    // (given before the first page is asked for: it is laid out once)
    expect(engine.work.indexOf("layout direction")).toBeLessThan(engine.work.indexOf("init"));
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(engine.turned).toEqual(["next", "prev"]);
    const [left, right] = [".reading-turn-left", ".reading-turn-right"].map((strip) => document.querySelector<HTMLElement>(strip)!);
    expect([left.getAttribute("aria-label"), right.getAttribute("aria-label")]).toEqual(["Next page", "Previous page"]);
    await user.click(left);
    expect(engine.turned).toEqual(["next", "prev", "next"]);
    // (the keys that go on go on, whichever way it turns)
    fireEvent.keyDown(window, { key: "PageDown" });
    expect(last()).toBe("next");

    await open(user);
    expect(checked("Direction")).toEqual(["Right to left"]);
    await user.click(choice("Direction", "Left to right"));
    expect([owns[0], given.get("direction"), left.getAttribute("aria-label")]).toEqual([{ direction: "ltr" }, "ltr", "Previous page"]);
    await user.click(screen.getByRole("button", { name: "Display" }));
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(last()).toBe("prev");
  });

  it("is the one chosen, whatever its details say", async () => {
    const { given } = await reading({ hint: "ltr", own: { direction: "rtl" } });
    expect(given.get("direction")).toBe("rtl");
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(engine.turned).toEqual(["next"]);
  });

  it("is from left to right when its details cannot be read, and the comic opens", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    const { given } = await reading({ format: "CBR", hint: new Error("damaged") });
    expect(given.get("direction")).toBeUndefined();
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(engine.turned).toEqual(["next"]);
  });
});

describe("a page made larger", () => {
  it("by Ctrl and the wheel, a step a notch; Ctrl+0 shows the whole page again, on a French keyboard too", async () => {
    const { container, view, given, owns } = await reading({ format: "PDF" });
    const doc = layPage(view, "<p>A page</p>");
    const zoom = async (on: EventTarget, deltaY: number) => {
      await new Promise((done) => setTimeout(done, 130));
      expect(fireEvent.wheel(on as Element, { deltaY, ctrlKey: true })).toBe(false);
      view.renderer.times = Number(given.get("zoom")) || 1;
    };
    await zoom(container.querySelector(".reading-stage")!, 100);
    expect(owns).toEqual([]);
    await zoom(container.querySelector(".reading-stage")!, -100);
    await zoom(doc, -100);
    expect([owns.map(({ fit }) => fit), given.get("zoom")]).toEqual([[1.5, 1.25], "1.5"]);
    await zoom(doc, 100);
    await zoom(doc, 100);
    expect([owns[0].fit, given.get("zoom")]).toEqual([undefined, "fit-page"]);
    expect(engine.turned).toEqual([]);

    for (const key of [
      { key: "0", code: "Digit0" },
      { key: "à", code: "Digit0" },
      { key: "0", code: "Numpad0" },
    ]) {
      await zoom(doc, -100);
      expect(given.get("zoom")).toBe("1.25");
      fireEvent.keyDown(doc, { ...key, ctrlKey: true });
      expect(given.get("zoom")).toBe("fit-page");
      view.renderer.times = 1;
    }
  });

  it("is moved by the wheel, which turns it from its foot by another gesture", async () => {
    const { container, view } = await reading({ own: { fit: 2 } });
    larger(view);
    const doc = layPage(view, "<img>");
    for (const target of [container.querySelector(".reading-stage")!, doc]) expect(fireEvent.wheel(target, { deltaY: 120 })).toBe(true);
    expect(engine.turned).toEqual([]);
    view.renderer.start = 1100;
    fireEvent.wheel(doc, { deltaY: 120 });
    expect(engine.turned).toEqual([]);
    await rest();
    fireEvent.wheel(doc, { deltaY: 120 });
    fireEvent.wheel(doc, { deltaY: 120 });
    expect(engine.turned).toEqual(["next 792"]);
  });

  it("is moved by the arrows, then turned; an arrow kept down stops at its edge", async () => {
    const { user, view } = await reading({ own: { fit: 2 } });
    larger(view, { left: 0, right: 2 });
    fireEvent.keyDown(window, { key: "ArrowRight" });
    fireEvent.keyDown(window, { key: "ArrowRight", repeat: true });
    fireEvent.keyDown(window, { key: "ArrowRight", repeat: true });
    expect(engine.turned).toEqual([]);
    fireEvent.keyDown(window, { key: "ArrowRight" });
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(engine.turned).toEqual(["next", "prev"]);

    engine.turned = [];
    fireEvent.keyDown(window, { key: "ArrowDown" });
    fireEvent.keyDown(window, { key: " " });
    view.renderer.start = 1100;
    fireEvent.keyDown(window, { key: "ArrowDown", repeat: true });
    expect(engine.turned).toEqual(["next 80", "next 792"]);
    // the strips turn it wherever it is
    view.renderer.start = 300;
    await user.click(screen.getByRole("button", { name: "Next page" }));
    expect(last()).toBe("next");
  });

  it("a click by an edge is found where it is, on a page drawn smaller than it is", async () => {
    const { container, view } = await reading();
    const doc = layPage(view, "<img>");
    const frame = doc.defaultView!.frameElement as HTMLElement;
    // (a scan of 3,000 points shown on 800 pixels, in the middle of 1,200)
    Object.defineProperty(frame, "offsetWidth", { value: 3000 });
    frame.getBoundingClientRect = () => new DOMRect(200, 0, 800, 800);
    container.querySelector(".reading-page")!.getBoundingClientRect = () => new DOMRect(0, 0, 1200, 800);
    fireEvent.click(doc.querySelector("img")!, { clientX: 1500 });
    expect(engine.turned).toEqual([]);
    fireEvent.click(doc.querySelector("img")!, { clientX: 2900 });
    expect(engine.turned).toEqual(["next"]);
  });
});

describe("two pages shown", () => {
  const at = (view: ReturnType<typeof viewOf>, current: number, last: number | undefined, fraction: number) =>
    act(() => void view.dispatchEvent(new CustomEvent("relocate", { detail: { fraction, cfi: `epubcfi(/6/${current})`, section: { current, last, total: 24 } } })));

  it("are both counted at the foot", async () => {
    const { container, view } = await reading();
    const foot = () => container.querySelector(".reading-chapter")!.textContent;
    at(view, 1, 2, 3 / 24);
    expect(foot()).toBe("2–3 / 24");
    at(view, 3, undefined, 4 / 24);
    expect(foot()).toBe("4 / 24");
  });

  it("a comic of a few pages is read once each was turned, two at a time; one looked into is not", async () => {
    const few = async (pages: [number, number | undefined][]) => {
      const { view, backend, unmount } = await reading();
      const show = (current: number, last?: number) =>
        act(() => void view.dispatchEvent(new CustomEvent("relocate", { detail: { fraction: ((last ?? current) + 1) / 7, cfi: `epubcfi(/6/${current})`, section: { current, last, total: 7 } } })));
      show(0);
      for (const [current, last] of pages) {
        fireEvent.keyDown(window, { key: "PageDown" });
        show(current, last);
      }
      unmount();
      return backend.asked("book_mark_reading");
    };
    const all: [number, number | undefined][] = [
      [1, 2],
      [3, 4],
      [5, 6],
    ];
    expect(await few(all)).toEqual([{ id: 3, percent: 100 }]);
    expect(await few(all.slice(0, 2))).toEqual([]);
    expect(await few([])).toEqual([]);
  });

  it("the last two mark the comic as read", async () => {
    const { view, backend, unmount } = await reading();
    for (let i = 0; i < 10; i++) fireEvent.keyDown(window, { key: "PageDown" });
    at(view, 22, 23, 1);
    unmount();
    expect(backend.asked("book_mark_reading")).toEqual([{ id: 3, percent: 100 }]);
  });
});

describe("a book of pictures that does not say so", () => {
  const picture = async () =>
    new DOMParser().parseFromString(
      `<html xmlns="http://www.w3.org/1999/xhtml"><head><meta name="viewport" content="width=800, height=1200"/></head><body><img src="1.jpg"/></body></html>`,
      "application/xhtml+xml",
    );

  it.each(["AZW3", "EPUB"])("is one page a screen in an %s", async (format) => {
    engine.fixed = false;
    engine.book = { sections: [{ createDocument: picture }, { createDocument: picture }], rendition: { layout: "reflowable" } };
    const { user, view } = await reading({ format });
    expect(view.isFixedLayout).toBe(true);
    await open(user);
    expect(checked("Pages")).toEqual(["One page"]);
  });
});

describe("what was chosen for a book", () => {
  it("is read again as it was kept, and what is not known is left out", () => {
    const books = { a: { pages: "two", direction: "rtl", fit: "width" }, b: { fit: 1.75 }, c: { pages: "four", direction: 3, fit: "page" }, d: null, e: { fit: 40 }, f: { fit: 0.5 } };
    expect(readMemory({ books }).books).toEqual({ a: books.a, b: books.b, c: {}, d: {}, e: { fit: 4 }, f: {} });
    expect(readMemory({ books: 3 }).books).toEqual({});
    expect(readBookLook(undefined)).toEqual({});
  });

  it("grows and shrinks by steps, from any size", () => {
    expect([fitAfter(1, 1), fitAfter(1.25, 1), fitAfter(2.2, 1), fitAfter(4, 1)]).toEqual([1.25, 1.5, 2.5, 4]);
    expect([fitAfter(1.25, -1), fitAfter(1.5, -1), fitAfter(2.2, -1), fitAfter(1, -1)]).toEqual([undefined, 1.25, 2, undefined]);
  });
});
