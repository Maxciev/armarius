// @vitest-environment jsdom
// The pages one works in (lot F of docs/DESIGN-AUDIT.md): one level of panel and titles of the
// text's size (F1), a length for running text that the tables do not have (F2), what asks for a
// gesture first and marked on the E-reader page, the rest in one list (F3), "Edit" with the other
// actions of a book (F4), what the edge of a number means and a sign for each page of groups (F5).
// The style read is the one in force (`inForce`); where a table begins and how many characters a
// line has were measured in the preview.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { inForce } from "./testing/stylesheet";
import { MissingPage } from "./components/MissingPage";
import type { ReaderBook } from "./readers";
import type { Book, ReaderDevice, Settings, UnitResult, Volume } from "./types";

afterEach(() => {
  cleanup();
  document.body.innerHTML = "";
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const nothing = (value: string | null) => !value || /^(none|0|transparent)\b/.test(value);
/** A thing with a ground or an edge all round it, and round corners: what is seen as a box. */
function isBox(element: Element): boolean {
  if (
    element.closest("button, select, input, img, table, [role=table], .chips, .chip, .pill, .badge-ok, .badge-affiliate, .search, .book-nocover, .number-key-sign, .volume-number, [aria-hidden=true]")
  )
    return false;
  if (nothing(inForce(element, ["border-radius"]))) return false;
  return !nothing(inForce(element, ["background", "background-color"])) || !nothing(inForce(element, ["border"]));
}
/** The boxes drawn inside the panels of the page, by their class. */
const boxesInPanels = () => [...document.querySelectorAll(":is(.panel, .watch-bar) *")].filter(isBox).map((e) => e.className);

const volume = (position: number, title: string, status: Volume["status"], more: Partial<Volume> = {}): Volume => ({
  position,
  title,
  date: null,
  year: 1990,
  url: "https://example.org",
  status,
  ownedBookId: null,
  firstSeen: 0,
  extra: false,
  publisher: null,
  isbn: null,
  ...more,
});
const LANTERNS: UnitResult = {
  key: "Lanterns",
  series: "Lanterns",
  cycle: null,
  status: "ok",
  source: "isfdb",
  sourceName: "Lanterns",
  sourceUrl: null,
  error: null,
  checkedAt: 1_700_000_000,
  firstCheckedAt: 1_700_000_000,
  byCycle: false,
  volumes: [volume(1, "The First Lamp", "missing"), volume(2, "The Long Wick", "upcoming", { year: null, date: "2999-01-01" })],
};

function drawMissing() {
  const none = () => {};
  new Backend(madeUpBooks(3)).install();
  return render(
    <main className="content">
      <MissingPage
        store={{ units: { Lanterns: LANTERNS }, lastRun: null }}
        query=""
        settings={{ hasHardcoverToken: false, hardcoverSignIn: true } as Settings}
        running={false}
        onCheck={none}
        onOpenSettings={none}
        onOpenSeries={none}
        onOpenAssistant={none}
        onOpenBook={none}
      />
    </main>,
  );
}

const menuColumn = () => screen.getByRole("navigation", { name: "Main navigation" });
/** The window on the page the menu calls `name`. */
async function openPage(backend: Backend, name: string) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(menuColumn()).getByRole("button", { name: new RegExp(`^${name}`) }));
  await screen.findByRole("heading", { level: 1, name });
  return user;
}

/** Two books that hold the same file under two titles: the pair, and its caution. */
function twins(backend: Backend) {
  const twin = (book: Book) => ({ book, files: [{ format: "EPUB", size: 1e6 }], hasDescription: false });
  backend.answer("duplicates_find", () => [{ books: [twin(backend.books[0]), twin(backend.books[1])], reasons: ["sameFile"], cautions: ["differentTitles"], keep: 1, keepWhy: [] }]);
  return backend;
}

