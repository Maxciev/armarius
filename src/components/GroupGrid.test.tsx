// @vitest-environment jsdom
// The Series and Authors pages' grid (session 7): it draws the cards that can be seen, Tab stops
// at one card, and the arrows, Home and End go from card to card, drawing the ones they reach.
import { WINDOW } from "../testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef } from "react";
import { GroupGrid } from "./GroupGrid";

const AUTHORS = Array.from({ length: 2000 }, (_, n) => `Author ${String(n + 1).padStart(4, "0")}`);

function Page({ onOpen = () => {} }: { onOpen?: (name: string) => void }) {
  const scrollRef = useRef<HTMLElement>(null);
  return (
    <main ref={scrollRef}>
      <GroupGrid count={AUTHORS.length} item={(i) => AUTHORS[i]} list={AUTHORS} name={(a) => a} card={(a) => <span>{a}</span>} onOpen={onOpen} scrollRef={scrollRef} />
    </main>
  );
}

function cards(): HTMLElement[] {
  return screen.getAllByRole("button");
}

describe("the grid of series and authors", () => {
  it("draws the cards that can be seen, not one per author", () => {
    render(<Page />);
    expect(cards().length).toBeGreaterThan(0);
    // (the audit: the pages drew every card, 366 on the test library and tens of thousands at 100,000 books)
    expect(cards().length).toBeLessThan(100);
    expect(cards()[0].textContent).toBe("Author 0001");
  });

  it("has one Tab stop, which follows the keyboard", async () => {
    const user = userEvent.setup();
    render(<Page />);
    expect(
      cards()
        .filter((card) => card.tabIndex === 0)
        .map((card) => card.textContent),
    ).toEqual(["Author 0001"]);
    await user.tab();
    expect(document.activeElement?.textContent).toBe("Author 0001");
    await user.keyboard("{ArrowRight}");
    expect(document.activeElement?.textContent).toBe("Author 0002");
    expect(
      cards()
        .filter((card) => card.tabIndex === 0)
        .map((card) => card.textContent),
    ).toEqual(["Author 0002"]);
  });

  it("End goes to the last card, drawing it, and Home back to the first", async () => {
    const user = userEvent.setup();
    render(<Page />);
    await user.tab();
    await user.keyboard("{Control>}{End}{/Control}");
    await vi.waitFor(() => expect(document.activeElement?.textContent).toBe("Author 2000"));
    expect(screen.queryByText("Author 0001")).toBeNull();
    await user.keyboard("{Control>}{Home}{/Control}");
    await vi.waitFor(() => expect(document.activeElement?.textContent).toBe("Author 0001"));
  });

  it("keeps a card for Tab when the one the keyboard is on is scrolled away", async () => {
    const user = userEvent.setup();
    const { container } = render(<Page />);
    await user.tab();
    await user.keyboard("{Control>}{End}{/Control}");
    await vi.waitFor(() => expect(document.activeElement?.textContent).toBe("Author 2000"));
    await act(async () => {
      container.querySelector("main")!.scrollTop = 0;
    });
    await vi.waitFor(() => expect(screen.getByText("Author 0001")).toBeTruthy());
    expect(cards().filter((card) => card.tabIndex === 0)).toHaveLength(1);
  });

  it("opens the card clicked, by its name", async () => {
    const opened: string[] = [];
    const user = userEvent.setup();
    render(<Page onOpen={(name) => opened.push(name)} />);
    await user.click(screen.getByText("Author 0003"));
    expect(opened).toEqual(["Author 0003"]);
  });
});

describe("the grid in a window made narrower", () => {
  const still = window.ResizeObserver;
  const usual = { clientWidth: Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth")!, offsetHeight: Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetHeight")! };
  afterEach(() => {
    window.ResizeObserver = still;
    for (const [name, was] of Object.entries(usual)) Object.defineProperty(HTMLElement.prototype, name, was);
  });

  it("puts each row under the one before, though the page is scrolling", async () => {
    let width = WINDOW.width;
    // (as a browser: told once of what it starts to watch, then of what changes size, which the rows do not)
    const told = new Set<() => void>();
    window.ResizeObserver = class {
      constructor(private readonly tell: ResizeObserverCallback) {}
      observe(target: Element) {
        const say = () => this.tell([{ target } as ResizeObserverEntry], this as unknown as ResizeObserver);
        if (!target.classList.contains("group-row")) told.add(say);
        queueMicrotask(say);
      }
      unobserve() {}
      disconnect() {}
    } as unknown as typeof ResizeObserver;
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => width });
    Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
      configurable: true,
      get(this: HTMLElement) {
        return this.classList.contains("group-row") ? 333 : WINDOW.height;
      },
    });
    const { container } = render(<Page />);
    const starts = () => [...container.querySelectorAll<HTMLElement>(".group-row")].slice(0, 4).map((row) => Number(/translateY\((\d+)px\)/.exec(row.style.transform)?.[1]));
    await vi.waitFor(() => expect(starts()).toEqual([0, 333, 666, 999]));
    await act(async () => {
      container.querySelector("main")!.dispatchEvent(new Event("scroll"));
      width = 480;
      for (const tell of told) tell();
    });
    // (they kept the height guessed for them, and were drawn over one another)
    await vi.waitFor(() => expect(starts()).toEqual([0, 333, 666, 999]));
  });
});
