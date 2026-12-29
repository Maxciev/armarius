// @vitest-environment jsdom
// A book read on several computers (session RD9 of the audit; docs/READER.md, decision 6), in the
// whole window drawn on the stand-ins for Tauri and for the reading engine.
//
// - A book opens at the latest page any computer left; when it is another's, the window says whose,
//   and the page this one had is one press away.
// - Another computer's places arriving while Armarius is open are taken, but for the book being read.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { engine, resetEngine } from "./testing/foliate";
import { placesAgain, readMemory } from "./reading";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

beforeEach(resetEngine);
afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const HERE = { format: "EPUB", cfi: "here.xhtml", fraction: 0.2, at: "2026-12-01T10:00:00Z" };
const THERE = { format: "EPUB", cfi: "epubcfi(/6/40)", fraction: 0.4, at: "2026-12-02T10:00:00Z", from: "Laptop", here: HERE };

async function reading(place: object) {
  const backend = new Backend(madeUpBooks()).answer("reading_memory", () => ({ tabs: ["uuid-3"], active: "uuid-3", places: { "uuid-3": place } }));
  backend.answer("book_file", () => new ArrayBuffer(8));
  backend.install();
  const { container } = render(<App />);
  await waitFor(() => expect(container.querySelector<HTMLInputElement>(".reading-progress")?.disabled).toBe(false));
  return { backend, container, user: userEvent.setup() };
}
const SAID = "This is the page reached on “Laptop”.";
const said = () => document.querySelector(".said-place")?.textContent ?? "";

describe("the page another computer left", () => {
  it("is where the book opens; whose it is is said, and this computer's own is a step back", async () => {
    const { user, container } = await reading(THERE);
    expect(container.querySelector(".reading-percent")?.textContent).toMatch(/40/);
    await waitFor(() => expect(said()).toContain(SAID));
    // in the bar too, once the message is gone
    expect(screen.getAllByRole("button", { name: "Back to where I was" }).some((button) => button.closest(".reading-bar"))).toBe(true);
    expect(engine.gone).toEqual([]);
    await user.click(screen.getAllByRole("button", { name: "Back to where I was" }).find((button) => button.closest(".said-place"))!);
    expect(engine.gone).toEqual(["here.xhtml"]);
  });

  it("in a book never opened here has nothing to go back to", async () => {
    await reading({ ...THERE, here: null });
    await waitFor(() => expect(said()).toContain(SAID));
    expect(screen.queryByRole("button", { name: "Back to where I was" })).toBeNull();
  });

  it.each([
    ["is this computer's", { from: null, here: null }],
    ["is the very page this one had", { here: { ...THERE, from: undefined, here: undefined } }],
  ])("is not spoken of when it %s", async (_, change) => {
    await reading({ ...THERE, ...change });
    expect(said()).not.toContain("page reached");
    expect(screen.queryByRole("button", { name: "Back to where I was" })).toBeNull();
  });

  it("arriving while Armarius is open is taken, but for the book being read", async () => {
    const { backend } = await reading({ ...HERE, cfi: "epubcfi(/6/20)" });
    let places: object = {};
    backend.answer("reading_memory", () => ({ tabs: [], places }));
    places = { "uuid-3": THERE, "uuid-4": { ...THERE, here: null } };
    const asked = () => backend.calls.filter(({ cmd }) => cmd === "reading_memory").length;
    const before = asked();
    await act(async () => void (await backend.emit("places-changed", null)));
    await waitFor(() => expect(asked()).toBe(before + 1));
    // (the tab and its page are as they were)
    expect(document.querySelector(".reading-progress")).toBeTruthy();
    expect(engine.opened).toBe(1);

    const now = readMemory({ places: { "uuid-3": HERE, "uuid-5": HERE } }).places;
    const given = readMemory({ places }).places;
    expect(placesAgain(now, given, ["uuid-3"])).toEqual({ "uuid-3": now["uuid-3"], "uuid-4": given["uuid-4"] });
    expect(given["uuid-3"]).toMatchObject({ from: "Laptop", here: { fraction: 0.2, cfi: "here.xhtml" } });
  });
});