const KOBO: ReaderDevice = {
  root: "E:\\",
  transport: "disk",
  key: "kobo-1",
  name: "Kobo Libra 2",
  profile: "kobo",
  recognised: "auto",
  formats: ["KEPUB", "EPUB", "PDF"],
  booksFolder: "",
  firmware: "4.31.19086",
  freeBytes: 1e10,
  totalBytes: 3e10,
  onDevice: [],
};
/** A Kobo with two books to refresh, an old firmware and books marked as read at this plug; `quiet`: nothing to do. */
function plugged(quiet = false) {
  const backend = new Backend(madeUpBooks(12));
  backend.plugged = [KOBO];
  const held = (book: Book, n: number): ReaderBook => ({
    path: `${book.title}.kepub.epub`,
    title: book.title,
    authors: book.authors,
    book: book.id,
    source: "armarius",
    read: null,
    outdated: n < 2 && !quiet ? ["title"] : [],
    series: null,
    seriesIndex: null,
    format: "KEPUB",
    size: 1000,
  });
  backend.answer("device_shelf", () => ({
    books: backend.books.map(held),
    markedRead: quiet ? [] : [backend.books[3].id],
    latestFirmware: quiet ? "4.31.19086" : "4.38.23648",
    marked: [],
    writable: true,
  }));
  return backend;
}

describe("F1: one level of panel, and titles of the text's size", () => {
  it("on Missing books, its note and where to buy a volume included", async () => {
    drawMissing();
    await userEvent.setup().click(screen.getAllByRole("button", { name: /^Where to buy/ })[0]);
    await waitFor(() => expect(document.querySelector(".buy-panel")).toBeTruthy());
    expect(document.querySelector(".watch-note")).toBeTruthy();
    expect(boxesInPanels()).toEqual([]);
  });

  it("on To organize, two books said to be the same included", async () => {
    await openPage(twins(new Backend(madeUpBooks(6))), "To organize");
    await waitFor(() => expect(document.querySelectorAll(".dup-book")).toHaveLength(2));
    expect(boxesInPanels()).toEqual([]);
    // the one kept is still told apart: its round, and the ring of its cover
    const kept = document.querySelector(".dup-book[data-chosen]")!;
    expect(within(kept as HTMLElement).getByRole<HTMLInputElement>("radio").checked).toBe(true);
    expect(inForce(kept.querySelector("img, .book-nocover")!, ["outline"])).toContain("var(--accent)");
  });

  it("on the E-reader page", async () => {
    await openPage(plugged(), "E-reader");
    await screen.findByRole("button", { name: "Refresh 2 books" });
    expect(boxesInPanels()).toEqual([]);
  });

  it("in Settings, the text to copy for a theme included", async () => {
    await openPage(new Backend(madeUpBooks(12)), "Settings");
    await waitFor(() => expect(document.querySelector(".panel .theme-prompt")).toBeTruthy());
    expect(boxesInPanels().filter((name) => name.includes("theme-prompt"))).toEqual([]);
    // (between two lines, on the panel's ground, with the panel's inks)
    const text = document.querySelector(".theme-prompt")!;
    expect(inForce(text, ["border-block"])).toBe("1px solid var(--line-strong)");
    expect(inForce(text, ["background", "background-color"])).toBeNull();
  });

  it("the title of a working panel is a step above its text, no more", async () => {
    await openPage(twins(new Backend(madeUpBooks(6))), "To organize");
    const title = await screen.findByRole("heading", { level: 2, name: "Duplicates" });
    expect(inForce(title, ["font-size"])).toBe("var(--text-l)");
    cleanup();
    drawMissing();
    for (const heading of screen.getAllByRole("heading", { level: 2 })) expect(inForce(heading, ["font-size"]), heading.textContent!).toBe("var(--text-l)");
  });
});

describe("F2: running text stops at a length that is read", () => {
  const drawn = (html: string) => {
    document.body.innerHTML = `<main class="content">${html}</main>`;
    return document.querySelector("[data-it]")!;
  };
  it("a paragraph of a page, in a panel or not, and a note", () => {
    for (const html of ["<p data-it></p>", '<section class="panel"><p class="muted" data-it></p></section>', '<ul class="asks"><li class="ask"><div class="ask-said"><p data-it></p></div></li></ul>'])
      expect(inForce(drawn(html), ["max-width"]), html).toBe("var(--measure)");
  });
  it("a message's ground goes across the page, its words do not", () => {
    const banner = drawn('<p class="banner" data-it></p>');
    expect(inForce(banner, ["max-width"])).toBe("none");
    expect(inForce(banner, ["padding", "padding-inline-end"])).toContain("var(--past-measure)");
  });
  it("a table, a list and the wall keep the whole width", () => {
    for (const html of ['<div class="book-table" data-it></div>', '<ul class="volumes" data-it></ul>', '<section class="panel working" data-it></section>'])
      expect(inForce(drawn(html), ["max-width"]) ?? "none", html).toBe("none");
  });
});

