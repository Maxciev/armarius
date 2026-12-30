// @vitest-environment jsdom
// What must not move under the hand (lot D of `docs/DESIGN-AUDIT.md`): a book opened in a tab, the
// table taken for the wall, a search; and what is laid over the foot of a page, whose last row can
// be brought out from under it. The positions themselves were measured in a browser (the journal,
// 2026-12-30); here, what they hang on.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { inForce, rulesOf, stylesheet } from "./testing/stylesheet";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function open(backend = new Backend(madeUpBooks(12))) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { user, backend };
}
const controls = () => [...document.querySelectorAll<HTMLElement>(".page-head :is([role='radio'], [aria-haspopup], .primary)")].map((one) => one.textContent);

describe("the reading tabs", () => {
  /** The page's own margin at the top, with the tabs above it or without. */
  function above(tabs: boolean, skin?: string) {
    if (skin) document.documentElement.dataset.skin = skin;
    document.body.innerHTML = `<div class="app"><div class="workspace">${tabs ? '<div class="tabs"></div>' : ""}<div class="workspace-body"><main class="content"></main></div></div></div>`;
    const taken = inForce(document.querySelector(".workspace-body")!, ["--above-page"]);
    const margin = inForce(document.querySelector(".workspace-body")!, ["margin", "margin-block", "margin-block-start"]);
    const padding = inForce(document.querySelector(".content")!, ["padding"]);
    const height = tabs ? inForce(document.querySelector(".tabs")!, ["height"]) : null;
    document.body.innerHTML = "";
    delete document.documentElement.dataset.skin;
    return { taken, margin, padding, height };
  }

  it("take the page's margin rather than push the page down", () => {
    for (const skin of [undefined, "oak"]) {
      const [without, withTabs] = [above(false, skin), above(true, skin)];
      // the page's title begins at one place, less what stands above the page: the desk, or the tabs
      expect(without.padding).toMatch(/^calc\(var\(--page-top\) - var\(--above-page/);
      expect(withTabs.padding).toBe(without.padding);
      expect(without.taken).toBe(skin ? "0px" : without.margin);
      expect(withTabs.taken).toBe("var(--tabs-height)");
      expect(withTabs.height).toBe("var(--tabs-height)");
      if (!skin) expect(withTabs.margin).toBe("0");
    }
  });

  it("are lower than where the title begins, for a pointer, for a finger and in a short window", () => {
    const px = (value: string | undefined) => Number(/^(\d+)px$/.exec(value ?? "")?.[1]);
    const said = rulesOf(stylesheet()).filter((rule) => "--page-top" in rule.decls);
    expect(said.length).toBe(3);
    const usual = px(said.find((rule) => rule.decls["--tabs-height"] && rule.selector === ":root")!.decls["--tabs-height"]);
    for (const { decls } of said) expect(px(decls["--page-top"])).toBeGreaterThanOrEqual((decls["--tabs-height"] ? px(decls["--tabs-height"]) : usual) + 8);
  });
});

describe("the Library's head", () => {
  it("has the same controls for the table as for the wall, “Group by” off, and says why", async () => {
    const { user } = await open();
    const wall = controls();
    await user.click(screen.getByRole("radio", { name: "Table" }));
    expect(controls()).toEqual(wall);
    const group = screen.getByRole("button", { name: "Group by" }) as HTMLButtonElement;
    expect(group.disabled).toBe(true);
    expect(group.title).toBe("The table is not grouped: only the covers are");
    await user.click(screen.getByRole("radio", { name: "Covers" }));
    expect((screen.getByRole("button", { name: "Group by" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("keeps the readers' names while words are looked for, and all it says on one line", async () => {
    const backend = new Backend(madeUpBooks(12));
    backend.readers = [{ key: "N1", name: "Kobo Libra 2", profile: "kobo", seenAt: "", books: [] }];
    const { user } = await open(backend);
    const legend = () => document.querySelector(".page-head .reader-legend");
    await waitFor(() => expect(legend()?.textContent).toContain("Kobo Libra 2"));
    await user.type(screen.getByRole("searchbox"), "Book 003");
    await screen.findByText(/^1 book for/);
    expect(legend()?.textContent).toContain("Kobo Libra 2");
    const notes = document.querySelector<HTMLElement>(".page-head .head-notes")!;
    expect(notes.contains(legend())).toBe(true);
    expect(inForce(notes, ["height"])).toBe("1.6em");
    for (const line of notes.querySelectorAll("p:not(.reader-legend)")) expect(inForce(line, ["white-space"])).toBe("nowrap");
  });
});

describe("the foot of a page", () => {
  it("has room under its last row while the bar of the books chosen is over it", async () => {
    const { user } = await open();
    const frame = document.querySelector<HTMLElement>(".workspace-body")!;
    const room = () => frame.style.getPropertyValue("--foot-room");
    expect(inForce(document.querySelector("main.content")!, ["padding"])).toMatch(/max\(var\(--space-28\), var\(--foot-room\)\)$/);
    expect(room()).toBe("");
    await user.keyboard("{Control>}a{/Control}");
    await waitFor(() => expect(room()).toMatch(/^\d+px$/));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(room()).toBe(""));
  });
});

describe("a short window", () => {
  const short = rulesOf(stylesheet()).filter((rule) => rule.media?.includes("(max-height: 720px)"));
  it("has a smaller title, a cover that leaves the book's buttons in sight, and a menu whose entries the fade does not hide", () => {
    expect(short.find((rule) => rule.selector === ".content h1")?.decls["font-size"]).toBe("min(var(--title-page), var(--title-short))");
    expect(short.find((rule) => rule.selector.includes(".book-side"))?.decls.width).toBe("min(100%, 24vh)");
    expect(short.find((rule) => rule.selector === '.sidebar-scroll[data-more="below"]')?.decls["mask-image"]).toContain("calc(100% - 14px)");
  });
});
