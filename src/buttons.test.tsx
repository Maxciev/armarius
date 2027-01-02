// @vitest-environment jsdom
// What is a button (lot B of docs/DESIGN-AUDIT.md), and the covers shown whole on the wall (C8): the
// quiet button's ground and edge, the one turned off, the one held down, the links' height, one look
// for a link and one for a state, the small text, a cover of another shape. The style read is the one
// in force (`inForce`), theme by theme; what a browser lays out was measured in the preview.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import "./i18n";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { inForce, rulesOf, stylesheet } from "./testing/stylesheet";
import { BookCard } from "./components/BookCard";
import { VolumeRow } from "./components/VolumeRow";
import { applyTheme, type Theme } from "./theme";
import type { UnitResult, Volume } from "./types";
import en from "./locales/en.json";
import fr from "./locales/fr.json";

afterEach(() => {
  cleanup();
  document.body.innerHTML = "";
  applyTheme("light");
  localStorage.clear();
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

/** A named value where `element` stands: its own, else the nearest one above that has it. */
function named(element: Element, name: string): string | null {
  for (let at: Element | null = element; at; at = at.parentElement) {
    const own = (at as HTMLElement).style.getPropertyValue(name) || inForce(at, [name]);
    if (own) return resolved(at === element ? element : at, own);
  }
  return null;
}
/** A value with every `var()` in it answered, the innermost first. */
function resolved(element: Element, value: string): string {
  let out = value;
  for (let found; (found = /var\((--[\w-]+)(?:,\s*((?:[^()]|\((?:[^()]|\([^()]*\))*\))*))?\)/.exec(out));) {
    out = out.slice(0, found.index) + (named(element, found[1]) ?? found[2] ?? "none") + out.slice(found.index + found[0].length);
  }
  return out;
}
const drawn = (element: Element, names: string[], how = {}) => resolved(element, inForce(element, names, how) ?? "");
const pixels = (value: string) => Number(/([\d.]+)px/.exec(value)?.[1] ?? 0);

const button = (html: string) => {
  document.body.innerHTML = `<main>${html}</main>`;
  return document.querySelector("button")!;
};
/** How much of the ink a ground takes. */
const shade = (ground: string) => Number(/(\d+)%/.exec(ground)?.[1]);

describe("a quiet button", () => {
  it.each(["light", "dark", "oak", "walnut", "terminal", "printout"] as Theme[])("has the chips' ground and an edge in %s", (theme) => {
    applyTheme(theme);
    const quiet = button('<button class="secondary">Edit</button>');
    const line = named(document.documentElement, "--line-strong");
    expect(line).toBeTruthy();
    expect(drawn(quiet, ["border"])).toMatch(/^1px solid (?!transparent)/);
    const ground = drawn(quiet, ["background"]);
    expect(shade(ground)).toBe(6);
    // (the chip's: the same share of the ink over the same thing)
    const chip = button('<button class="chip">Sort</button>');
    const last = (value: string) => value.split(",").pop()!.trim();
    expect(shade(drawn(chip, ["background"]))).toBe(6);
    expect(last(ground)).toBe(last(drawn(chip, ["background"])));
  });

  it("stands on the line of the buttons beside it", () => {
    for (const row of ["folder-actions", "book-form-actions", "dup-actions", "head-actions", "sort-actions"]) {
      const quiet = button(`<div class="${row}"><button class="secondary">Cancel</button><button class="primary">Save</button></div>`);
      expect(inForce(quiet, ["margin", "margin-top"]), row).toBe("0");
    }
  });

  it("keeps what a dressed theme draws: its edge, and no ground", () => {
    applyTheme("tiles");
    const quiet = button('<button class="secondary">Edit</button>');
    expect(drawn(quiet, ["border"])).toBe(`1px solid ${named(document.documentElement, "--line-strong")}`);
    for (const theme of ["tiles", "neon", "lines", "grimoire"] as Theme[]) {
      applyTheme(theme);
      expect(shade(drawn(quiet, ["background"])), theme).toBe(0);
    }
  });

  it("has an edge under Grimoire's sky too, on the night and on its parchment", () => {
    applyTheme("grimoire");
    const night = drawn(button('<button class="secondary">Edit</button>'), ["border"]);
    const parchment = drawn(button('<div class="panel"><button class="secondary">Edit</button></div>'), ["border"]);
    for (const edge of [night, parchment]) expect(edge).toMatch(/^1px solid #[0-9a-f]{6}$/);
    expect(parchment).not.toBe(night);
  });
});

describe("over the lit traces of The Grid", () => {
  const ground = (html: string, asked: string) => {
    document.body.innerHTML = html;
    const element = document.querySelector(asked)!;
    return inForce(element, ["background"]) === null ? null : drawn(element, ["background"]);
  };
  const page = (theme: Theme) => {
    applyTheme(theme);
    return named(document.documentElement, "--bg")!;
  };
  it("a quiet button bare on the page stands on the page's ground, one on a panel on the panel's", () => {
    const bg = page("lines");
    for (const layer of ['<main><button class="secondary"></button></main>', '<div class="book-layer"><button class="secondary"></button></div>'])
      expect(ground(layer, "button")).toBe(`color-mix(in srgb, #eafcff 0%, ${bg})`);
    for (const box of ["panel", "book-files", "book-summary-part"])
      expect(ground(`<main><div class="${box}"><button class="secondary"></button></div></main>`, "button"), box).toMatch(/ 0%, transparent\)$/);
  });
  const BARE: [string, string, string][] = [
    ["a page's title", "<main><h1>Home</h1></main>", "h1"],
    ["a row's title", '<main><div class="home-row-head"><h2>To organize</h2></div></main>', "h2"],
    ["the way to all of a row", '<main><div class="home-row-head"><button class="link small">See all</button></div></main>', "button"],
    ["the way back", '<div class="book-layer"><button class="link small">Back</button></div>', "button"],
  ];
  it.each(BARE)("%s too, and in no other theme", (_, html, asked) => {
    const bg = page("lines");
    expect(ground(html, asked)).toBe(bg);
    for (const theme of ["light", "dark", "oak", "neon", "tiles", "grimoire"] as Theme[]) {
      const other = page(theme);
      expect([null, "none"], theme).toContain(ground(html, asked));
      expect(ground(html, asked), theme).not.toBe(other);
    }
  });
  it("leaves a panel's title its band", () => {
    page("lines");
    expect(ground('<main><section class="panel"><h2>Goals</h2></section></main>', "h2")).toMatch(/^linear-gradient/);
  });
  it("gives the frame of a row's first cover its room, the cover where it was", () => {
    page("lines");
    document.body.innerHTML = '<main><div class="home-covers"></div></main>';
    const row = document.querySelector(".home-covers")!;
    expect(inForce(row, ["margin-inline-start"])).toBe("calc(-1 * var(--space-5))");
    for (const name of ["padding-inline", "scroll-padding-inline"]) expect(inForce(row, [name]), name).toBe("var(--space-5)");
  });
});

describe("a chip turned on", () => {
  it("has a ring in the page's accent under Grimoire's sky, where its ink is lost", () => {
    applyTheme("grimoire");
    const ring = (pressed: boolean) => drawn(button(`<button class="chip" aria-pressed="${pressed}">All</button>`), ["box-shadow"]);
    expect(ring(true)).toBe(`0 0 0 2px ${named(document.documentElement, "--accent")}`);
    expect(ring(false)).toBe("none");
  });
});

describe("a card", () => {
  const edge = (name: string) => {
    document.body.innerHTML = `<main><div class="${name}"></div></main>`;
    return drawn(document.querySelector(`.${name}`)!, ["border"]);
  };
  it("has a line round it on listing paper, the quiet buttons'", () => {
    applyTheme("printout");
    const line = `1px solid ${named(document.documentElement, "--line-strong")}`;
    for (const name of ["panel", "empty", "import-bar", "series-card", "watch-bar", "book-table"]) expect(edge(name), name).toBe(line);
  });
  it.each(["light", "dark", "oak", "terminal", "grimoire"] as Theme[])("has none in %s", (theme) => {
    applyTheme(theme);
    expect(edge("panel")).toBe("");
  });
});

describe("a button turned off", () => {
  it.each(["light", "dark", "oak", "printout", "tiles", "neon", "lines"] as Theme[])("is fainter and has no dashes in %s", (theme) => {
    applyTheme(theme);
    for (const kind of ["primary", "secondary", "chip"]) {
      const off = button(`<button class="${kind}" disabled>Save</button>`);
      for (const names of [["border"], ["border-style"]]) expect(inForce(off, names) ?? "", kind).not.toContain("dashed");
      expect(inForce(off, ["color"]), kind).toContain("var(--muted) 80%");
      expect(shade(drawn(off, ["background"])), kind).toBe(4);
    }
  });

  it("nor in a menu", () => {
    for (const html of ['<div class="context-menu"><button disabled>Send</button></div>', '<button class="shelf-menu-item" disabled>Send</button>']) {
      const off = button(html);
      expect([inForce(off, ["border", "outline"]), inForce(off, ["border-style"])].join()).not.toContain("dashed");
    }
  });
});

describe("a button held down", () => {
  it("gives a little under the press, unless the system asks for less movement", () => {
    for (const kind of ["primary", "secondary", "chip"]) {
      const held = button(`<button class="${kind}" data-pressed>Read</button>`);
      expect(inForce(held, ["transform"]), kind).toBe("scale(0.97)");
      expect(inForce(held, ["transition"]), kind).toContain("transform var(--move)");
      expect(inForce(held, ["transform"], { lessMovement: true }), kind).toBe("none");
      // one turned off does not answer
      expect(inForce(button(`<button class="${kind}" data-pressed disabled>Read</button>`), ["transform"]), kind).not.toBe("scale(0.97)");
    }
  });
});

describe("a link in the page", () => {
  // (a line of the small text is 17 pixels high in the preview, the least of the fonts tried)
  const LINE = 16;
  it.each([
    ["alone", '<button class="link">Back</button>'],
    ["small", '<button class="link small">Read the e-reader again</button>'],
    ["under the search box", '<div class="search-tips"><button class="link small">Search tips</button></div>'],
  ])("has 24 pixels to press, %s", (_, html) => {
    expect(LINE + 2 * pixels(drawn(button(html), ["padding", "padding-block"]))).toBeGreaterThanOrEqual(24);
  });
});

describe("one look for a link, one for a state", () => {
  it("where to buy a volume and its page at the source are drawn alike; the first says that it unfolds", () => {
    const url = "https://www.wikidata.org/wiki/Q1";
    const volume: Volume = { position: 7, title: "The Last Tide", date: "2099-03-11", year: 2099, url, status: "upcoming", ownedBookId: null, firstSeen: 0, extra: false, publisher: null, isbn: null };
    const unit: UnitResult = {
      key: "tides",
      series: "Tides",
      cycle: null,
      status: "ok",
      source: "wikidata",
      sourceName: null,
      sourceUrl: null,
      error: null,
      checkedAt: 0,
      firstCheckedAt: 0,
      byCycle: false,
      volumes: [volume],
    };
    new Backend(madeUpBooks(1)).install();
    render(<VolumeRow unit={unit} volume={volume} series="Tides" onOpenSeries={() => {}} />);
    const buy = screen.getByRole("button", { name: "Where to buy" });
    expect([...buy.classList]).toEqual(["link", "small"]);
    expect(buy.getAttribute("aria-expanded")).toBe("false");
    expect(buy.hasAttribute("data-unfolds")).toBe(true);
    const source = document.querySelector(".volume-actions .link:not([data-unfolds])")!;
    for (const name of ["color", "font-size", "font-weight", "background", "border"]) expect(inForce(buy, [name]), name).toBe(inForce(source, [name]));
  });

  it("a state found right has the size of the other states", () => {
    document.body.innerHTML = '<span class="pill"></span><span class="pill pill-ok"></span>';
    const [plain, ok] = document.querySelectorAll(".pill");
    for (const name of ["padding", "font-size", "font-weight", "border"]) expect(inForce(ok, [name]), name).toBe(inForce(plain, [name]));
  });

  it("the messages' button says whose folder it opens", () => {
    expect(en.said.openFaults).toContain("error log");
    expect(fr.said.openFaults).toContain("journal des fautes");
  });
});

describe("the sizes of text", () => {
  const sizes = Object.assign(
    {},
    ...rulesOf(stylesheet())
      .filter((r) => r.selector === ":root" && !r.media)
      .map((r) => r.decls),
  ) as Record<string, string>;
  const texts = Object.keys(sizes).filter((name) => /^--text(-|$)/.test(name));

  it("are six, each its own, the small text at 13 pixels", () => {
    expect(texts).toHaveLength(6);
    expect(new Set(texts.map((name) => pixels(sizes[name]))).size).toBe(6);
    expect(pixels(sizes["--text-s"])).toBe(13);
  });

  it("are all there: no rule asks for one that is not", () => {
    const asked = new Set([...stylesheet().matchAll(/var\((--text-[\w-]+)\)/g)].map((m) => m[1]));
    expect([...asked].filter((name) => !texts.includes(name))).toEqual([]);
  });
});

describe("a cover on the wall", () => {
  const [book] = madeUpBooks(1);
  const show = (id: number, w: number, h: number) => {
    const { container, unmount } = render(<BookCard book={{ ...book, id }} src={`thumb-${id}.jpg`} />);
    const img = container.querySelector("img")!;
    Object.defineProperties(img, { naturalWidth: { value: w }, naturalHeight: { value: h } });
    fireEvent.load(img);
    return { cover: container.querySelector<HTMLElement>(".cover")!, img, unmount };
  };

  it("is as wide or as high as its picture, whole", () => {
    for (const [id, w, h, kind] of [
      [901, 400, 400, "wide"],
      [902, 600, 300, "wide"],
      [903, 300, 600, "tall"],
    ] as const) {
      const { cover } = show(id, w, h);
      expect(cover.dataset.shape).toBe(kind);
      expect(Number(cover.style.getPropertyValue("--shape"))).toBeCloseTo(w / h, 3);
      expect(inForce(cover, ["aspect-ratio"])).toBe("var(--shape)");
      cleanup();
    }
  });

  it("stands on its row: what a wide one leaves is above it, and a tall one is narrower, not higher", () => {
    const wide = show(904, 400, 400).cover;
    // (a place is 1.5 of the card's width high; a square cover takes 1 of it, and leaves the half)
    expect(inForce(wide, ["margin-top"])).toBe("var(--left-over)");
    expect(inForce(wide, ["--left-over"])).toBe("calc((1.5 - 1 / var(--shape)) * 100%)");
    cleanup();
    expect(inForce(show(905, 300, 600).cover, ["width"])).toBe("calc(var(--shape) * 150%)");
  });

  it("answers the pointer where its picture is, not in what is left of its place", () => {
    for (const [id, w, h] of [
      [909, 600, 300],
      [910, 300, 600],
    ] as const) {
      const { cover } = show(id, w, h);
      expect(inForce(cover.closest(".book-card")!, ["pointer-events"])).toBe("none");
      expect(inForce(cover, ["pointer-events"])).toBe("auto");
      cleanup();
    }
    // (the words under it, from side to side, and the little it rises by)
    const words = rulesOf(stylesheet()).find((r) => r.selector === ".book-card:has(> .cover[data-shape])::after")!;
    expect(words.decls).toMatchObject({ inset: "0", "margin-top": "calc(150% - 4px)", "pointer-events": "auto" });
    // (one that fills its place answers on the whole card, as before)
    expect(inForce(show(911, 400, 600).cover.closest(".book-card")!, ["pointer-events"])).toBeNull();
  });

  it("fills its place when it has its shape, or has no size of its own", () => {
    expect(show(906, 400, 600).cover.dataset.shape).toBeUndefined();
    cleanup();
    expect(show(907, 0, 0).cover.dataset.shape).toBeUndefined();
  });

  it("has its shape at once when the wall draws it again, and the place's when its picture fails", () => {
    show(908, 400, 400).unmount();
    const { container } = render(<BookCard book={{ ...book, id: 908 }} src="thumb-908.jpg" />);
    const cover = container.querySelector<HTMLElement>(".cover")!;
    expect(cover.dataset.shape).toBe("wide");
    fireEvent.error(container.querySelector("img")!);
    // (the same place in the page: `useSharp` measures it)
    expect(container.querySelector(".cover")).toBe(cover);
    expect(cover.dataset.shape).toBeUndefined();
    expect(cover.textContent).toContain(book.title);
  });
});
