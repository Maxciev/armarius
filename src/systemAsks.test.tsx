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
import { stylesheet } from "./testing/stylesheet";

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
    expect(forced).toMatch(/\.reader-dot \{[^}]*forced-color-adjust: none/);
  });
});

describe("the movement", () => {
  it("is in the named transition, and none when the system asks for less", () => {
    for (const [rule, name] of [
      ["main.content > \\*", "page-in"],
      ["\\.book-layer", "book-open"],
      ["\\.book-card\\[data-back\\] \\.cover", "book-back"],
    ]) {
      expect(css, name).toMatch(new RegExp(`${rule} \\{[^}]*animation: ${name} var\\(--move\\)`));
    }
    const still = [...css.matchAll(/@media \(prefers-reduced-motion: reduce\) \{([\s\S]*?\n)\}/g)].map((m) => m[1]).join("\n");
    for (const rule of ["main.content > *", ".book-layer", ".book-card[data-back] .cover"]) expect(still, rule).toContain(rule);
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
