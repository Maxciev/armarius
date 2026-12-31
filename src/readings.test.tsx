// @vitest-environment jsdom
// What was read, brought from another service's file (Settings › My library), drawn on the stand-in for
// Tauri. Reading the file, finding the books and writing the cards are the Rust side's: tested in
// `folder/readings/` and `folder/undo.rs`.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import type { ReadingFound, ReadingsLook, ReadingsToSend, Settings } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

const FILE = "C:/Users/me/Downloads/Biblio_export1.csv";

async function open(seen: (online: boolean, backend: Backend) => ReadingsLook) {
  const backend = new Backend(madeUpBooks(6).map((b) => ({ ...b, read: undefined })));
  backend.answer("plugin:dialog|open", () => FILE);
  backend.answer("readings_look", (args) => seen(!!args.online, backend));
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Settings" }));
  await user.click(await screen.findByRole("button", { name: "My library" }));
  await user.click(await screen.findByRole("button", { name: "Choose the exported file…" }));
  return { backend, user };
}

const found = (backend: Backend, id: number, more: Partial<ReadingFound> = {}): ReadingFound => {
  const book = backend.books.find((b) => b.id === id)!;
  return {
    id,
    uuid: book.uuid ?? "",
    title: book.title,
    authors: book.authors,
    status: "read",
    aside: false,
    toRead: false,
    finished: [],
    rating: null,
    by: "title",
    sure: true,
    begun: false,
    from: [book.title],
    ...more,
  };
};
const nothing: ReadingsLook = { kind: "babelio", lines: 4, found: [], same: 0, missing: [], left: { reviews: 0, shelves: 0 }, rounded: 0, askable: 0, unanswered: false, stopped: false };
const ticked = () =>
  within(screen.getByRole("region", { name: "Bring in what you read" }))
    .getAllByRole<HTMLInputElement>("checkbox")
    .map((box) => box.checked);

describe("the readings kept elsewhere", () => {
  it("are shown first, asked of the BnF on the user's word, then written as one gesture", async () => {
    const { user, backend } = await open((online, backend) => ({
      ...nothing,
      found: [found(backend, 1, { rating: 4.5 }), found(backend, 2, { sure: false }), ...(online ? [found(backend, 3, { status: "reading", by: "original", from: ["Un titre (1/2)"] })] : [])],
      missing: online ? [] : [{ title: "Un titre (1/2)", author: "Durand Zoé" }],
      askable: online ? 0 : 1,
    }));
    await screen.findByText("In the file: 4 books. New for your library: 2 books.");
    // the one that is not sure is not chosen; nothing is written, and nothing asked outside
    expect(ticked()).toEqual([true, false]);
    expect(backend.asked("readings_look")).toEqual([{ path: FILE, online: false }]);
    expect(backend.asked("readings_bring")).toEqual([]);

    const release = backend.hold("readings_look");
    await user.click(screen.getByRole("button", { name: "Search by original title" }));
    await act(() => backend.emit("readings-look", [0, 1]));
    await user.click(await screen.findByRole("button", { name: "Stop: Asking the BnF for the original titles" }));
    expect(backend.asked("cancel_readings_look")).toHaveLength(1);
    await act(release);
    await screen.findByText(/found by its original title/);
    expect(ticked()).toEqual([true, false, true]);
    expect(screen.queryByRole("button", { name: "Search by original title" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Import 2 books" }));
    await waitFor(() => expect(screen.getAllByRole("status").some((s) => s.textContent?.includes("Reading history brought in: 2 books"))).toBe(true));
    const plain = { finished: [], toRead: false, aside: false };
    expect(backend.asked("readings_bring")).toEqual([
      {
        books: [
          { id: 1, uuid: backend.books[0].uuid, status: "read", rating: 4.5, ...plain },
          { id: 3, uuid: backend.books[2].uuid, status: "reading", rating: null, ...plain },
        ],
        kind: "babelio",
      },
    ]);
    expect(backend.books.map((b) => b.read)).toEqual(["read", undefined, "reading", undefined, undefined, undefined]);

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.every((b) => b.read === undefined)).toBe(true));
  });

  it("chooses a book that was to check once the BnF makes it sure, and keeps out the one left out", async () => {
    const { user } = await open((online, backend) => ({
      ...nothing,
      found: [found(backend, 1), found(backend, 2, online ? { by: "original" } : { sure: false }), found(backend, 3, { sure: false })],
      askable: online ? 0 : 1,
    }));
    await screen.findByText("In the file: 4 books. New for your library: 3 books.");
    expect(ticked()).toEqual([true, false, false]);
    await user.click(screen.getAllByRole("checkbox")[0]);
    await user.click(screen.getByRole("button", { name: "Search by original title" }));
    await screen.findByText(/found by its original title/);
    expect(ticked()).toEqual([false, true, false]);
  });

  it("bring the days, the books set aside and those to read, and say what is left", async () => {
    const { user, backend } = await open((_, backend) => ({
      ...nothing,
      kind: "storygraph",
      found: [
        found(backend, 1, { rating: 3.5, finished: ["2024-08-02", "2026-03-14"] }),
        found(backend, 2, { status: null, aside: true }),
        found(backend, 3, { status: null, toRead: true }),
        found(backend, 4, { status: null, aside: true, begun: true, sure: false }),
      ],
      left: { reviews: 2, shelves: 5 },
      rounded: 1,
    }));
    await screen.findByText("In the file: 4 books. New for your library: 4 books.");
    const said = within(screen.getByRole("region", { name: "Bring in what you read" }))
      .getAllByRole("checkbox")
      .map((box) => box.closest("label")!.textContent!.split(" — ")[1]);
    expect(said).toEqual(["Read · Finished August 2, 2024 and March 14, 2026 · 3.5 ★", "Set aside", "To read", "Set aside · to check: you are reading it here"]);
    expect(ticked()).toEqual([true, true, true, false]);
    screen.getByText("Ratings rounded to the half star: 1 book");
    screen.getByText("Not brought in: reviews (2), shelves and tags (5).");

    const shelves = backend.asked("shelves").length;
    await user.click(screen.getByRole("button", { name: "Import 3 books" }));
    await waitFor(() => expect(backend.asked("shelves").length).toBeGreaterThan(shelves));
    expect((backend.asked("readings_bring")[0] as { kind: string }).kind).toBe("storygraph");
    expect(backend.books.map((b) => [b.read, b.finished])).toEqual([["read", "2026-03-14"], ["aside", undefined], ...Array.from({ length: 4 }, () => [undefined, undefined])]);
    expect(backend.shelves.find((s) => s.id === "to-read")?.books).toEqual([3]);
    // the shelf made by it shows in the menu
    await screen.findByRole("button", { name: /To read/ });

    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(backend.books.every((b) => b.read === undefined && b.finished === undefined)).toBe(true));
  });

  it("says a file that is not one, and a file with nothing new", async () => {
    let wrong = true;
    const { user } = await open(() => {
      if (wrong) throw { code: "notReadings", detail: FILE };
      return nothing;
    });
    expect((await screen.findByRole("alert")).textContent).toContain(`This file is not an export from Babelio, Goodreads or The StoryGraph: ${FILE}`);
    wrong = false;
    await user.click(screen.getByRole("button", { name: "Choose the exported file…" }));
    await screen.findByText("The file says nothing new about your library.");
    expect(screen.queryByRole("button", { name: /^Import/ })).toBeNull();
  });
});

