// @vitest-environment jsdom
// What comes in and what leaves (lot H of the design audit): a book's page around its cover, which
// leaves its place on the wall (`coming.ts`); a message, a dialog and the bar of the books chosen,
// which fade in and out (`leaving.ts`); the light of The Grid. The page of the tests moves nothing:
// what is measured is given here, and the style in force is read as the browser chooses it.
import "./testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { HELD_MS, pageComes, pageGoes, pageWaits } from "./coming";
import { Dialog } from "./components/Dialog";
import { SaidNow } from "./components/Messages";
import { putAway, say } from "./messages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { inForce, rulesOf, stylesheet } from "./testing/stylesheet";

const ANIMATION = ["animation", "animation-name"];
const css = stylesheet();
const at = (left: number, top: number, width: number, height: number) => ({ x: left, y: top, left, top, width, height, right: left + width, bottom: top + height, toJSON: () => ({}) }) as DOMRect;

/** The page moves, as a window's does; `less`: the system asks for less movement. */
function moving(less = false) {
  Object.defineProperty(document.body, "animate", { configurable: true, value: () => {} });
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) => ({ matches: less && query.includes("reduce"), media: query, addEventListener: () => {}, removeEventListener: () => {} }) as unknown as MediaQueryList,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  delete (document.body as Partial<HTMLElement>).animate;
  document.body.innerHTML = "";
  for (const backend of takeInstalled()) backend.wholeAsked.length = 0;
});

/** A wall with one cover at `place`, and a book's page over it whose cover is at (40, 100), 220 wide. */
function overTheWall(place: DOMRect, { picture = true, id = 7 } = {}) {
  document.body.innerHTML = `<main class="content"><button class="book-card"><span class="cover" data-cover="${id}">${picture ? "<img>" : ""}</span></button></main>
    <div class="content book-layer"><button class="link"></button><div class="book-page"><aside class="book-side"><button class="cover-zoom"><img class="book-big-cover"></button><div class="book-do"></div></aside><div class="book-main"></div></div></div>`;
  const layer = document.querySelector<HTMLElement>(".book-layer")!;
  const big = layer.querySelector<HTMLElement>(".book-big-cover")!;
  layer.getBoundingClientRect = () => at(0, 0, 1000, 700);
  big.getBoundingClientRect = () => at(40, 100, 220, 330);
  document.querySelector(".cover")!.getBoundingClientRect = () => place;
  return { layer, big, parts: [layer.querySelector(".link")!, layer.querySelector(".book-do")!, layer.querySelector(".book-main")!] };
}

