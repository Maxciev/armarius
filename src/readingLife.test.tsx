// @vitest-environment jsdom
// A reading life in the window (docs/READING-LIFE.md, session RL2), drawn from `<App />` on the
// stand-in for Tauri: the card that asks a book's rating and its day, on its page and in the
// reader; the days on its page; "To read", ordered by hand; "Set aside"; the time read told; "My
// reading" and the goals.
import "./testing/window";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import { BookReader } from "./components/BookReader";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { resetEngine, viewOf } from "./testing/foliate";
import { installSpeech, voice } from "./testing/voices";
import { DEFAULT_LOOK } from "./reading";
import { TO_READ, dayOf, today } from "./readingLife";
import { keepSettings } from "./windowSettings";

vi.mock("./vendor/foliate-js/view.js", async () => (await import("./testing/foliate")).engineModule);

beforeEach(() => {
  resetEngine();
  localStorage.clear();
  keepSettings({ askRating: true });
});
afterEach(() => {
  vi.useRealTimers();
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function open(backend = new Backend(madeUpBooks(24))) {
  backend.answer("book_cover_search", () => ({ covers: [], recommended: null, current: { w: 600, h: 900 }, warnings: [] }));
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books? · /);
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  return { backend, user };
}
const cover = (title: string) => screen.findByRole("button", { name: new RegExp(`^(Read|Set aside)?${title}(?!\\d)`) });
async function openBook(title: string, backend?: Backend) {
  const opened = await open(backend);
  await opened.user.click(await cover(title));
  await screen.findByRole("heading", { level: 1, name: title });
  return opened;
}
const card = () => document.querySelector<HTMLElement>(".rating-card");
const menuOf = (user: ReturnType<typeof userEvent.setup>) => user.click(within(document.querySelector<HTMLElement>(".book-side")!).getByRole("button", { name: "More actions" }));
const held = (backend: Backend, id: number) => backend.books.find((b) => b.id === id)!;

describe("a book marked as read by hand", () => {
  it("asks its rating and its day on a card; nothing is written until it is saved, and no day unless one is given", async () => {
    const { backend, user } = await openBook("Book 002");
    await user.click(screen.getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(card()).toBeTruthy());
    const asked = within(card()!);
    expect(asked.getByRole("heading", { name: /Book 002/ })).toBeTruthy();
    // (often finished long ago: no day is proposed)
    expect(asked.getByRole("radio", { name: "No day" }).getAttribute("aria-checked")).toBe("true");
    await user.click(asked.getByRole("radio", { name: "4 stars" }));
    await user.click(asked.getByRole("radio", { name: "Today" }));
    expect(backend.asked("book_rate")).toEqual([]);
    expect(backend.asked("book_finished")).toEqual([]);
    await user.click(asked.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(card()).toBeNull());
    expect(backend.asked("book_finished")).toEqual([{ id: 2, days: [today()] }]);
    expect(backend.asked("book_rate")).toEqual([{ id: 2, rating: 4 }]);
    // the page shows both
    await waitFor(() =>
      expect(
        within(screen.getByRole("radiogroup", { name: "My rating" }))
          .getByRole("radio", { name: "4 stars" })
          .getAttribute("aria-checked"),
      ).toBe("true"),
    );
    expect(document.querySelectorAll(".finished-day")).toHaveLength(1);
  });

  it("is taken back gesture after gesture, then done again in the order it was made", async () => {
    const { backend, user } = await openBook("Book 002");
    await user.click(screen.getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(card()).toBeTruthy());
    await user.click(within(card()!).getByRole("radio", { name: "4 stars" }));
    await user.click(within(card()!).getByRole("radio", { name: "Today" }));
    await user.click(within(card()!).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(held(backend, 2).rating).toBe(8));
    const now = () => [held(backend, 2).read ?? null, held(backend, 2).finished ?? null, held(backend, 2).rating ?? null];
    const made = [
      [null, null, null],
      ["read", null, null],
      ["read", today(), null],
      ["read", today(), 8],
    ];
    await waitFor(() => expect(now()).toEqual(made[3]));
    (document.activeElement as HTMLElement).blur();
    for (const was of made.slice(0, 3).reverse()) {
      await user.keyboard("{Control>}z{/Control}");
      await waitFor(() => expect(now()).toEqual(was));
    }
    for (const is of made.slice(1)) {
      await user.keyboard("{Control>}{Shift>}z{/Shift}{/Control}");
      await waitFor(() => expect(now()).toEqual(is));
    }
  });

  it("is left alone by “Not now” and by Escape", async () => {
    const { backend, user } = await openBook("Book 002");
    await user.click(screen.getByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(card()).toBeTruthy());
    await user.click(within(card()!).getByRole("button", { name: "Not now" }));
    expect(card()).toBeNull();
    await user.click(screen.getByRole("button", { name: "Mark as unread" }));
    await user.click(await screen.findByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(card()).toBeTruthy());
    within(card()!).getByRole("button", { name: "Not now" }).focus();
    await user.keyboard("{Escape}");
    expect(card()).toBeNull();
    // (Escape closed the card, not the book's page)
    expect(screen.getByRole("heading", { level: 1, name: "Book 002" })).toBeTruthy();
    expect(backend.asked("book_rate")).toEqual([]);
    expect(backend.asked("book_finished")).toEqual([]);
  });

  it("asks nothing once Settings says so", async () => {
    keepSettings({ askRating: false });
    const { user } = await openBook("Book 002");
    await user.click(screen.getByRole("button", { name: "Mark as read" }));
    await screen.findByRole("button", { name: "Mark as unread" });
    expect(card()).toBeNull();
  });
});

it("the days a book was finished are added and taken off on its page, each a gesture Ctrl+Z takes back", async () => {
  const backend = new Backend(madeUpBooks(24));
  backend.life.read(2, true, "2024-05-01");
  const { user } = await openBook("Book 002", backend);
  const days = () => [...document.querySelectorAll(".finished-day")].map((day) => day.firstChild!.textContent);
  await waitFor(() => expect(days()).toEqual(["May 1, 2024"]));
  await user.click(screen.getByRole("button", { name: "Add a day" }));
  const box = document.querySelector<HTMLInputElement>(".finished-day-new input")!;
  await user.type(box, "2026-03-09");
  await user.click(within(document.querySelector<HTMLElement>(".finished-day-new")!).getByRole("button", { name: "Add a day" }));
  await waitFor(() => expect(days()).toEqual(["May 1, 2024", "March 9, 2026"]));
  await user.click(screen.getByRole("button", { name: /May 1, 2024/ }));
  await waitFor(() => expect(days()).toEqual(["March 9, 2026"]));
  await user.click(document.body);
  await user.keyboard("{Control>}z{/Control}");
  await waitFor(() => expect(days()).toEqual(["May 1, 2024", "March 9, 2026"]));
});

describe("“To read”", () => {
  it("is made by the first book put on it, ordered by its arrows, and left by a book once read", async () => {
    const { backend, user } = await openBook("Book 002");
    await menuOf(user);
    await user.click(screen.getByRole("menuitem", { name: "Read next" }));
    await waitFor(() => expect(backend.shelves[0]?.books).toEqual([2]));
    await menuOf(user);
    expect(screen.getByRole("menuitem", { name: "Take off “To read”" })).toBeTruthy();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: /Back/ }));
    // two more, from their covers' menu
    for (const title of ["Book 003", "Book 004"]) {
      await user.pointer({ keys: "[MouseRight]", target: await cover(title) });
      await user.click(await screen.findByRole("menuitem", { name: "Read next" }));
    }
    await waitFor(() => expect(backend.shelves[0].books).toEqual([2, 3, 4]));

    await user.click(await screen.findByRole("button", { name: /^To read/ }));
    await screen.findByRole("heading", { level: 1, name: "To read" });
    const order = () => [...document.querySelectorAll(".to-read-row bdi")].map((name) => name.textContent);
    await waitFor(() => expect(order()).toEqual(["Book 002", "Book 003", "Book 004"]));
    await user.click(screen.getByRole("button", { name: "Move “Book 004” up" }));
    await waitFor(() => expect(order()).toEqual(["Book 002", "Book 004", "Book 003"]));
    expect(backend.asked("shelf_order")).toEqual([{ id: TO_READ, books: [2, 4, 3] }]);
    // (its arrow keeps the focus: pressed again, it goes on)
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Move “Book 004” up");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(order()).toEqual(["Book 004", "Book 002", "Book 003"]));
    // at the head of the list, the other arrow has the focus
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Move “Book 004” down");

    // one read leaves it, and comes back with Ctrl+Z
    await user.click(screen.getByRole("button", { name: "Book 004" }));
    await user.click(await screen.findByRole("button", { name: "Mark as read" }));
    await waitFor(() => expect(backend.shelves[0].books).toEqual([2, 3]));
    await user.click(screen.getByRole("button", { name: /Back/ }));
    await waitFor(() => expect(order()).toEqual(["Book 002", "Book 003"]));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(order()).toEqual(["Book 004", "Book 002", "Book 003"]));
  });
});

