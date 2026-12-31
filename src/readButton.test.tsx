// @vitest-environment jsdom
// "Continue (41 %)" on a book's page 400 pixels wide (`components/ReadButton.tsx`): on one line in
// every language, so that a book begun does not lower the title under it (it did by 50 pixels in ten
// languages with the interface at 130 %). jsdom lays nothing out: a letter is 8 pixels wide here.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { ReadButton } from "./components/ReadButton";
import i18n from "./i18n";
import { LANGUAGES } from "./languages";
import { inForce } from "./testing/stylesheet";

let room = 0;
beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(() => room);
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
    return (this.textContent ?? "").length * 8;
  });
});
afterEach(async () => {
  vi.restoreAllMocks();
  await i18n.changeLanguage("en");
});

/** What the button says for a book read at 41 %, with this room for its words. */
function said(width: number, percent: string | null = "41%") {
  room = width;
  const { unmount } = render(
    <div className="book-read">
      <ReadButton percent={percent} disabled={false} onRead={() => {}} />
    </div>,
  );
  const button = screen.getByRole("button");
  const found = [button.textContent, button.title];
  unmount();
  return found;
}

describe("the button that opens a book", () => {
  it("says the fullest words that fit, and the whole in its title once it says less", () => {
    expect(said(200)).toEqual(["Continue (41%)", ""]);
    expect(said(70)).toEqual(["Continue", "Continue (41%)"]);
    expect(said(40)).toEqual(["Read", "Continue (41%)"]);
    // (nothing shorter is left: it is cut, not put on two lines)
    expect(said(10)).toEqual(["Read", "Continue (41%)"]);
    expect(said(10, null)).toEqual(["Read", ""]);
  });

  it("leaves no bracket behind, in any of the languages", async () => {
    for (const { code } of LANGUAGES) {
      await i18n.changeLanguage(code);
      const whole = i18n.t("reading.resume", { percent: "41%" });
      const [bare] = said((whole.length - 1) * 8);
      expect(bare, code).not.toMatch(/[()（）%\d]/);
      expect(whole.startsWith(bare!), `${code}: ${bare}`).toBe(true);
      expect(bare!.length, code).toBeGreaterThan(1);
    }
  });

  it("keeps its words on one line, and “⋯” beside it", () => {
    render(
      <div className="book-side">
        <div className="book-read">
          <ReadButton percent="41%" disabled={false} onRead={() => {}} />
        </div>
      </div>,
    );
    expect(inForce(screen.getByRole("button").firstElementChild!, ["white-space"])).toBe("nowrap");
    expect(inForce(document.querySelector(".book-read")!, ["flex-wrap"])).toBeNull();
  });
});
