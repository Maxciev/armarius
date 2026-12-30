// @vitest-environment jsdom
// What session RD6 of the audit adds to the panel "Display", on the stand-in for the reading engine
// (`testing/foliate.ts`): a chapter scrolled, the text justified or not, a typeface of the computer.
//
// - Each is chosen in the panel, kept with the rest of the look, and given to the engine.
// - Scrolled: the wheel no longer turns the page but at a chapter's end, by another gesture; the
//   keys scroll; the strips at the sides and a click by an edge are off; what is scrolled counts as
//   read.
// - Not justified: neither what Armarius justifies nor what the book does.
// - A typeface the computer does not have is said, and the book's own is shown.
// - A look saved by Armarius 0.9.3 is read as it was.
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
import { cleanMarkup, justifyByChoice } from "./bookGuard.js";
import { readLook, typefaceName, type ReadingLook } from "./reading";
import { pageStyles } from "./readingPage";
import { forgetTypefaces } from "./systemTypefaces";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

/** The typefaces of the computer of these tests; the letters of each have a width of their own. */
const HAS = ["Georgia", "Gill Sans"];
const pen = {
  font: "",
  measureText() {
    const names = [...this.font.matchAll(/"([^"]+)"|(monospace|sans-serif|serif)/g)].map(([, own, other]) => own ?? other);
    const drawn = names.find((name) => HAS.includes(name) || /^(monospace|sans-serif|serif)$/.test(name)) ?? "";
    return { width: drawn.length };
  },
};

beforeEach(() => {
  resetEngine();
  forgetTypefaces();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(pen as unknown as CanvasRenderingContext2D);
});
afterEach(() => {
  cleanup();
  takeInstalled();
  vi.restoreAllMocks();
});

/** As `reading_memory` gave it with Armarius 0.9.3. */
const SAVED_BY_093 = { paper: "cream", size: 130, font: "garamond", pages: 2, numbers: "chapter", margins: "wide", spacing: "loose", themePaper: "night" };

/** Book 003 open in the reader with that look; `looks`: those chosen since, the last first. */
async function reading(saved: object = {}) {
  const backend = new Backend();
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.answer("book_mark_reading", () => madeUpBooks()[2]);
  backend.install();
  const looks: ReadingLook[] = [];
  const nothing = () => {};
  function Shown() {
    const [look, setLook] = useState(() => readLook(saved));
    const onLook = (chosen: ReadingLook) => {
      looks.unshift(chosen);
      setLook(chosen);
    };
    return (
      <BookReader
        {...{ book: madeUpBooks()[2], format: "EPUB", place: null, start: null, look, onLook, wide: false, shown: true }}
        onArrived={nothing}
        onPlace={nothing}
        onBookChanged={nothing}
        onWide={nothing}
        onClose={nothing}
      />
    );
  }
  const { container, unmount } = render(<Shown />);
  await waitFor(() => expect(container.querySelector<HTMLInputElement>(".reading-progress")!.disabled).toBe(false));
  const view = viewOf(container);
  // (a chapter of 2,000 pixels, 600 of them showing)
  view.renderer.size = 600;
  return { user: userEvent.setup(), container, view, looks, backend, unmount };
}

const open = (user: ReturnType<typeof userEvent.setup>) => user.click(screen.getByRole("button", { name: "Display" }));
const choice = (group: string, name: string) => within(screen.getByRole("radiogroup", { name: group })).getByRole("radio", { name });
const checked = (group: string) =>
  within(screen.getByRole("radiogroup", { name: group }))
    .getAllByRole("radio")
    .filter((radio) => radio.getAttribute("aria-checked") === "true")
    .map((radio) => radio.textContent);
/** The wheel left alone long enough for what it does next to be another gesture. */
const rest = () => new Promise((done) => setTimeout(done, 230));