describe("a book set aside", () => {
  it("says so on its page and on its cover, and is taken up again where it was", async () => {
    const { backend, user } = await openBook("Book 002");
    await menuOf(user);
    await user.click(screen.getByRole("menuitem", { name: "Set aside" }));
    await waitFor(() => expect(document.querySelector(".book-aside")?.textContent).toBe("Set aside"));
    expect(held(backend, 2).read).toBe("aside");
    await menuOf(user);
    await user.click(screen.getByRole("menuitem", { name: "Take it up again" }));
    await waitFor(() => expect(held(backend, 2).read).toBeUndefined());
    await waitFor(() => expect(document.querySelector(".book-aside")).toBeNull());
  });
});

describe("“My reading”", () => {
  const year = new Date().getFullYear();
  function read() {
    const backend = new Backend(madeUpBooks(24));
    backend.life.read(2, true, `${year}-01-01`);
    backend.life.read(3, true, `${year}-01-01`);
    backend.life.read(4, true, `${year - 1}-02-03`);
    backend.life.read(5, true, null);
    backend.life.stretches.push({ from: 0, to: 0.1, seconds: 3900, pages: 42, on: today() });
    return backend;
  }

  it("shows a year: its figures, its books with their day, what was read the most; and another year", async () => {
    const { user } = await open(read());
    await user.click(screen.getByRole("button", { name: "My reading" }));
    await screen.findByRole("heading", { level: 1, name: "My reading" });
    const total = async (name: string) => (await screen.findByRole("radio", { name: new RegExp(`^${name}`) })).querySelector(".year-measure-total")!.textContent;
    expect(await total("Books")).toBe("2");
    expect(await total("Pages")).toBe("42");
    expect(await total("Time")).toBe("1 hr 5 min");
    // the months, in a table for who does not see the bars
    const months = () => [...document.querySelectorAll(".year-figures")[0].querySelectorAll("td")].map((cell) => cell.textContent);
    expect(months()).toEqual(["2", ...Array(11).fill("0")]);
    const books = screen.getByRole("region", { name: `Finished in ${year}` });
    await waitFor(() => expect(within(books).getByText("Book 002")).toBeTruthy());
    expect(within(books).queryByText("Book 004")).toBeNull();
    // one read, its day not known
    expect(document.querySelector(".my-reading")!.textContent).toContain("1");
    await user.selectOptions(screen.getByRole("combobox", { name: "Year" }), String(year - 1));
    await waitFor(async () => expect(await total("Books")).toBe("1"));
    expect(months()[1]).toBe("1");
  });

  it("keeps the goals, says where they are on the home page too, and one met kindly, once", async () => {
    const { backend, user } = await open(read());
    await user.click(screen.getByRole("button", { name: "My reading" }));
    await user.click(await screen.findByRole("button", { name: "Set a goal" }));
    const goals = within(document.querySelector<HTMLElement>(".reading-goals")!);
    const [books, minutes, pages] = goals.getAllByRole("spinbutton");
    await user.type(books, "12");
    await user.type(minutes, "60");
    expect(pages).toBeTruthy();
    await user.click(goals.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.asked("set_goals")).toEqual([{ goals: { booksAYear: 12, minutesAWeek: 60, pagesAWeek: null } }]));
    await waitFor(() => expect(document.querySelectorAll(".goal-lines > li")).toHaveLength(2));
    const lines = [...document.querySelectorAll(".goal-lines > li")];
    expect(lines[0].textContent).toMatch(/2.*12/);
    expect(lines[0].querySelector(".goal-met")).toBeNull();
    expect(lines[1].querySelector(".goal-met")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Home" }));
    await waitFor(() => expect(document.querySelectorAll(".goal-lines > li")).toHaveLength(2));
  });

  it("a goal's box emptied takes the goal away", async () => {
    const backend = read();
    backend.life.goals = { booksAYear: 12, minutesAWeek: null, pagesAWeek: null };
    const { user } = await open(backend);
    await user.click(screen.getByRole("button", { name: "My reading" }));
    await user.click(await screen.findByRole("button", { name: "Change the goals" }));
    const goals = within(document.querySelector<HTMLElement>(".reading-goals")!);
    await user.clear(goals.getAllByRole("spinbutton")[0]);
    await user.click(goals.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.life.goals).toEqual({ booksAYear: null, minutesAWeek: null, pagesAWeek: null }));
    await screen.findByRole("button", { name: "Set a goal" });
  });
});

