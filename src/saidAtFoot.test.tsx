// @vitest-environment jsdom
// A message said at the bottom of the page and the bar of a book to organize ("Skip", "Accept
// this book"), which stands there too: the message is said above the bar, as above the bar of the
// books chosen. A cover removed is said there, and "Accept this book" is what is pressed next: the
// message stood on it until its cross was pressed.
//
// jsdom lays nothing out: where the page, the bar and the message are is given by the test.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBatch, madeUpBooks, takeInstalled } from "./testing/backend";
import { SaidNow } from "./components/Messages";
import { say } from "./messages";
import { atPageFoot, pageFeet } from "./pageFoot";

type Box = [top: number, bottom: number];

const usual = Element.prototype.getBoundingClientRect;
/** Where things are, top and bottom, by what they are; the page is 700 tall. */
let laid: Record<string, Box> = {};
function lay(boxes: Record<string, Box>) {
  laid = { ".workspace-body": [0, 700], ...boxes };
  Element.prototype.getBoundingClientRect = function (this: Element) {
    for (const [selector, [top, bottom]] of Object.entries(laid)) {
      if (this.matches(selector)) return { x: 0, y: top, left: 0, right: 1000, width: 1000, top, bottom, height: bottom - top, toJSON: () => ({}) } as DOMRect;
    }
    return usual.call(this);
  };
}

afterEach(() => {
  Element.prototype.getBoundingClientRect = usual;
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const place = () => document.querySelector<HTMLElement>(".said-place")!;
/** A message 60 tall: where nothing lifts it, it stands 14 above the page's end. */
const MESSAGE: Box = [626, 686];

describe("a message and the bar of a book to organize", () => {
  it("is said above “Accept this book”, not on it", async () => {
    const backend = new Backend(madeUpBooks(2));
    backend.answer("sort_collect", (args) => (backend.batch = madeUpBatch(String(args.name), backend.books)));
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^To organize/ }));
    await user.click(await screen.findByRole("button", { name: "Organize…" }));
    await user.click(await screen.findByRole("button", { name: /^Search the sources for/ }));
    const accept = (await screen.findAllByRole("button", { name: "Accept this book" }))[0];
    const bar = accept.closest<HTMLElement>(".sort-actions")!;
    expect(bar).not.toBeNull();

    // the bar held at the foot of the page, 80 tall
    lay({ ".sort-actions": [620, 700], ".toast": MESSAGE });
    act(() => say("Cover removed", { about: "Book 001" }));
    expect(within(place()).getByRole("status").textContent).toContain("Cover removed");
    // 10 above the bar's top
    expect(place().style.bottom).toBe("90px");
    fireEvent.click(within(place()).getByRole("button", { name: "Close" }));
  });
});

/** A page with a bar of its own at its foot, as a book to organize has. */
function Page({ bar = true, under = false }: { bar?: boolean; under?: boolean }) {
  return (
    <div className="workspace-body">
      <main className="content" inert={under}>
        {bar ? <div className="sort-actions" ref={atPageFoot} /> : null}
      </main>
      <SaidNow />
    </div>
  );
}
const tell = () => act(() => say("Cover removed"));

describe("where the message stands, by where the bar is", () => {
  it("stays at the page's end when the bar ends higher than it would reach (a tall window, a short book)", () => {
    lay({ ".sort-actions": [300, 380], ".toast": MESSAGE });
    render(<Page />);
    tell();
    expect(place().style.bottom).toBe("");
  });

  it("clears a bar it would only touch", () => {
    // (the page scrolled to its end: the bar ends 56 above the page's end, under the message's top)
    lay({ ".sort-actions": [560, 644], ".toast": MESSAGE });
    render(<Page />);
    tell();
    expect(place().style.bottom).toBe("150px");
  });

  it("follows the bar that comes and goes while it is said", () => {
    lay({ ".sort-actions": [620, 700], ".toast": MESSAGE });
    const { rerender } = render(<Page bar={false} />);
    tell();
    expect(place().style.bottom).toBe("");
    rerender(<Page />);
    expect(place().style.bottom).toBe("90px");
    rerender(<Page bar={false} />);
    expect(place().style.bottom).toBe("");
    expect(pageFeet()).toEqual([]);
  });

  it("follows the bar as the page is scrolled", () => {
    lay({ ".sort-actions": [300, 380], ".toast": MESSAGE });
    const { container } = render(<Page />);
    tell();
    expect(place().style.bottom).toBe("");
    lay({ ".sort-actions": [620, 700], ".toast": MESSAGE });
    fireEvent.scroll(container.querySelector("main")!);
    expect(place().style.bottom).toBe("90px");
  });

  it("is measured again when another message is said: a longer one reaches higher", () => {
    // (the bar 100 above the page's end: a message of 60 stands under it, one of 200 on it)
    lay({ ".sort-actions": [520, 600], ".toast": MESSAGE });
    render(<Page />);
    tell();
    expect(place().style.bottom).toBe("");
    lay({ ".sort-actions": [520, 600], ".toast": [486, 686] });
    tell();
    expect(place().style.bottom).toBe("190px");
  });

  it("is as tall as what is said, not as its place, which a low window stretches from the page's top", () => {
    lay({ ".sort-actions": [300, 380], ".toast": MESSAGE, ".said-place": [8, 686] });
    render(<Page />);
    tell();
    expect(place().style.bottom).toBe("");
  });

  it("does not mind a bar under a book's page", () => {
    lay({ ".sort-actions": [620, 700], ".toast": MESSAGE });
    render(<Page under />);
    tell();
    expect(place().style.bottom).toBe("");
  });

  it("is where it was once nothing is said", () => {
    lay({ ".sort-actions": [620, 700], ".toast": MESSAGE });
    render(<Page />);
    tell();
    expect(place().style.bottom).toBe("90px");
    fireEvent.click(within(place()).getByRole("button", { name: "Close" }));
    expect(place().childElementCount).toBe(0);
    expect(place().style.bottom).toBe("");
  });
});
