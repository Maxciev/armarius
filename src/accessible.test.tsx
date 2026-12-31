// @vitest-environment jsdom
// What the design audit of December 2026 found wanting for the keyboard, the screen reader and a
// pointer that is not exact (docs/DESIGN-AUDIT.md, lot E): the way past the menu, the mark of the
// search box, lists and headings that say what they are, targets of 24 pixels, a book not rated.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { inForce, rulesOf, stylesheet } from "./testing/stylesheet";

afterEach(() => {
  localStorage.clear();
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function open() {
  const backend = new Backend(madeUpBooks(24));
  backend.install();
  backend.answer("book_cover_search", () => ({ covers: [], recommended: null, current: { w: 600, h: 900 }, warnings: [] }));
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books? · /);
  return { backend, user };
}

/** Pixels, from a named space or a sum of them. */
const VALUES = Object.assign(
  {},
  ...rulesOf(stylesheet())
    .filter((r) => r.selector === ":root" && !r.media)
    .map((r) => r.decls),
) as Record<string, string>;
const pixels = (value: string | null) => [...(value ?? "").replace(/var\((--[\w-]+)\)/g, (_, name: string) => VALUES[name] ?? "").matchAll(/([\d.]+)px/g)].reduce((sum, [, n]) => sum + Number(n), 0);

describe("the way past the menu", () => {
  it("is the first stop of Tab, and puts the keyboard at the page's head", async () => {
    const { user } = await open();
    (document.activeElement as HTMLElement | null)?.blur();
    await user.tab();
    const link = screen.getByRole("link", { name: "Go to the page" });
    expect(document.activeElement).toBe(link);
    await user.keyboard("{Enter}");
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1, name: "Library" })));
    // (the address stays: a page is not one of the browser's)
    expect(location.hash).toBe("");
  });

  it("leads to the book's page when one is over the page", async () => {
    const { user } = await open();
    await user.click(await screen.findByRole("button", { name: /^(Read)?Book 002(?!\d)/ }));
    const title = await screen.findByRole("heading", { level: 1, name: "Book 002" });
    const link = screen.getByRole("link", { name: "Go to the page" });
    link.focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(document.activeElement).toBe(title));
  });

  it("is out of sight until the keyboard is on it", () => {
    const rules = rulesOf(stylesheet()).filter((r) => r.selector.startsWith(".to-page"));
    expect(rules.find((r) => r.selector === ".to-page:not(:focus)")?.decls["clip-path"]).toBe("inset(50%)");
  });
});

describe("the search box", () => {
  it("is ringed when the keyboard is in it, as every other stop is", async () => {
    await open();
    const input = screen.getByRole("searchbox", { name: "Search" });
    input.focus();
    // (the box holds the field: the ring is drawn round the whole of it)
    expect(inForce(input.closest(".search")!, ["outline"])).toMatch(/^2px solid /);
  });

  it("is 24 pixels high at least where one clicks to type", async () => {
    await open();
    expect(pixels(inForce(screen.getByRole("searchbox", { name: "Search" }), ["min-height"]))).toBeGreaterThanOrEqual(24);
  });
});