describe("in the reader", () => {
  async function reading(read?: "read") {
    const backend = new Backend();
    backend.answer("book_file", () => new ArrayBuffer(8));
    backend.install();
    if (read) backend.life.read(3, true, "2024-05-01");
    const nothing = () => {};
    const props = { format: "EPUB" as const, place: { format: "EPUB", cfi: "epubcfi(/6/40)", fraction: 0.4 }, start: null, look: DEFAULT_LOOK, wide: false };
    const drawn = (shown: boolean) => (
      <BookReader
        {...{ ...props, book: held(backend, 3), shown }}
        onArrived={nothing}
        onLook={nothing}
        onPlace={nothing}
        onBookChanged={() => rerender(drawn(shown))}
        onWide={nothing}
        onClose={nothing}
      />
    );
    const { container, rerender, unmount } = render(<p />);
    rerender(drawn(true));
    await screen.findByRole("button", { name: "Next page" });
    Object.assign(viewOf(container), { book: { sections: [{}] } });
    await waitFor(() => expect(viewOf(container).lastLocation).toBeTruthy());
    const place = (fraction: number) =>
      act(() => void viewOf(container).dispatchEvent(new CustomEvent("relocate", { detail: { fraction, cfi: `epubcfi(/6/${fraction})`, location: { current: fraction * 600, total: 600 } } })));
    return { backend, user: userEvent.setup(), place, hide: () => rerender(drawn(false)), unmount };
  }

  it("a book read once more to its end asks its rating, and today is one day more", async () => {
    const { backend, user, place } = await reading("read");
    for (let n = 1; n <= 12; n++) place(0.4 + n / 100);
    place(1);
    await waitFor(() => expect(card()).toBeTruthy(), { timeout: 4000 });
    expect(within(card()!).getByRole("radio", { name: "Today" }).getAttribute("aria-checked")).toBe("true");
    await user.click(within(card()!).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(backend.asked("book_finished")).toEqual([{ id: 3, days: ["2024-05-01", today()] }]));
  });

  it("a book read already and opened at its end asks nothing", async () => {
    const { place } = await reading("read");
    place(0.99);
    place(1);
    await new Promise((done) => setTimeout(done, 1800));
    expect(card()).toBeNull();
  });

  it("tells the time and the pages read when the book is left for another tab", async () => {
    const { backend, place, hide } = await reading();
    vi.useFakeTimers({ toFake: ["Date"] });
    const start = Date.now();
    for (let n = 1; n <= 3; n++) {
      vi.setSystemTime(start + n * 60_000);
      place(0.4 + n / 100);
    }
    hide();
    await waitFor(() => expect(backend.asked("reading_note")).toHaveLength(1));
    const { stretch } = backend.asked("reading_note")[0] as { stretch: { seconds: number; from: number; to: number } };
    expect(stretch.seconds).toBeGreaterThanOrEqual(179);
    expect(stretch.seconds).toBeLessThan(200);
    expect(stretch.to).toBeCloseTo(0.43);
  });

  it("a window minimised is not a book being read, unless it is read aloud", async () => {
    const minimised = (hidden: boolean) => {
      Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
      act(() => void document.dispatchEvent(new Event("visibilitychange")));
    };
    const system = installSpeech([voice("Hortense", "fr-FR"), voice("Aria", "en-US")]);
    try {
      for (const aloud of [false, true]) {
        const { backend, user, place, unmount } = await reading();
        if (aloud) await user.click(await screen.findByRole("button", { name: "Read aloud" }));
        vi.useFakeTimers({ toFake: ["Date"] });
        const start = Date.now();
        vi.setSystemTime(start + 60_000);
        place(0.41);
        minimised(true);
        if (aloud) expect(backend.asked("reading_note")).toEqual([]);
        else await waitFor(() => expect(backend.asked("reading_note")).toHaveLength(1));
        minimised(false);
        unmount();
        await waitFor(() => expect(backend.asked("reading_note")).toHaveLength(1));
        vi.useRealTimers();
        takeInstalled();
      }
    } finally {
      system.remove();
      Reflect.deleteProperty(document, "hidden");
    }
  });
});

it("a day is this computer's own", () => {
  expect(dayOf(new Date(2026, 0, 2, 0, 30))).toBe("2026-01-02");
  expect(TO_READ).toBe("to-read");
});
