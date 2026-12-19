// @vitest-environment jsdom
// A narrow window (session 55 of the audit), drawn whole on the stand-in for Tauri: under 1,100
// pixels wide the menu's column is its icons, each named for the screen reader and under the
// pointer; its head, or Ctrl+F, opens it over the page; a page chosen, Escape or a click on the
// page closes it again. And what tells that a box scrolls.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { moreAt } from "./narrow";

const wide = window.matchMedia;

beforeEach(() => {
  // a window of 900 pixels: the rail's question is answered yes
  window.matchMedia = ((query: string) => ({ ...wide(query), matches: query.includes("max-width: 1099") })) as typeof window.matchMedia;
});

afterEach(() => {
  window.matchMedia = wide;
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function openNarrow() {
  new Backend(madeUpBooks(12)).install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  const nav = screen.getByRole("navigation", { name: "Main navigation" });
  return { user, nav };
}

describe("the menu of a narrow window", () => {
  it("is its icons, each named for the screen reader and under the pointer", async () => {
    const { nav } = await openNarrow();
    expect(nav.className).toContain("rail");
    expect(nav.className).not.toContain("open");
    // the name is there for the screen reader (hidden by the stylesheet), the count too
    const series = within(nav).getByRole("button", { name: /^Series/ });
    expect(series.title).toBe("Series");
    expect(within(nav).getByRole("button", { name: /^Settings/ }).title).toBe("Settings");
    expect(within(nav).getByRole("button", { name: /^Library/ }).textContent).toMatch(/Library\s*12/);
  });

  it("opens over the page from its head, and closes on a page chosen or on Escape", async () => {
    const { user, nav } = await openNarrow();
    const head = within(nav).getByRole("button", { name: "Main navigation" });
    expect(head.getAttribute("aria-expanded")).toBe("false");
    await user.click(head);
    expect(head.getAttribute("aria-expanded")).toBe("true");
    expect(nav.className).toContain("open");
    // opened, the names are shown: no name under the pointer
    expect(within(nav).getByRole("button", { name: /^Series/ }).title).toBe("");
    await user.click(within(nav).getByRole("button", { name: /^Series/ }));
    expect(await screen.findByRole("heading", { level: 1, name: "Series" })).toBeTruthy();
    expect(nav.className).not.toContain("open");
    // again, then Escape: closed, and the page keeps what it had
    await user.click(head);
    expect(nav.className).toContain("open");
    await user.keyboard("{Escape}");
    expect(nav.className).not.toContain("open");
  });

  it("opens when the search box takes the focus (Ctrl+F), and closes when the page is clicked", async () => {
    const { user, nav } = await openNarrow();
    await user.keyboard("{Control>}f{/Control}");
    await waitFor(() => expect(nav.className).toContain("open"));
    expect(document.activeElement).toBe(screen.getByRole("searchbox"));
    await user.keyboard("Book");
    // the page clicked: the column gives it back, the words stay, and the box is marked
    await user.click(screen.getByRole("heading", { level: 1, name: "Library" }));
    await waitFor(() => expect(nav.className).not.toContain("open"));
    expect((screen.getByRole("searchbox") as HTMLInputElement).value).toBe("Book");
    expect(screen.getByRole("searchbox").closest("label")?.className).toContain("searching");
  });
});

describe("what tells that a box scrolls", () => {
  it("names the edges with more beyond them", () => {
    expect(moreAt({ scrollTop: 0, scrollHeight: 500, clientHeight: 500 })).toBe("");
    expect(moreAt({ scrollTop: 0, scrollHeight: 800, clientHeight: 500 })).toBe("below");
    expect(moreAt({ scrollTop: 150, scrollHeight: 800, clientHeight: 500 })).toBe("above below");
    expect(moreAt({ scrollTop: 300, scrollHeight: 800, clientHeight: 500 })).toBe("above");
    // a pixel of rounding is not more to see
    expect(moreAt({ scrollTop: 1, scrollHeight: 801, clientHeight: 800 })).toBe("");
  });

  it("marks the menu's column, which scrolls in a short window", async () => {
    await openNarrow();
    const scroller = document.querySelector<HTMLElement>(".sidebar-scroll")!;
    // (every box of the test window is 700 tall; what it holds, as tall as one likes)
    fireEvent.scroll(scroller);
    expect(scroller.dataset.more).toBe("below");
  });
});