describe("lists, headings and fields say what they are", () => {
  it("the menu's list holds its entries alone: the rule between two parts is none of them", async () => {
    await open();
    const nav = screen.getByRole("navigation", { name: "Main navigation" });
    const list = nav.querySelector("ul.nav")!;
    expect([...list.children].filter((child) => child.tagName !== "LI" || child.hasAttribute("role"))).toEqual([]);
    for (const entry of list.children) expect(within(entry as HTMLElement).getAllByRole("button")).not.toHaveLength(0);
    expect(nav.querySelectorAll(".nav-separator")).toHaveLength(1);
  });

  it("the filters' headings come right under the page's title", async () => {
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: /^Filters/ }));
    const panel = await screen.findByRole("dialog", { name: "Filters" });
    expect(within(panel).getAllByRole("heading", { level: 2 }).length).toBeGreaterThan(3);
    expect(within(panel).queryAllByRole("heading", { level: 3 })).toEqual([]);
  });

  it("the filters' headings are drawn as the small heads of the other menus, in every manner of title", () => {
    document.body.innerHTML = '<div class="filter-panel"><section><h2></h2></section></div><div class="shelf-menu"><h3></h3></div>';
    const root = document.documentElement;
    const manners = [...new Set([...stylesheet().matchAll(/:root\[(data-(?:titles|panels-title)[\w-]*)="([\w-]+)"\]/g)].map((m) => `${m[1]} ${m[2]}`))];
    expect(manners.length).toBeGreaterThan(6);
    for (const manner of manners) {
      const [name, value] = manner.split(" ");
      root.setAttribute(name, value);
      const drawn = (selector: string) =>
        ["font-family", "font-size", "font-weight", "letter-spacing", "text-transform", "color", "display"].map((d) => `${d}: ${inForce(document.querySelector(selector)!, [d]) ?? "inherit"}`);
      expect(drawn(".filter-panel h2"), manner).toEqual(drawn(".shelf-menu h3"));
      root.removeAttribute(name);
    }
    document.body.innerHTML = "";
  });

  it("one's own paint is a field of colour with its name, not a choice around a field", async () => {
    localStorage.setItem("armarius.theme", "compose:oak:paint-#336699");
    const { user } = await open();
    await user.click(screen.getByRole("button", { name: "Settings" }));
    const own = await screen.findByLabelText("Your colour");
    expect(own.getAttribute("type")).toBe("color");
    expect(own.closest("[role=radio]")).toBeNull();
    // the paint in use is said by the field, and drawn on its chip
    expect(own.getAttribute("aria-current")).toBe("true");
    expect(inForce(own.closest(".chip")!, ["font-weight"])).toBe("600");
  });
});

describe("what is pressed", () => {
  it("a star and a line that unfolds are 24 pixels at least", () => {
    document.body.innerHTML = '<div class="book-rating"><button class="book-star"></button></div><details><summary></summary></details><details class="book-about"><summary></summary></details>';
    const star = document.querySelector(".book-star")!;
    for (const side of ["min-width", "min-height"]) expect(pixels(inForce(star, [side])), side).toBeGreaterThanOrEqual(24);
    for (const line of document.querySelectorAll("summary")) expect(pixels(inForce(line, ["min-height"]))).toBeGreaterThanOrEqual(24);
    document.body.innerHTML = "";
  });
});

describe("the words under the covers of a bookcase", () => {
  it("are all in the title's ink on a light one, where they stand in the shelves' shadow", () => {
    // (light oak, on its darkest grain in that shadow: the series was at 3.3 to 1 beside the upright,
    // at 3.8 elsewhere, in the secondary ink made for the bare wood)
    document.body.innerHTML = '<div class="cover-grid shelves"><span class="book-title"></span><span class="book-sub"></span></div>';
    const root = document.documentElement;
    const ink = () => inForce(document.querySelector(".book-sub")!, ["color"]);
    const { theme } = root.dataset;
    try {
      for (const furniture of ["wood", "metal"]) {
        Object.assign(root.dataset, { furniture, theme: "light" });
        expect(ink(), furniture).toBe("var(--ink)");
        root.dataset.theme = "dark";
        expect(ink(), furniture).toBe("var(--muted)");
      }
      delete root.dataset.furniture;
      root.dataset.theme = "light";
      expect(ink()).toBe("var(--muted)");
    } finally {
      delete root.dataset.furniture;
      if (theme === undefined) delete root.dataset.theme;
      else root.dataset.theme = theme;
      document.body.innerHTML = "";
    }
  });
});

describe("a book not rated", () => {
  it("is said so by its stars, in words, until it has a rating", async () => {
    const { user } = await open();
    await user.click(await screen.findByRole("button", { name: /^(Read)?Book 002(?!\d)/ }));
    await screen.findByRole("heading", { level: 1, name: "Book 002" });
    const rating = screen.getByRole("radiogroup", { name: "My rating" });
    expect(rating.textContent).toContain("No rating");
    const said = document.getElementById(rating.getAttribute("aria-describedby") ?? "");
    expect(said?.textContent).toBe("No rating");
    await user.click(within(rating).getByRole("radio", { name: "4 stars" }));
    await waitFor(() => expect(rating.textContent).not.toContain("No rating"));
    expect(rating.hasAttribute("aria-describedby")).toBe(false);
  });
});