/** Settings › My library, for someone whose key or sign-in lets Hardcover's shelves be asked for (or not). */
async function openHardcover(prepare: (backend: Backend) => void, shelves = true) {
  const backend = new Backend(madeUpBooks(6).map((b) => ({ ...b, read: undefined })));
  backend.hardcoverShelves = shelves;
  prepare(backend);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Settings" }));
  await user.click(await screen.findByRole("button", { name: "My library" }));
  await screen.findByRole("button", { name: "Choose the exported file…" });
  return { backend, user };
}

describe("the shelves at Hardcover", () => {
  it("are asked for without a file, shown as a file is, and brought in", async () => {
    const { user, backend } = await openHardcover((backend) =>
      backend.answer("readings_look", () => ({ ...nothing, kind: "hardcover", found: [found(backend, 1, { rating: 4.5 })], left: { reviews: 2, shelves: 0 } })),
    );
    const release = backend.hold("readings_look");
    await user.click(screen.getByRole("button", { name: "Read my Hardcover shelves" }));
    await act(() => backend.emit("readings-look", [200, 640]));
    await user.click(await screen.findByRole("button", { name: "Stop: Reading your Hardcover shelves" }));
    expect(backend.asked("cancel_readings_look")).toHaveLength(1);
    await act(release);
    await screen.findByText("On Hardcover: 4 books. New for your library: 1 book.");
    screen.getByText("Not brought in: reviews (2) and your lists.");
    expect(backend.asked("readings_look")).toEqual([{ path: null, online: false }]);
    await user.click(screen.getByRole("button", { name: "Import 1 book" }));
    await waitFor(() => expect(backend.books[0].read).toBe("read"));
    expect((backend.asked("readings_bring")[0] as { kind: string }).kind).toBe("hardcover");
  });

  it("are told only the books left chosen, once shown", async () => {
    const one = { status: null, rating: null, finished: [], there: null };
    const look: ReadingsToSend = {
      books: [
        { ...one, id: 1, title: "Mort", status: "read", rating: 4.5, finished: ["2024-08-02"], there: "reading" },
        { ...one, id: 2, title: "Eric", status: "toRead" },
        { ...one, id: 3, title: "Jingo", status: "aside", there: "reading" },
        { ...one, id: 4, title: "Thud!", rating: 3, there: "read" },
      ],
      same: 2,
      missing: 1,
    };
    const { user, backend } = await openHardcover((backend) => {
      backend.answer("readings_send_look", () => look);
      backend.answer("readings_send", () => ({ sent: 1, failed: 1, stopped: false, dated: ["Mort"] }));
    });
    await user.click(screen.getByRole("button", { name: "Send to Hardcover…" }));
    await screen.findByText("New for Hardcover: 4 books.");
    const region = within(screen.getByRole("region", { name: "Bring in what you read" }));
    const said = region.getAllByRole("checkbox").map((box) => box.closest("label")!.textContent!.split(" — ")[1]);
    expect(said).toEqual(["Read · Finished August 2, 2024 · 4.5 ★ · on Hardcover: Being read", "To read", "Set aside · on Hardcover: Being read", "3 ★"]);
    // one given up here that is being read there is for the user to say
    expect(ticked()).toEqual([true, true, false, true]);
    screen.getByText("Not found on Hardcover by ISBN: 1 book");
    screen.getByText(/Ctrl\+Z does not take it back/);
    expect(backend.asked("readings_send")).toEqual([]);

    await user.click(region.getAllByRole("checkbox")[1]);
    const release = backend.hold("readings_send");
    await user.click(screen.getByRole("button", { name: "Send 2 books" }));
    await user.click(await screen.findByRole("button", { name: "Stop: Sending to Hardcover" }));
    expect(backend.asked("cancel_readings_look")).toHaveLength(1);
    await act(release);
    const alert = (await screen.findByRole("alert")).textContent;
    expect(alert).toContain("Sent to Hardcover: 1 book");
    expect(alert).toContain("may show today as the day you finished: Mort");
    expect(backend.asked("readings_send")).toEqual([{ books: [{ id: 1 }, { id: 4 }] }]);
    screen.getByText(/Not sent: 1 book\. Look again/);
    // asked again before anything more is sent
    screen.getByRole("button", { name: "Send to Hardcover…" });
  });

  it("say what is missing: the key, or its leave; a stop is no failure", async () => {
    let code = "hardcoverNoLeave";
    const { user } = await openHardcover((backend) =>
      backend.answer("readings_send_look", () => {
        throw { code, detail: "" };
      }),
    );
    await user.click(screen.getByRole("button", { name: "Send to Hardcover…" }));
    expect((await screen.findByRole("alert")).textContent).toContain("does not allow Armarius to use your Hardcover shelves");
    code = "cancelled";
    await user.click(screen.getByRole("button", { name: "Send to Hardcover…" }));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    screen.getByRole("button", { name: "Read my Hardcover shelves" });
  });

  it("are not offered to someone who is not signed in and has no key", async () => {
    await openHardcover(() => undefined, false);
    screen.getByText("This needs you to be signed in to Hardcover, in Settings › Sources. If you already are, sign in once more.");
    expect(screen.queryByRole("button", { name: /Hardcover/ })).toBeNull();
  });

  it("open with a personal key, pasted under a sign-in made before they were asked for", async () => {
    const { user, backend } = await openHardcover((backend) => {
      const own = { ...(backend.settings() as Settings), hardcoverSignIn: true, hardcoverSignedIn: true, hasHardcoverToken: true };
      backend.answer("get_settings", () => own);
      backend.answer("set_hardcover_token", () => ({ ...own, hardcoverKeySaved: true, hardcoverShelves: true }));
      backend.answer("check_hardcover_token", () => true);
    }, false);
    await user.click(screen.getByRole("button", { name: "Sources" }));
    screen.getByText(/sign in, once more if you already are\. A personal key works too/);
    // (signed in, and no key: nothing to remove)
    const part = within(screen.getByRole("region", { name: "Hardcover" }));
    expect(part.queryByRole("button", { name: "Remove" })).toBeNull();
    await user.type(part.getByLabelText("Hardcover key"), "a-key{Enter}");
    await part.findByText("A personal key is saved. It is used when signing in is not enough, or has ended.");
    expect(backend.asked("set_hardcover_token")).toEqual([{ token: "a-key" }]);
    await screen.findByText("Hardcover accepts this key.");
    expect(part.queryByLabelText("Hardcover key")).toBeNull();
    await user.click(screen.getByRole("button", { name: "My library" }));
    await screen.findByRole("button", { name: "Read my Hardcover shelves" });
  });

  it("open once signed in again, for someone who signed in before they were asked for", async () => {
    const { user, backend } = await openHardcover((backend) => {
      const own = { ...(backend.settings() as Settings), hardcoverSignIn: true, hardcoverSignedIn: true, hasHardcoverToken: true };
      backend.answer("get_settings", () => own);
      backend.answer("hardcover_sign_in", () => ({ ...own, hardcoverShelves: true }));
    }, false);
    await user.click(screen.getByRole("button", { name: "Sources" }));
    const part = within(screen.getByRole("region", { name: "Hardcover" }));
    part.getByText(/only when you ask for it, in Settings › My library/);
    await user.click(part.getByRole("button", { name: "Sign in to Hardcover" }));
    await waitFor(() => expect(part.queryByRole("button", { name: "Sign in to Hardcover" })).toBeNull());
    expect(backend.asked("hardcover_sign_in")).toHaveLength(1);
    // signed in with their shelves: no key is asked for, and signing out stays
    expect(part.queryByLabelText("Hardcover key")).toBeNull();
    part.getByRole("button", { name: "Sign out" });
    await user.click(screen.getByRole("button", { name: "My library" }));
    await screen.findByRole("button", { name: "Read my Hardcover shelves" });
  });
});