describe("a chapter scrolled", () => {
  it("is chosen beside one page and two, kept, and given to the engine; a page is turned again once one is chosen", async () => {
    const { user, view, looks } = await reading({ pages: 2 });
    expect(view.renderer.attributes.get("flow")).toBe("paginated");
    expect(screen.getByRole("button", { name: "Next page" })).toBeTruthy();
    await open(user);
    expect(checked("Pages")).toEqual(["Two pages"]);

    await user.click(choice("Pages", "Scrolled"));
    expect(looks[0]).toMatchObject({ flow: "scrolled", pages: 2 });
    expect(view.renderer.attributes.get("flow")).toBe("scrolled");
    expect(checked("Pages")).toEqual(["Scrolled"]);
    // the strips at the sides are off
    expect(screen.queryByRole("button", { name: "Next page" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Previous page" })).toBeNull();

    await user.click(choice("Pages", "One page"));
    expect(looks[0]).toMatchObject({ flow: "pages", pages: 1 });
    expect(view.renderer.attributes.get("flow")).toBe("paginated");
    expect(screen.getByRole("button", { name: "Next page" })).toBeTruthy();
  });

  it("is moved by the wheel, which turns nothing inside it, and leads to the next one from its end by another gesture", async () => {
    const { container, view } = await reading({ flow: "scrolled" });
    const doc = layPage(view, "<p>The first chapter.</p>");
    const stage = container.querySelector(".reading-stage")!;
    for (const target of [stage, doc]) {
      // (the web view scrolls: nothing holds it back)
      expect(fireEvent.wheel(target, { deltaY: 120 })).toBe(true);
      expect(fireEvent.wheel(target, { deltaY: -120 })).toBe(true);
    }
    expect(engine.turned).toEqual([]);
    // from its top, turned back: the chapter before
    await rest();
    fireEvent.wheel(doc, { deltaY: -120 });
    expect(engine.turned).toEqual([expect.stringMatching(/^prev/)]);
    engine.turned = [];

    act(() => view.scrollTo(900));
    await rest();
    fireEvent.wheel(doc, { deltaY: 120 });
    fireEvent.wheel(doc, { deltaY: -120 });
    expect(engine.turned).toEqual([]);

    // its end is reached: the gesture that came there goes no further, the next one does, once
    act(() => view.scrollTo(1400));
    fireEvent.wheel(doc, { deltaY: 120 });
    expect(engine.turned).toEqual([]);
    await rest();
    fireEvent.wheel(doc, { deltaY: 120 });
    fireEvent.wheel(doc, { deltaY: 120 });
    expect(engine.turned).toEqual([expect.stringMatching(/^next/)]);
  });

  it("written from top to bottom goes sideways, by lines, where the wheel alone would not move it", async () => {
    const { view } = await reading({ flow: "scrolled" });
    view.renderer.sideProp = "width";
    const doc = layPage(view, "<p>縦書き</p>");
    act(() => view.scrollTo(700));
    expect(fireEvent.wheel(doc, { deltaY: 120 })).toBe(false);
    expect(fireEvent.wheel(doc, { deltaY: -120 })).toBe(false);
    expect(engine.turned).toEqual(["next 80", "prev 80"]);
  });

  it("is moved by the keys: the arrows by lines, the others by nearly a window; an arrow kept down stops at its end", async () => {
    const { view } = await reading({ flow: "scrolled" });
    act(() => view.scrollTo(700));
    for (const key of ["ArrowDown", "ArrowUp", "PageDown", "PageUp", " ", "ArrowRight", "ArrowLeft"]) fireEvent.keyDown(window, { key });
    expect(engine.turned).toEqual(["next 80", "prev 80", "next 528", "prev 528", "next 528", "next 528", "prev 528"]);

    engine.turned = [];
    fireEvent.keyDown(window, { key: "ArrowDown", repeat: true });
    act(() => view.scrollTo(1400));
    fireEvent.keyDown(window, { key: "ArrowDown", repeat: true });
    expect(engine.turned).toEqual(["next 80"]);
    fireEvent.keyDown(window, { key: "ArrowDown" });
    expect(engine.turned).toEqual(["next 80", "next 80"]);
  });

  it("does nothing of a click by an edge, which turns a page", async () => {
    const { user, view } = await reading({ flow: "scrolled" });
    const doc = layPage(view, "<p>Words</p>");
    fireEvent.click(doc.querySelector("p")!, { clientX: 0 });
    expect(engine.turned).toEqual([]);
    await open(user);
    await user.click(choice("Pages", "One page"));
    fireEvent.click(doc.querySelector("p")!, { clientX: 0 });
    expect(engine.turned).toEqual(["prev"]);
  });

  it("says where it is in heights of the window, and counts as read what went by", async () => {
    const { view, container, backend, unmount } = await reading({ flow: "scrolled", numbers: "chapter" });
    view.renderer.viewSize = 9000;
    act(() => view.scrollTo(0));
    expect(container.querySelector(".reading-percent")!.textContent).toContain("Page 1 of 15 in this chapter");
    act(() => view.scrollTo(8400));
    expect(container.querySelector(".reading-percent")!.textContent).toContain("Page 15 of 15 in this chapter");
    // (gone there at one go, by the bar at the side: one page read, not fourteen)
    act(() => view.scrollTo(0));
    for (let i = 1; i <= 8; i++) act(() => view.scrollTo(i * 600));
    expect(backend.asked("book_mark_reading")).toEqual([]);
    act(() => view.scrollTo(9 * 600));
    unmount();
    expect(backend.asked("book_mark_reading")).toEqual([{ id: 3, percent: 67 }]);
  });
});

describe("the text justified", () => {
  it("is so as before, and no longer once it is chosen, in the engine at once", async () => {
    const { user, view, looks } = await reading();
    expect(view.renderer.styles).toMatch(/text-align: justify;[^}]*hyphens: auto;/);
    expect(view.renderer.styles).not.toContain("--armarius-justify");
    await open(user);
    expect(checked("Alignment")).toEqual(["Justified"]);
    await user.click(choice("Alignment", "Not justified"));
    expect(looks[0].justify).toBe(false);
    expect(view.renderer.styles).not.toContain("text-align: justify");
    expect(view.renderer.styles).toMatch(/text-align: start;[^}]*hyphens: manual;/);
    expect(view.renderer.styles).toContain("--armarius-justify: start;");
  });

  it("is given up in what the book justifies too, its titles left in the middle", () => {
    expect(justifyByChoice("p.a{text-align:justify}h1{text-align : center}td{TEXT-ALIGN: justify !important}")).toBe(
      "p.a{text-align:var(--armarius-justify, justify)}h1{text-align : center}td{TEXT-ALIGN: var(--armarius-justify, justify) !important}",
    );
    for (const other of ["a{text-justify:justify}", "a{text-align-last:justify}", "a{justify-content:start}", "a{text-align:justify-all}"]) expect(justifyByChoice(other)).toBe(other);
    const page = cleanMarkup(`<html><head><style>p{text-align:justify}</style></head><body><p style="text-align: justify">One</p><p style="text-align: center">Two</p></body></html>`, "text/html");
    expect(page.match(/var\(--armarius-justify, justify\)/g)).toHaveLength(2);
    expect(page).toContain("text-align: center");
  });
});

describe("the typefaces for Chinese", () => {
  const offered = () =>
    within(screen.getByRole("radiogroup", { name: "Typeface" }))
      .getAllByRole("radio")
      .map((radio) => radio.textContent);

  it("are not in the panel of a book in English", async () => {
    const { user } = await reading();
    await open(user);
    expect(offered()).toEqual(["The book’s own", "Garamond", "Baskerville", "Caslon", "Crimson", "Source Serif", "Literata", "Atkinson Hyperlegible", "Another…"]);
  });

  it("are chosen, imposed on the page and still offered once in use", async () => {
    const { user, view, looks } = await reading({ font: "song" });
    await open(user);
    expect(checked("Typeface")).toEqual(["思源宋体"]);
    await user.click(choice("Typeface", "霞鹜文楷"));
    expect(looks[0].font).toBe("wenkai");
    expect(view.renderer.styles).toMatch(/font-family: "LXGW WenKai"[^}]*!important/);
  });
});

