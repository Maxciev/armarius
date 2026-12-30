// @vitest-environment jsdom
// What the system asks for (session 56 of the audit): more contrast, forced colours, less
// movement; and nothing said by a colour alone (the e-readers' dots on a cover).
import "./testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import "./i18n";
import { DEFAULT_DESIGN, applyDesign } from "./design";
import { BookCard } from "./components/BookCard";
import { ReaderDots, readerLetters } from "./readers";
import { madeUpBooks } from "./testing/backend";
import { inForce, stylesheet, weightOf } from "./testing/stylesheet";

const css = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");

/** The system answering `asks` to the media queries that name it. */
function systemAnswers(asks: string[]) {
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) =>
      ({
        matches: asks.some((a) => query.includes(a)),
        media: query,
        onchange: null,
        addEventListener: () => {},
        removeEventListener: () => {},
        addListener: () => {},
        removeListener: () => {},
        dispatchEvent: () => false,
      }) as MediaQueryList,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
  delete document.documentElement.dataset.contrast;
  document.body.innerHTML = "";
});

describe("the system's contrast", () => {
  it("more contrast asked by the system is shown as the user's own choice would be", () => {
    systemAnswers([]);
    applyDesign(DEFAULT_DESIGN);
    expect(document.documentElement.dataset.contrast).toBeUndefined();
    systemAnswers(["prefers-contrast: more"]);
    applyDesign(DEFAULT_DESIGN);
    expect(document.documentElement.dataset.contrast).toBe("high");
    // Windows's contrast themes (forced colours) too
    systemAnswers(["forced-colors: active"]);
    applyDesign(DEFAULT_DESIGN);
    expect(document.documentElement.dataset.contrast).toBe("high");
    // and the user's choice holds without the system
    systemAnswers([]);
    applyDesign({ ...DEFAULT_DESIGN, highContrast: true });
    expect(document.documentElement.dataset.contrast).toBe("high");
  });

  it("forced colours: what was said by a ground or a shadow is said by a line", () => {
    const forced = css.slice(css.indexOf("@media (forced-colors: active)"));
    expect(forced).toMatch(/\.book-card\[data-chosen\] \.cover[^{]*\{[^}]*outline: 3px solid Highlight/);
    expect(forced).toMatch(/\.chip\[aria-pressed="true"\][^{]*\{[^}]*outline/);
    expect(forced).toMatch(/\.reader-dot,\s*\.person-dot \{[^}]*forced-color-adjust: none/);
  });
});

describe("the movement", () => {
  it("is in the named transition, and none when the system asks for less", () => {
    for (const [rule, name] of [
      ["\\.book-layer", "book-open"],
      ["\\.book-card\\[data-back\\] \\.cover", "book-back"],
    ]) {
      expect(css, name).toMatch(new RegExp(`${rule} \\{[^}]*animation: ${name} var\\(--move\\)`));
    }
  });

  // (what wins, not what is written: the rule that stilled a book's page was there, and an animation
  // read after it with the same weight started it again, until the design audit)
  const drawn = (html: string, theme: Record<string, string> = {}) => {
    for (const [name, value] of Object.entries(theme)) document.documentElement.setAttribute(name, value);
    document.body.innerHTML = html;
    return document.body;
  };
  const ANIMATION = ["animation", "animation-name"];

  it("weighs a selector as the browser does", () => {
    expect(weightOf(".book-card[data-back] .cover")).toEqual([0, 3, 0]);
    expect(weightOf(":where(:root[data-skin]) :is(.chip, #a) h2::before")).toEqual([1, 0, 2]);
    expect(weightOf(".cover-grid:not([data-scrolling]) .book-card:hover:not(:focus-visible, [data-chosen]) .pick")).toEqual([0, 6, 0]);
  });

  it("a book's page and the cover come back to are still when the system asks for less, in every theme that moves", () => {
    for (const theme of [{}, { "data-motion": "glitch" }, { "data-motion": "light" }] as Record<string, string>[]) {
      const page = drawn('<div class="book-layer"></div><button class="book-card" data-back=""><span class="cover"></span></button>', theme);
      for (const part of [".book-layer", ".cover"]) {
        const element = page.querySelector(part)!;
        expect(inForce(element, ANIMATION), part).toMatch(/book-(open|back)|street-open/);
        expect(inForce(element, ANIMATION, { lessMovement: true }), `${part} ${JSON.stringify(theme)}`).toBe("none");
      }
      for (const name of Object.keys(theme)) document.documentElement.removeAttribute(name);
    }
  });

  it("a cover under the pointer does not rise when the system asks for less", () => {
    const cover = drawn('<div class="cover-grid"><button class="book-card" data-pointed=""><span class="cover"></span></button></div>').querySelector(".cover")!;
    expect(inForce(cover, ["transform"])).toBe("translateY(-3px)");
    expect(inForce(cover, ["transform"], { lessMovement: true })).toBe("none");
  });

  it("no animation of the sheet is left playing when the system asks for less", () => {
    const page = drawn(
      '<main><div class="page-head"><h1></h1></div><div class="cover-grid"><button class="book-card" data-pointed=""><span class="cover"></span></button></div><progress></progress><div role="dialog"></div></main>',
    );
    for (const theme of [
      { "data-motion": "glitch", "data-fields-progress": "hatched" },
      { "data-motion": "light", "data-fields-progress": "squares" },
    ] as Record<string, string>[]) {
      for (const [name, value] of Object.entries(theme)) document.documentElement.setAttribute(name, value);
      for (const element of page.querySelectorAll("*")) expect(inForce(element, ANIMATION, { lessMovement: true }) ?? "none", `${element.outerHTML} ${JSON.stringify(theme)}`).toBe("none");
      for (const name of Object.keys(theme)) document.documentElement.removeAttribute(name);
    }
  });
});

describe("the e-readers' dots on a cover", () => {
  it("each reader has a letter of its own: its owner's initial, else its name's, else another", () => {
    const letters = readerLetters([
      { key: "kobo", name: "Kobo Libra 2", owner: null },
      { key: "kindle", name: "Kindle", owner: null },
      { key: "lea", name: "Kobo Clara", owner: "Léa" },
      { key: "luc", name: "PocketBook", owner: "Luc" },
    ]);
    expect([...letters.values()]).toEqual(["K", "I", "L", "P"]);
  });

  it("each says its reader by a letter, and the screen reader by its name", () => {
    const [book] = madeUpBooks(1);
    const dots = new Map([
      [
        book.id,
        [
          { key: "a", name: "Kobo Clara", color: "#3949ab", owner: "Léa", letter: "L" },
          { key: "b", name: "Kindle", color: "#3949ab", owner: null, letter: "K" },
        ],
      ],
    ]);
    const { container } = render(
      <ReaderDots.Provider value={dots}>
        <BookCard book={book} />
      </ReaderDots.Provider>,
    );
    // two readers of the same colour, told apart by their letters
    expect([...container.querySelectorAll(".reader-dot")].map((d) => d.textContent)).toEqual(["L", "K"]);
    expect(screen.getByRole("button").textContent).toContain("On Léa’s Kobo Clara, On Kindle");
  });
});
