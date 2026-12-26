// @vitest-environment jsdom
// The home page (session 37 of the audit), drawn whole on the stand-in for Tauri. Each row is a
// question the index answers (the books added last, those never organized) or what Armarius keeps
// beside it (the release watch's new volumes), but "being read": the books open in the reader are
// kept on this computer (`reading.rs`, here `reading_memory`), not with the library, so that two
// computers sharing one library do not agree on what is being read, nor on the page Armarius
// opens on, until the place reached is kept with the library (1.x).
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { lastReadFirst, newInSeries, openingPage } from "./useHomePage";
import type { ReleaseStore } from "./types";
import { rulesOf, stylesheet } from "./testing/stylesheet";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const NOW = Date.now() / 1000;

/** Two books open in the reader: Book 003 read yesterday, Book 005 an hour ago. */
const BEING_READ = {
  tabs: ["uuid-3", "uuid-5"],
  active: null,
  places: {
    "uuid-3": { format: "EPUB", fraction: 0.25, at: new Date((NOW - 86_400) * 1000).toISOString() },
    "uuid-5": { format: "EPUB", fraction: 0.6, at: new Date((NOW - 3_600) * 1000).toISOString() },
  },
};

/** The release watch: one new volume of "Lanterns", seen yesterday, and one seen long ago. */
const WATCHED: ReleaseStore = {
  lastRun: null,
  units: {
    lanterns: {
      key: "lanterns",
      series: "Lanterns",
      cycle: null,
      status: "ok",
      source: "isfdb",
      sourceName: "Lanterns",
      sourceUrl: null,
      error: null,
      checkedAt: NOW,
      firstCheckedAt: NOW - 90 * 86_400,
      byCycle: false,
      volumes: [
        { position: 9, title: "The Ninth Lantern", date: null, year: 2027, url: null, status: "upcoming", ownedBookId: null, firstSeen: NOW - 86_400, extra: false, publisher: null, isbn: null },
        { position: 8, title: "The Old Lantern", date: null, year: 2020, url: null, status: "missing", ownedBookId: null, firstSeen: NOW - 80 * 86_400, extra: false, publisher: null, isbn: null },
      ],
    },
  },
} as unknown as ReleaseStore;

async function open(backend = new Backend()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByRole("heading", { level: 1 });
  return { backend, user };
}

function row(name: string): HTMLElement {
  return screen.getByRole("region", { name });
}

function titles(region: HTMLElement): string[] {
  return [...region.querySelectorAll(".book-card .book-title")].map((t) => t.textContent ?? "");
}

describe("the home page", () => {
  it("is not where Armarius opens with no book being read; its rows are those that hold something", async () => {
    const { user } = await open(new Backend(madeUpBooks(60)));
    await screen.findByText(/^\d+ books · /);
    await user.click(screen.getByRole("button", { name: "Home" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Home" })).toBeTruthy();
    await waitFor(() => expect(titles(row("Recently added"))).toHaveLength(20));
    expect(screen.queryByRole("region", { name: "Continue reading" })).toBeNull();
    expect(screen.queryByRole("region", { name: "New in your series" })).toBeNull();
    // the books added last first: the made-up books were added in month (n % 11) + 1
    expect(["Book 011", "Book 022", "Book 033", "Book 044", "Book 055"]).toContain(titles(row("Recently added"))[0]);
    // never organized: a dozen at most, the latest first after those above (none shown twice), and the page a click away
    await waitFor(() => expect(titles(row("To organize"))).toHaveLength(12));
    expect(titles(row("To organize")).filter((title) => titles(row("Recently added")).includes(title))).toEqual([]);
    await user.click(within(row("To organize")).getByRole("button", { name: "See all" }));
    expect(await screen.findByRole("heading", { level: 1, name: "To organize" })).toBeTruthy();
  });

  it("is where Armarius opens while a book is being read, the last read first, with how far", async () => {
    await open(new Backend().answer("reading_memory", () => BEING_READ));
    expect(await screen.findByRole("heading", { level: 1, name: "Home" })).toBeTruthy();
    await waitFor(() => expect(titles(row("Continue reading"))).toEqual(["Book 005", "Book 003"]));
    expect(row("Continue reading").querySelector(".book-sub")?.textContent).toBe("60% · Ada Lark");
  });

  it("leaves out a book organized, and says what the release watch found lately", async () => {
    const books = madeUpBooks(60).map((b) => (b.id % 2 === 0 ? { ...b, organized: true } : b));
    const { user } = await open(new Backend(books).answer("get_releases", () => WATCHED));
    await screen.findByText(/^\d+ books · /);
    await user.click(screen.getByRole("button", { name: "Home" }));
    await waitFor(() => expect(titles(row("To organize"))).toHaveLength(12));
    expect(titles(row("To organize")).filter((title) => Number(title.slice(5)) % 2 === 0)).toEqual([]);
    expect(titles(row("Recently added"))).toContain("Book 022");
    const found = await screen.findByRole("region", { name: "New in your series" });
    expect(titles(found)).toEqual(["The Ninth Lantern"]);
    await user.click(within(found).getByRole("button", { name: /The Ninth Lantern/ }));
    expect(await screen.findByRole("heading", { level: 1, name: "Lanterns" })).toBeTruthy();
  });

  it("is chosen for good, or never, in Settings", async () => {
    localStorage.setItem("armarius.opening", "library");
    await open(new Backend().answer("reading_memory", () => BEING_READ));
    await screen.findByText(/^\d+ books · /);
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Library");
    expect(openingPage("home", false)).toBe("home");
    expect(openingPage("reading", false)).toBe("library");
    expect(openingPage("reading", true)).toBe("home");
  });

  it("orders the books being read and the volumes found", () => {
    const books = madeUpBooks(5);
    const [three, five] = [books[2], books[4]];
    expect(lastReadFirst([three, five], BEING_READ.places).map((r) => [r.book.id, r.fraction])).toEqual([
      [5, 0.6],
      [3, 0.25],
    ]);
    // a book never turned a page in comes after, in the tabs' order
    expect(lastReadFirst([madeUpBooks(1)[0], three], BEING_READ.places).map((r) => r.book.id)).toEqual([3, 1]);
    expect(newInSeries(WATCHED, NOW).map((v) => v.volume.title)).toEqual(["The Ninth Lantern"]);
    expect(newInSeries(null)).toEqual([]);
  });

  // (the line under a row runs just under where a book's words end, `--shelf-under`: a room left
  // under the frame of a volume not owned put its title and its series on that line, in every
  // theme that draws one)
  it("puts the words of a volume not owned where a book's are, clear of the line under the row", () => {
    const frame = rulesOf(stylesheet()).filter((rule) => /\.gap-cover$/.test(rule.selector));
    expect(frame.length).toBeGreaterThan(0);
    for (const rule of frame) expect(Object.keys(rule.decls).filter((name) => name.startsWith("margin"))).toEqual([]);
  });
});