describe("a typeface of one's own", () => {
  it("is typed by its name, kept, and imposed on the page as those offered are", async () => {
    const { user, view, looks } = await reading();
    await open(user);
    expect(screen.queryByRole("textbox")).toBeNull();
    await user.click(choice("Typeface", "Another…"));
    // (no name yet: the book's own)
    expect(view.renderer.styles).not.toMatch(/body \*:not\([^)]*\)\) \{ font-family/);
    const box = screen.getByRole("textbox", { name: "Name of a typeface on this computer" });
    await user.type(box, " Gill  Sans{Enter}");
    expect(looks[0]).toMatchObject({ font: "own", ownFont: "Gill Sans" });
    expect((box as HTMLInputElement).value).toBe("Gill Sans");
    expect(view.renderer.styles).toMatch(/font-family: "Gill Sans", [^}]*!important/);
    expect(screen.getByText("Press Enter to use it.")).toBeTruthy();
    // another chosen meanwhile, its name is still there
    await user.click(choice("Typeface", "Caslon"));
    expect(looks[0]).toMatchObject({ font: "caslon", ownFont: "Gill Sans" });
    await user.click(choice("Typeface", "Another…"));
    expect(view.renderer.styles).toMatch(/font-family: "Gill Sans"/);
  });

  it("that the computer does not have is said so, and the book's own is shown", async () => {
    const { user, view, looks } = await reading();
    await open(user);
    await user.click(choice("Typeface", "Another…"));
    await user.type(screen.getByRole("textbox"), "Gill Snas");
    // (used once the box is left, too)
    await user.click(choice("Alignment", "Justified"));
    expect(looks.some((look) => look.ownFont === "Gill Snas")).toBe(true);
    expect(screen.getByText("This computer has no typeface called “Gill Snas”: the book’s own is shown.")).toBeTruthy();
    expect(view.renderer.styles).not.toContain("Gill Snas");
    expect(view.renderer.styles).toBe(pageStyles(readLook({})));
  });

  it("is chosen among those the computer has, those whose name has what is typed", async () => {
    const { user, backend, looks } = await reading();
    backend.answer("system_fonts", () => ["Arial", "Caf\u00e9 Sans", "Georgia", "Gill Sans", 'Odd"Name']);
    await open(user);
    await user.click(choice("Typeface", "Another…"));
    const list = await screen.findByRole("list", { name: "Typefaces on this computer" });
    const names = () =>
      within(list)
        .getAllByRole("button")
        .map((button) => button.textContent);
    // (a name that cannot be told to a page is not offered)
    expect(names()).toEqual(["Arial", "Caf\u00e9 Sans", "Georgia", "Gill Sans"]);
    const box = screen.getByRole("textbox") as HTMLInputElement;
    await user.type(box, "SANS");
    expect(names()).toEqual(["Caf\u00e9 Sans", "Gill Sans"]);
    // pressed while "SANS" is in the box: only what is pressed is used
    await user.click(within(list).getByRole("button", { name: "Gill Sans" }));
    expect(looks.map(({ ownFont }) => ownFont).filter(Boolean)).toEqual(["Gill Sans"]);
    expect(box.value).toBe("Gill Sans");
    // the one in use is marked, and the others are there to be tried
    expect(names()).toHaveLength(4);
    expect(within(list).getByRole("button", { name: "Gill Sans" }).getAttribute("aria-pressed")).toBe("true");
    // reached with the keyboard, the list does not use what is typed either
    await user.clear(box);
    await user.type(box, "geo");
    await user.tab();
    expect(document.activeElement?.textContent).toBe("Georgia");
    expect(looks[0].ownFont).toBe("Gill Sans");
    await user.keyboard("{Enter}");
    expect(looks[0].ownFont).toBe("Georgia");
  });

  it("is brought in sight in the list once chosen, among some hundreds", async () => {
    const { user, backend } = await reading();
    backend.answer("system_fonts", () => ["Arial", "Georgia", "Gill Sans"]);
    // (jsdom lays nothing out: a list 200 high at 100, its line in use at 500)
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      return this.matches(".reading-fonts") ? new DOMRect(0, 100, 200, 200) : this.matches("[aria-pressed='true']") ? new DOMRect(0, 500, 200, 30) : new DOMRect();
    });
    await open(user);
    await user.click(choice("Typeface", "Another…"));
    const list = await screen.findByRole("list", { name: "Typefaces on this computer" });
    await user.click(within(list).getByRole("button", { name: "Gill Sans" }));
    expect(list.scrollTop).toBe(315);
    vi.restoreAllMocks();
  });

  it("is typed all the same when the system does not say what it has", async () => {
    const { user, backend, looks } = await reading();
    backend.answer("system_fonts", () => {
      throw { code: "internal", detail: "" };
    });
    await open(user);
    await user.click(choice("Typeface", "Another…"));
    await user.type(screen.getByRole("textbox"), "Georgia{Enter}");
    expect(looks[0].ownFont).toBe("Georgia");
    expect(screen.queryByRole("list", { name: "Typefaces on this computer" })).toBeNull();
  });

  it("has a name that cannot end the style it is written in", () => {
    expect(typefaceName(`x", serif; } body { display: none } </style>`)).toBe("x , serif body display: none /style");
    expect(typefaceName("a\\\n b")).toBe("a b");
    expect(typefaceName("y".repeat(200))).toHaveLength(80);
    for (const nothing of [undefined, null, 4, "  ", '"']) expect(typefaceName(nothing)).toBe("");
  });
});

describe("a look saved before", () => {
  it("by Armarius 0.9.3 is read as it was: every setting kept, the page as it was drawn", async () => {
    expect(readLook(SAVED_BY_093)).toEqual({ ...SAVED_BY_093, justify: true, flow: "pages" });
    const { view } = await reading(SAVED_BY_093);
    expect(Object.fromEntries(view.renderer.attributes)).toEqual({ flow: "paginated", "max-column-count": "2", "max-inline-size": "624px", gap: "10%", margin: "64px" });
    expect(view.renderer.styles).toMatch(/font-family: "EB Garamond"[^}]*!important/);
    expect(view.renderer.styles).toContain("text-align: justify;");
  });

  it("has what it does not know brought back to the usual", () => {
    expect(readLook({ flow: "sideways", justify: "no", font: "own" })).toMatchObject({ flow: "pages", justify: true, font: "book" });
    expect(readLook({ flow: "scrolled", justify: false, font: "own", ownFont: "Georgia" })).toMatchObject({ flow: "scrolled", justify: false, font: "own", ownFont: "Georgia" });
  });
});
