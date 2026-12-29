// @vitest-environment jsdom
// A note shown over the page of the book being read (session RD4 of the audit), on the stand-in of
// the engine: the call pressed is what the engine says of it (its event "link"), and the book is
// given by the test. Which links are calls, and what is a note, is in `footnotes.test.ts`.
//
// - A call shows its note; the page stays where it is. A link that is no call is left to the engine.
// - What looks like a call and leads to no note goes where the link went.
// - Escape, a click beside, the cross, another page, another panel close it; the focus goes back.
// - "Go to the note" goes there; it is not offered for a note its page hides.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import { BookReader } from "./components/BookReader";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, layPage, resetEngine, viewOf } from "./testing/foliate";
import { DEFAULT_LOOK } from "./reading";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

beforeEach(resetEngine);
afterEach(() => {
  takeInstalled();
  vi.restoreAllMocks();
});

const PAGE = `<p>It was late.<a id="r1" href="#n1" epub:type="noteref">1</a> The lamp<a id="r2" href="#n2" epub:type="noteref">2</a> was
  <a id="far" href="two.xhtml">in the other room</a>, <a id="gone" href="#gone">3</a>.</p>
  <div id="n1" epub:type="footnote"><p>A <i>made-up</i> hour. <a href="two.xhtml#x">See there</a>. <a href="#r1">↩</a></p></div>
  <aside id="n2" epub:type="footnote"><p>Of oil.</p></aside>`;

async function reading(look = DEFAULT_LOOK) {
  const backend = new Backend();
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.install();
  const nothing = () => {};
  const { container } = render(
    <BookReader
      {...{ book: madeUpBooks()[2], format: "EPUB", place: { format: "EPUB", cfi: "epubcfi(/6/40)", fraction: 0.4 }, start: null, look, wide: false, shown: true }}
      onArrived={nothing}
      onLook={nothing}
      onPlace={nothing}
      onBookChanged={nothing}
      onWide={nothing}
      onClose={nothing}
    />,
  );
  await screen.findByRole("button", { name: "Next page" });
  const view = viewOf(container);
  const doc = layPage(view, PAGE);
  Object.assign(view, {
    book: {
      sections: [{ resolveHref: (href: string) => (href.startsWith("#") ? `one.xhtml${href}` : href) }],
      resolveHref: (href: string) => ({ index: 0, anchor: (page: Document) => page.getElementById(href.split("#")[1] ?? "") }),
      isExternal: () => false,
    },
  });
  /** A link pressed, as the engine says it; whether the engine follows it itself. */
  const press = async (id: string) => {
    const a = doc.getElementById(id)!;
    let follows = true;
    await act(async () => {
      follows = view.dispatchEvent(new CustomEvent("link", { cancelable: true, detail: { a, href: a.getAttribute("href")!.replace(/^#/, "one.xhtml#") } }));
    });
    return follows;
  };
  return { user: userEvent.setup(), container, view, doc, press };
}

const note = () => screen.queryByRole("dialog", { name: "Note" });

describe("a note, over the page", () => {
  it("is shown by its call, and takes the focus; the page stays", async () => {
    const { press } = await reading();
    expect(await press("r1")).toBe(false);
    await waitFor(() => expect(note()).toBeTruthy());
    expect(note()!.querySelector(".reading-footnote-text")!.textContent).toBe("A made-up hour. See there. ");
    expect(note()!.querySelector("i")!.textContent).toBe("made-up");
    expect(document.activeElement).toBe(note());
    expect(engine.gone).toEqual([]);
  });

  it("is in the typeface of the page, one of the computer's own included", async () => {
    const { press } = await reading({ ...DEFAULT_LOOK, font: "own", ownFont: "Comic Sans MS" });
    await press("r1");
    await waitFor(() => expect(note()).toBeTruthy());
    expect(note()!.querySelector<HTMLElement>(".reading-footnote-text")!.style.fontFamily).toMatch(/^"?Comic Sans MS/);
  });

  it("leaves any other link to the engine, and follows itself the one that calls nothing", async () => {
    const { press } = await reading();
    expect(await press("far")).toBe(true);
    expect(engine.gone).toEqual([]);
    expect(await press("gone")).toBe(false);
    await waitFor(() => expect(engine.gone).toEqual(["one.xhtml#gone"]));
    expect(note()).toBeNull();
  });

  it("goes to the note, or to a place the note names; not to a note its page hides", async () => {
    const { user, press } = await reading();
    await press("r1");
    await user.click(within(note()!).getByRole("button", { name: "Go to the note" }));
    expect(note()).toBeNull();
    await press("r1");
    await user.click(within(note()!).getByRole("button", { name: "See there" }));
    expect(note()).toBeNull();
    expect(engine.gone).toEqual(["one.xhtml#n1", "two.xhtml#x"]);
    await press("r2");
    expect(note()!.textContent).toContain("Of oil.");
    expect(within(note()!).queryByRole("button", { name: "Go to the note" })).toBeNull();
  });

  it("is closed by Escape from the window or from the page, by a click beside and by its cross; the focus goes back to the call", async () => {
    const { user, container, doc, press } = await reading();
    const call = doc.getElementById("r1")!;
    const back = vi.spyOn(call, "focus");
    await press("r1");
    await user.keyboard("{Escape}");
    expect(note()).toBeNull();
    expect(back).toHaveBeenCalledTimes(1);
    await press("r1");
    fireEvent.keyDown(doc.body, { key: "Escape" });
    expect(note()).toBeNull();
    await press("r1");
    await user.click(container.querySelector(".reading-footnote-beside")!);
    expect(note()).toBeNull();
    await press("r1");
    await user.click(within(note()!).getByRole("button", { name: "Close the note" }));
    expect(note()).toBeNull();
    expect(back).toHaveBeenCalledTimes(4);
  });

  it("goes with its page, and when a panel is opened; the page said again keeps it", async () => {
    const { user, view, press } = await reading();
    const place = (cfi: string) => act(() => void view.dispatchEvent(new CustomEvent("relocate", { detail: { fraction: 0.4, cfi } })));
    await press("r1");
    place(view.lastLocation!.cfi!);
    expect(note()).toBeTruthy();
    place("epubcfi(/6/42)");
    expect(note()).toBeNull();
    await press("r1");
    await user.click(screen.getByRole("button", { name: "Contents" }));
    expect(note()).toBeNull();
  });

  it("is that of the last call pressed", async () => {
    const { press } = await reading();
    await press("r1");
    await press("r2");
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(note()!.textContent).toContain("Of oil.");
  });

  it("stands beside its call, inside the page", async () => {
    const { container, press } = await reading();
    // (jsdom lays nothing out: the sizes of a window of 480 by 300 are given)
    const stage = container.querySelector<HTMLElement>(".reading-stage")!;
    vi.spyOn(stage, "clientWidth", "get").mockReturnValue(410);
    vi.spyOn(stage, "clientHeight", "get").mockReturnValue(130);
    vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(394);
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(400);
    await press("r1");
    expect([note()!.style.left, note()!.style.top, note()!.style.maxHeight]).toEqual(["8px", "8px", "114px"]);
  });

  it("is as high as its words, whose height is seldom whole: nothing is left to scroll to", async () => {
    const { container, press } = await reading();
    const stage = container.querySelector<HTMLElement>(".reading-stage")!;
    vi.spyOn(stage, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(stage, "clientHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(105);
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 460, 105.4));
    await press("r1");
    expect(note()!.style.maxHeight).toBe("106px");
  });
});