describe("a book's page comes in around its cover", () => {
  it("the cover leaves its place on the wall, sized as it was there; the rest fades in", () => {
    const { layer, big, parts } = overTheWall(at(600, 400, 110, 165));
    const from = pageWaits(layer, 7);
    // until the book is read, the wall stays
    expect(inForce(layer, ANIMATION)).toMatch(/^page-held/);
    pageComes(layer, from, performance.now());
    expect(big.style.getPropertyValue("--from-x")).toBe("560px");
    expect(big.style.getPropertyValue("--from-y")).toBe("300px");
    expect(big.style.getPropertyValue("--from-size")).toBe("0.5");
    expect(inForce(big, ANIMATION)).toMatch(/^cover-comes var\(--enter\)/);
    expect(inForce(layer, ANIMATION)).toBeNull();
    for (const part of parts) expect(inForce(part, ANIMATION), part.className).toBe("var(--page-comes) var(--enter)");
    // one picture alone is moved: no box around it is
    for (const box of [".book-page", ".book-side", ".cover-zoom"]) expect(inForce(layer.querySelector(box)!, ANIMATION), box).toBeNull();
  });

  it("is still when the system asks for less, on the way or waiting, in every theme that moves", () => {
    for (const motion of ["", "glitch", "light"]) {
      document.documentElement.dataset.motion = motion;
      const { layer } = overTheWall(at(600, 400, 110, 165));
      const from = pageWaits(layer, 7);
      const still = () => {
        for (const e of [layer, ...layer.querySelectorAll("*")]) expect(inForce(e, ANIMATION, { lessMovement: true }) ?? "none", `${e.className} ${motion}`).toBe("none");
      };
      still();
      pageComes(layer, from, performance.now());
      still();
      layer.dataset.comes = "page";
      still();
    }
    delete document.documentElement.dataset.motion;
  });

  it("fades in whole without a cover in sight there: scrolled away, without a picture, another book's, none", () => {
    for (const [why, given] of [
      ["above the window", overTheWall(at(600, -400, 110, 165))],
      ["under it", overTheWall(at(600, 700, 110, 165))],
    ] as const)
      expect(pageWaits(given.layer, 7), why).toBeNull();
    expect(pageWaits(overTheWall(at(600, 400, 110, 165), { picture: false }).layer, 7)).toBeNull();
    const { layer } = overTheWall(at(600, 400, 110, 165), { id: 8 });
    const from = pageWaits(layer, 7);
    expect(from).toBeNull();
    pageComes(layer, from, performance.now());
    expect(layer.dataset.comes).toBe("page");
    expect(inForce(layer, ANIMATION)).toBe("var(--page-comes) var(--enter)");
    expect(inForce(layer.querySelector(".book-big-cover")!, ANIMATION)).toBeNull();
  });

  it("from another book's page, the wall under it was not seen: no cover comes from there", async () => {
    const { layer } = overTheWall(at(600, 400, 110, 165));
    pageGoes(document.createElement("div"));
    expect(pageWaits(layer, 7)).toBeNull();
    // (once that page is long gone, the wall is seen)
    await Promise.resolve();
    expect(pageWaits(layer, 7)).not.toBeNull();
    // (the same page set up twice, as React does in development)
    pageGoes(layer);
    expect(pageWaits(layer, 7)).not.toBeNull();
  });

  it("a book long to read: its page, seen already, does not come in again", () => {
    const { layer } = overTheWall(at(600, 400, 110, 165));
    const from = pageWaits(layer, 7);
    pageComes(layer, from, performance.now() - HELD_MS - 1);
    expect(layer.dataset.comes).toBeUndefined();
  });

  it("the stylesheet hides the page that waits for as long as `HELD_MS`", () => {
    const { layer } = overTheWall(at(600, 400, 110, 165));
    pageWaits(layer, 7);
    expect(inForce(layer, ANIMATION)).toBe(`page-held ${HELD_MS / 1000}s`);
  });

  it("leaves nothing behind once it is there", () => {
    vi.useFakeTimers();
    const { layer, big } = overTheWall(at(600, 400, 110, 165));
    pageComes(layer, pageWaits(layer, 7), performance.now());
    vi.advanceTimersByTime(1000);
    expect(Object.keys(layer.dataset)).toEqual([]);
    expect(big.style.length).toBe(0);
  });

  it("in the window: from the cover pressed, by the mouse and by Enter", async () => {
    new Backend(madeUpBooks(24)).install();
    // (a page that waited more than `HELD_MS` for its book comes in without moving, and a busy
    // machine takes longer than that to read one: the clock the page asks stands still here)
    vi.spyOn(performance, "now").mockReturnValue(0);
    const user = userEvent.setup();
    const { container } = render(<App />);
    await screen.findByText(/^\d+ books? · /);
    for (const how of ["mouse", "Enter"]) {
      const card = await waitFor(() => container.querySelector<HTMLElement>(".cover-grid .book-card:has(.cover img)")!);
      expect(card.querySelector<HTMLElement>(".cover")!.dataset.cover).toBe(card.dataset.book);
      if (how === "mouse") await user.click(card);
      else {
        act(() => card.focus());
        await user.keyboard("{Enter}");
      }
      await waitFor(() => expect(container.querySelector<HTMLElement>(".book-layer")?.dataset.comes, how).toBe("cover"));
      await user.keyboard("{Escape}");
      await waitFor(() => expect(container.querySelector(".book-layer")).toBeNull());
    }
  });
});