describe("F3: what asks for a gesture comes first on the E-reader page", () => {
  it("each on its line, all marked alike, before what is only good to know", async () => {
    await openPage(plugged(), "E-reader");
    const refresh = await screen.findByRole("button", { name: "Refresh 2 books" });
    const asks = [...document.querySelectorAll(".ask")];
    expect(asks.map((ask) => ask.querySelector(".ask-said p")!.textContent)).toEqual([expect.stringMatching(/^2 books on the e-reader no longer match/), "E-reader software: 4.31.19086"]);
    for (const ask of asks) expect(ask.querySelectorAll(".ask-mark")).toHaveLength(1);
    expect(asks[0].contains(refresh)).toBe(true);
    const facts = document.querySelector(".reader-facts")!;
    expect(asks[1].compareDocumentPosition(facts) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // the facts are one list, in one look: no banner, no line of another size
    expect(facts.querySelectorAll(".banner, p")).toHaveLength(0);
    expect(facts.textContent).toContain("On the e-reader: 12 books");
    expect(document.querySelector("section.panel .banner")).toBeNull();
    // and the books on the reader come right after, with no panel between
    expect(document.querySelectorAll(".panel")[1].textContent).toMatch(/^On the e-reader/);
  });

  it("shows no such line when nothing is asked, and the firmware is a fact", async () => {
    await openPage(plugged(true), "E-reader");
    await waitFor(() => expect(document.querySelector(".reader-facts")?.textContent).toContain("On the e-reader: 12 books"));
    expect(document.querySelector(".asks")).toBeNull();
    expect(document.querySelector(".reader-facts")!.textContent).toContain("4.31.19086");
  });
});

describe("F4: a book's page", () => {
  it("has “Edit” with its other actions, and part titles no smaller than what they head", async () => {
    const backend = new Backend(madeUpBooks(24));
    backend.install();
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText(/^\d+ books · /);
    await user.click((await screen.findAllByRole("button", { name: /^(Read)?Book \d+/ }))[0]);
    const files = await screen.findByRole("heading", { level: 2, name: "Files" });
    const edit = screen.getByRole("button", { name: "Edit" });
    const actions = edit.closest(".book-do")!;
    expect(actions).toBeTruthy();
    expect(within(actions as HTMLElement).getByRole("button", { name: "Read" })).toBeTruthy();
    expect(inForce(files, ["font-size"])).toBe("var(--text)");
    expect(inForce(files, ["color"])).not.toBe("var(--muted)");
  });
});

describe("F5: signs that are explained, and each page its own", () => {
  it("says beside each list what the edge of its numbers means", () => {
    drawMissing();
    const of = (title: string) => screen.getByRole("region", { name: title });
    expect(within(of("Coming soon")).getByText("Not out yet").className).toContain("upcoming");
    expect(within(of("Missing from your series")).getByText("Out, not in your library")).toBeTruthy();
    // the sample is drawn as the numbers are
    const edge = (scope: HTMLElement, selector: string) => {
      const element = scope.querySelector(selector)!;
      return inForce(element, ["border-color"]) ?? inForce(element, ["border"]);
    };
    for (const title of ["Coming soon", "Missing from your series"]) {
      const number = edge(of(title), ".volume-number")!;
      const sample = edge(of(title), ".number-key-sign")!;
      expect(/var\(--[\w-]+\)/.exec(sample)?.[0], title).toBe(/var\(--(?!line)[\w-]+\)/.exec(number)?.[0]);
    }
  });

  it("Series, Authors and Tags bear the sign the menu gives them, on the page and on its cards", async () => {
    const signs = new Set<string>();
    for (const name of ["Series", "Authors", "Tags"]) {
      await openPage(new Backend(madeUpBooks(24)), name);
      const inMenu = within(menuColumn())
        .getByRole("button", { name: new RegExp(`^${name}`) })
        .querySelector("svg")!.innerHTML;
      expect(screen.getByRole("heading", { level: 1, name }).querySelector("svg")?.innerHTML, name).toBe(inMenu);
      const cards = await waitFor(() => {
        const found = [...document.querySelectorAll(".card-name")];
        expect(found.length).toBeGreaterThan(0);
        return found;
      });
      for (const card of cards) expect(card.querySelector("svg")?.innerHTML, `${name}: ${card.outerHTML}`).toBe(inMenu);
      signs.add(inMenu);
      cleanup();
      takeInstalled();
    }
    expect(signs.size).toBe(3);
  });
});
