// @vitest-environment jsdom
// What session RD8 of the audit adds to the reader for a book whose pages do not flow (a comic, a
// PDF, an EPUB of pages), on the stand-in for the reading engine (`testing/foliate.ts`; the engine's
// own part is in `fixedLayout.test.ts`): how many pages show, which way they turn, how large they are.
//
// - Each is chosen in "Display", given to the engine, and kept for that book alone.
// - A comic's own details give the direction until one is chosen; the keys and the strips follow it.
// - A page larger than the window is moved by the wheel and the arrows, and turned from its edges.
// - Two fingers spread on a touchpad make it larger as they go (what WebView2 sends for it was measured
//   on 2027-01-02: some thirty small turns of a wheel held with Ctrl, one every 8 ms); pressed with the
//   mouse, a page larger than the window is pulled.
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
import { fitAfter, readBookLook, readMemory, type BookLook, type ReadingLook, type ReadingPlace } from "./reading";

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
  const looks: ReadingLook[] = [];
  function Shown() {
    const [look, setLook] = useState(readMemory(null).look);
    const onLook = (next: ReadingLook) => {
      looks.unshift(next);
      setLook(next);
    };
    const [own, setOwn] = useState(chosen);
    const onOwn = (next: BookLook) => {
      owns.unshift(next);
      setOwn(next);
    };
    return (
      <BookReader
        {...{ book, format, place: null, start: null, look, onLook, own, onOwn, wide: false, shown: true }}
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
  return { user: userEvent.setup(), container, view, given: view.renderer.attributes, owns, looks, places, backend, unmount };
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
  Object.defineProperty(view.renderer, "scrolled", { value: true, configurable: true });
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

describe("two fingers spread on a touchpad", () => {
  const WEBVIEW2 = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36 Edg/159.0.0.0";
  beforeEach(() => void vi.spyOn(navigator, "userAgent", "get").mockReturnValue(WEBVIEW2));
  afterEach(() => void vi.restoreAllMocks());

  /** The gesture as the web view sends it: `times` larger in all, in thirty steps one after the other. */
  const spread = async (on: EventTarget, times: number) => {
    for (let n = 0; n < 30; n++) {
      expect(fireEvent.wheel(on as Element, { deltaY: (-100 * Math.log(times)) / 30, ctrlKey: true })).toBe(false);
      await new Promise((done) => setTimeout(done, 4));
    }
  };

  it("make the page larger as they go, and what is reached is kept once they are still", async () => {
    const { container, view, given, owns } = await reading();
    const doc = layPage(view, "<img>");
    const seen: number[] = [];
    const set = view.renderer.setAttribute.bind(view.renderer);
    view.renderer.setAttribute = (name, value) => {
      if (name === "zoom") seen.push(Number(value));
      set(name, value);
    };
    await spread(doc, 1.6);
    // (no jump: each size a little over the one before)
    expect(seen.length).toBeGreaterThan(5);
    expect(seen.every((size, n) => size > (seen[n - 1] ?? 1) && size / (seen[n - 1] ?? 1) < 1.25)).toBe(true);
    expect(owns).toEqual([]);
    await waitFor(() => expect(owns).toEqual([{ fit: 1.6 }]));
    expect(given.get("zoom")).toBe("1.6");

    // brought together, over the paper around the page too: the whole page, and no smaller
    view.renderer.times = 1.6;
    await spread(container.querySelector(".reading-stage")!, 0.4);
    await waitFor(() => expect(owns[0]).toEqual({ fit: undefined }));
    expect([given.get("zoom"), owns.length]).toEqual(["fit-page", 2]);
    expect(engine.turned).toEqual([]);
  });

  it("lose nothing of it when the web view puts several of its turns together, the page being busy", async () => {
    const { view, owns } = await reading();
    const doc = layPage(view, "<img>");
    fireEvent.wheel(doc, { deltaY: -100 * Math.log(1.1), ctrlKey: true });
    fireEvent.wheel(doc, { deltaY: -100 * Math.log(2), ctrlKey: true });
    await waitFor(() => expect(owns).toEqual([{ fit: 2.2 }]));
  });

  it("are left to the window when it is the window that was made larger", async () => {
    const { view, owns } = await reading();
    const doc = layPage(view, "<img>");
    vi.stubGlobal("visualViewport", { scale: 1.9 });
    expect(fireEvent.wheel(doc, { deltaY: 2, ctrlKey: true })).toBe(true);
    vi.unstubAllGlobals();
    await rest();
    expect([owns, engine.turned]).toEqual([[], []]);
  });

  it("stop at the largest size there is; a notch of the wheel held with Ctrl is still a step", async () => {
    const { view, given, owns } = await reading();
    const doc = layPage(view, "<img>");
    await spread(doc, 9);
    await waitFor(() => expect(owns).toEqual([{ fit: 4 }]));
    view.renderer.times = 1;
    fireEvent.wheel(doc, { deltaY: -100, ctrlKey: true });
    await waitFor(() => expect(given.get("zoom")).toBe("1.25"));
    expect(owns[0]).toEqual({ fit: 1.25 });
  });

  it("make the letters of a book that flows larger, by its own steps", async () => {
    engine.fixed = false;
    const { view, looks } = await reading({ format: "EPUB" });
    const doc = layPage(view, "<p>A page</p>");
    await spread(doc, 1.55);
    await waitFor(() => expect(looks[0]?.size).toBe(170));
    expect(looks.every(({ size }, n) => size % 10 === 0 && size > (looks[n + 1]?.size ?? 110))).toBe(true);
  });

  it("are left to the steps of the wheel where the web view sends no such thing", async () => {
    vi.spyOn(navigator, "userAgent", "get").mockReturnValue("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)");
    const { view, owns } = await reading();
    const doc = layPage(view, "<img>");
    fireEvent.wheel(doc, { deltaY: -4, metaKey: true });
    expect(owns).toEqual([{ fit: 1.25 }]);
  });
});

describe("a page larger than the window, pressed with the mouse", () => {
  /** A page that is moved by its scrolling, as the engine's; `offsetWidth` and the like are 0 in jsdom. */
  const pulled = async (html: string, given: Given = { own: { fit: 2 } }) => {
    const shown = await reading(given);
    larger(shown.view);
    Object.assign(shown.view.renderer, { scrollLeft: 300, scrollTop: 400, clientWidth: 900, clientHeight: 900, getBoundingClientRect: () => new DOMRect(0, 0, 915, 915) });
    return { ...shown, doc: layPage(shown.view, html) };
  };
  const at = ({ renderer }: ReturnType<typeof viewOf>) => {
    const { scrollLeft, scrollTop } = renderer as unknown as HTMLElement;
    return [scrollLeft, scrollTop];
  };
  const mouse = (on: Element, type: string, clientX: number, clientY: number, more: MouseEventInit & { pointerType?: string } = {}) => {
    const { pointerType = "mouse", ...init } = more;
    const event = new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, buttons: type === "pointerup" ? 0 : 1, ...init });
    Object.defineProperty(event, "pointerType", { value: pointerType });
    return on.dispatchEvent(event);
  };

  it("is pulled, and let go of without turning the page", async () => {
    const { doc, view } = await pulled("<img>");
    const img = doc.querySelector("img")!;
    mouse(img, "pointerdown", 500, 500);
    // (the web view would carry the picture away, as it does any other)
    expect(mouse(img, "dragstart", 500, 500)).toBe(false);
    mouse(img, "pointermove", 498, 501);
    expect(at(view)).toEqual([300, 400]);
    mouse(img, "pointermove", 450, 470);
    expect(at(view)).toEqual([350, 430]);
    mouse(img, "pointermove", 20, 560);
    expect(at(view)).toEqual([780, 340]);
    mouse(img, "pointerup", 20, 560);
    fireEvent.click(img, { clientX: 20, clientY: 560 });
    expect(engine.turned).toEqual([]);
    mouse(img, "pointermove", 300, 300, { buttons: 0 });
    expect(at(view)).toEqual([780, 340]);
    // a click that pulled nothing turns the page, as before (the page is 1,024 wide here)
    vi.spyOn(document.querySelector(".reading-page")!, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 900, 900));
    mouse(img, "pointerdown", 20, 560);
    mouse(img, "pointerup", 21, 560);
    fireEvent.click(img, { clientX: 21, clientY: 560 });
    expect(engine.turned).toEqual(["prev"]);
  });

  it("leaves the words of a PDF to be selected, its links to be followed, and its own bars", async () => {
    const { doc, view, container } = await pulled(`<div class="textLayer"><span>Some words</span></div><a href="https://x.test"><b></b></a>`, { format: "PDF", own: { fit: 2 } });
    for (const on of [doc.querySelector("span")!, doc.querySelector("b")!]) {
      mouse(on, "pointerdown", 500, 500);
      expect(mouse(on, "selectstart", 500, 500)).toBe(true);
      mouse(on, "pointermove", 400, 400);
      mouse(on, "pointerup", 400, 400);
    }
    const bar = container.querySelector("foliate-view, .reading-page > *") ?? container.querySelector(".reading-page")!;
    mouse(bar, "pointerdown", 910, 300);
    mouse(bar, "pointermove", 910, 500);
    mouse(bar, "pointerup", 910, 500);
    expect(at(view)).toEqual([300, 400]);
    // beside the words, and on the paper around the page, it is pulled, and no word is selected
    for (const [n, on] of [doc.querySelector(".textLayer")!, bar].entries()) {
      mouse(on, "pointerdown", 500, 500);
      expect(mouse(on, "selectstart", 500, 500)).toBe(false);
      mouse(on, "pointermove", 490, 480);
      mouse(on, "pointerup", 490, 480);
      expect(at(view)).toEqual([310 + 10 * n, 420 + 20 * n]);
    }
  });

  it("is not pulled by a finger, by another button, nor when it is no larger than the window", async () => {
    const { doc, view } = await pulled("<img>");
    const img = doc.querySelector("img")!;
    for (const more of [{ pointerType: "touch" }, { button: 2, buttons: 2 }]) {
      mouse(img, "pointerdown", 500, 500, more);
      mouse(img, "pointermove", 400, 400, more);
      mouse(img, "pointerup", 400, 400, more);
    }
    Object.defineProperty(view.renderer, "scrolled", { value: false, configurable: true });
    mouse(img, "pointerdown", 500, 500);
    expect(mouse(img, "dragstart", 500, 500)).toBe(true);
    mouse(img, "pointermove", 400, 400);
    expect(at(view)).toEqual([300, 400]);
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