describe("what comes and what leaves fades", () => {
  const gone = () => document.querySelector<HTMLElement>(".leaving");

  it("a message, a dialog's veil and the bar come in in the value named for it, still when the system asks for less", () => {
    document.body.innerHTML = '<div class="veil"></div><div class="said-place"><div class="toast"></div></div><div class="selection-bar"></div>';
    for (const [part, name] of [
      [".veil", "come"],
      [".toast", "come"],
      [".selection-bar", "bar-comes"],
    ]) {
      const element = document.querySelector(part)!;
      expect(inForce(element, ANIMATION), part).toBe(`${name} var(--enter)`);
      expect(inForce(element, ANIMATION, { lessMovement: true }), part).toBeNull();
    }
  });

  it("a message closed stays a moment where it was, out of reach, then goes", async () => {
    moving();
    const { container } = render(<SaidNow />);
    act(() => say("Saved."));
    expect(screen.getByRole("status").textContent).toContain("Saved.");
    act(() => putAway());
    // (React took it away at once: nothing is said any more)
    expect(container.querySelector(".said-place:not(.leaving *)")!.childElementCount).toBe(0);
    await waitFor(() => expect(gone()).not.toBeNull());
    expect(gone()!.inert).toBe(true);
    expect(gone()!.getAttribute("aria-hidden")).toBe("true");
    expect(gone()!.querySelector("[aria-live], [role]")).toBeNull();
    expect(gone()!.textContent).toContain("Saved.");
    expect(inForce(gone()!.querySelector(".toast")!, ANIMATION)).toMatch(/^go var\(--enter\)/);
    await waitFor(() => expect(gone()).toBeNull());
  });

  it("a message that takes another's place has it to itself", async () => {
    moving();
    render(<SaidNow />);
    act(() => say("One."));
    act(() => say("Two."));
    await Promise.resolve();
    expect(gone()).toBeNull();
    expect(document.querySelectorAll(".toast")).toHaveLength(1);
  });

  it("a dialog closed is no dialog any more, and keeps what was typed while it fades", async () => {
    moving();
    const dialog = (
      <Dialog className="panel" label="Rename" onClose={() => {}}>
        <input />
      </Dialog>
    );
    const { rerender } = render(dialog);
    await userEvent.type(screen.getByRole("textbox"), "Lanterns");
    rerender(<></>);
    await waitFor(() => expect(gone()).not.toBeNull());
    expect(document.querySelector('[role="dialog"], [aria-modal]')).toBeNull();
    expect(gone()!.querySelector("input")!.value).toBe("Lanterns");
    await waitFor(() => expect(gone()).toBeNull());
  });

  it("nothing stays when the system asks for less", async () => {
    moving(true);
    render(<SaidNow />);
    act(() => say("Saved."));
    act(() => putAway());
    await Promise.resolve();
    expect(document.querySelector(".toast")).toBeNull();
  });
});

describe("the named values, and The Grid", () => {
  it("what comes in has a value of its own; `ease` is for what follows the pointer", () => {
    const root = rulesOf(css).find((rule) => rule.decls["--enter"])!;
    expect(root.decls["--enter"]).toBe("0.15s cubic-bezier(0.23, 1, 0.32, 1)");
    expect(css.match(/animation: [^;]*var\(--move\)/g)).toBeNull();
  });

  it("the light under a title is moved, not laid out again at each frame", () => {
    const run = css.slice(css.indexOf("@keyframes grid-run"), css.indexOf("@keyframes grid-light"));
    expect(run).toContain("transform: translateX(");
    expect(run).not.toMatch(/inset|left|width:/);
  });

  it("The Grid's dialogs light up in their own way, their veil there at once", () => {
    document.documentElement.dataset.motion = "light";
    document.body.innerHTML = '<div class="veil"><div role="dialog"></div></div>';
    expect(inForce(document.querySelector(".veil")!, ANIMATION)).toBe("none");
    expect(inForce(document.querySelector("[role=dialog]")!, ANIMATION)).toMatch(/^grid-light/);
    delete document.documentElement.dataset.motion;
  });
});
