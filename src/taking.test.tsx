// @vitest-environment jsdom
// A library taken from a computer (EV6 of docs/AUDIT.md), as a phone's window shows it: the first
// minute (the address, the password, what to take, the books coming one by one), then Settings ›
// My library. No other Armarius is there: the Rust side is stood in for (it is tried in `taking.rs`).
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";
import { saidNow } from "./messages";
import type { TakenFrom, TakingOffer, TakingReport } from "./taking";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const OFFER: TakingOffer = {
  address: "http://192.168.1.20:8380",
  name: "Library PC",
  books: 120,
  shelves: [
    { id: "r", name: "To read", kind: "toRead", books: 4 },
    { id: "s", name: "The sea", books: 12 },
  ],
};
const REPORT: TakingReport = { taken: 0, changed: 0, total: 0, left: 0, failed: [], stopped: null };

/** A phone; `from`, once books were taken. `end` ends the taking under way. */
function phone(from: TakenFrom | null = null) {
  const backend = new Backend(from ? madeUpBooks(3) : []);
  let library = !!from;
  let known = from;
  let end: (report: TakingReport) => void = () => {};
  backend.answer("app_info", () => ({ version: "0.4.0", updates: false, phone: true }));
  backend.answer("get_library", () => (library ? backend.view() : null));
  backend.answer("taking_state", () => ({ possible: true, from: known, hasPassword: !!known, keysInVault: false }));
  backend.answer("taking_look", () => OFFER);
  backend.answer("taking_start", async (args) => {
    library = true;
    await backend.emit("taking-view", backend.view());
    return new Promise<TakingReport>((done) => {
      end = (report) => {
        known = { address: args.address as string, name: OFFER.name, shelves: args.shelves as string[] | null, last: report.stopped ? null : "2026-12-29T10:00:00Z" };
        done(report);
      };
    });
  });
  backend.answer("taking_forget", () => {
    known = null;
    return { possible: true, from: null, hasPassword: false, keysInVault: false };
  });
  backend.install();
  render(<App />);
  return { backend, user: userEvent.setup(), end: (report: Partial<TakingReport>) => act(async () => end({ ...REPORT, ...report })) };
}

const button = (name: string) => screen.getByRole<HTMLButtonElement>("button", { name });
const said = () => saidNow().map((message) => message.text);

async function connect(user: ReturnType<typeof userEvent.setup>) {
  await user.type(await screen.findByRole("textbox", { name: "Address of the computer" }), "192.168.1.20");
  expect(button("Connect").disabled).toBe(true);
  await user.type(screen.getByLabelText("Password"), "a lantern");
  await user.click(button("Connect"));
}

async function settings(user: ReturnType<typeof userEvent.setup>) {
  await user.click(within(await screen.findByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Settings\b/ }));
  await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "My library" }));
  return within(await screen.findByRole("region", { name: "Take books from your computer" }));
}

describe("a phone takes its books from a computer", () => {
  it("asks for no folder: the address, the password, then the books come one by one", async () => {
    const { backend, user, end } = phone();
    expect(await screen.findByRole("heading", { level: 1, name: "Take books from your computer" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /folder/ })).toBeNull();
    expect(backend.asked("library_proposed")).toEqual([]);
    await connect(user);
    expect(backend.asked("taking_look")).toEqual([{ address: "192.168.1.20", password: "a lantern" }]);
    expect((await screen.findByText("Books: 120", { exact: false })).textContent).toBe("Library PC · Books: 120");
    // the whole library, unless shelves are chosen
    expect(screen.getByRole<HTMLInputElement>("radio", { name: "The whole library" }).checked).toBe(true);
    await user.click(button("Take these books"));
    expect(backend.asked("taking_start")).toEqual([{ address: OFFER.address, password: "a lantern", shelves: null }]);

    // the wall at once, and each book as it comes; how far it is, and its Stop
    expect(await screen.findByRole("heading", { level: 1, name: "Library" })).toBeTruthy();
    const books = madeUpBooks(2);
    backend.books.push(...books);
    await act(() => backend.emit("library-changed", { whole: false, books, gone: [] }));
    await waitFor(() => expect(screen.getAllByRole("button", { name: /^(Read)?Book 00\d/ })).toHaveLength(2));
    await act(() => backend.emit("taking-progress", { done: 2, total: 120, title: "Book 003", came: 1, size: 2 }));
    const work = within(await screen.findByRole("region", { name: "Under way" }));
    expect(work.getByText("Taking books from the computer")).toBeTruthy();
    expect(work.getByText("2 of 120")).toBeTruthy();
    backend.answer("taking_cancel", () => null);
    await user.click(work.getByRole("button", { name: /^Stop/ }));
    expect(backend.asked("taking_cancel")).toHaveLength(1);
    await end({ taken: 2, total: 120, stopped: { code: "cancelled", detail: "" } });
    expect(said()).toEqual(["New books: 2. Books updated: 0. Stopped. The books already taken are here; start again to take the rest."]);
  });

  it("takes the shelves chosen, and none is no choice", async () => {
    const { backend, user } = phone();
    await connect(user);
    await user.click(await screen.findByRole("radio", { name: "Only these shelves" }));
    expect(button("Take these books").disabled).toBe(true);
    const shelves = within(screen.getByRole("list", { name: "Only these shelves" }));
    expect(shelves.getAllByRole("checkbox")).toHaveLength(2);
    await user.click(shelves.getByRole("checkbox", { name: /The sea/ }));
    await user.click(button("Take these books"));
    expect(backend.asked("taking_start")).toEqual([{ address: OFFER.address, password: "a lantern", shelves: ["s"] }]);
  });

  it("says what is wrong where it was typed, and forgets it once it is changed", async () => {
    const { backend, user } = phone();
    backend.answer("taking_look", () => {
      throw { code: "takingPassword", detail: "" };
    });
    await connect(user);
    const wrong = "The password is not the one chosen on the computer, in Settings › Sharing.";
    expect((await screen.findByText(wrong)).closest("[role=status]")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Take these books" })).toBeNull();
    await user.type(screen.getByLabelText("Password"), "s");
    expect(screen.queryByText(wrong)).toBeNull();
  });

  it("is brought up to date from Settings, with the shelves chosen and the password saved", async () => {
    const { backend, user, end } = phone({ address: OFFER.address, name: OFFER.name, shelves: ["s"], last: "2026-12-28T19:30:00Z" });
    const part = await settings(user);
    expect(part.getByText("Library PC")).toBeTruthy();
    expect(part.getByText(/^Last updated: December 28, 2026/)).toBeTruthy();
    // (no other folder to choose on a phone)
    expect(screen.queryByRole("button", { name: "Choose the folder…" })).toBeNull();
    await user.click(part.getByRole("button", { name: "Update now" }));
    expect(backend.asked("taking_start")).toEqual([{ address: OFFER.address, password: null, shelves: ["s"] }]);
    await waitFor(() => expect(button("Update now").disabled).toBe(true));
    await end({ total: 12, left: 1, failed: [{ title: "Book 9", code: "takingChanged", detail: "" }] });
    // (the page stays where it is)
    expect(await screen.findByRole("region", { name: "Take books from your computer" })).toBeTruthy();
    expect(said()).toEqual(["Books that could not be taken: 1. Book 9", "Books you no longer take, kept on this device: 1."]);

    // another choice begins from what is known; the password saved is kept
    await user.click(button("Choose other books…"));
    expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Address of the computer" }).value).toBe(OFFER.address);
    await user.click(button("Connect"));
    expect(backend.asked("taking_look")).toEqual([{ address: OFFER.address, password: null }]);
    expect((await screen.findByRole<HTMLInputElement>("checkbox", { name: /The sea/ })).checked).toBe(true);
    // for another address, it is asked again
    await user.type(screen.getByRole("textbox", { name: "Address of the computer" }), "1");
    expect(button("Connect").disabled).toBe(true);
  });

  it("forgets the computer, and keeps the books", async () => {
    const { backend, user } = phone({ address: OFFER.address, name: "", shelves: null, last: null });
    const part = await settings(user);
    await user.click(part.getByRole("button", { name: "Forget this computer" }));
    expect(backend.asked("taking_forget")).toHaveLength(1);
    expect(said()).toEqual(["The computer is forgotten. The books taken from it are still here."]);
    expect(await screen.findByRole("textbox", { name: "Address of the computer" })).toBeTruthy();
  });

  it("says that the computer went, and what stopped it", async () => {
    const { user, end } = phone({ address: OFFER.address, name: OFFER.name, shelves: null, last: null });
    const part = await settings(user);
    await user.click(part.getByRole("button", { name: "Update now" }));
    await end({ taken: 3, total: 9, stopped: { code: "takingFull", detail: "" } });
    expect(said()).toEqual(["The books stopped coming. Those already taken are here; start again to take the rest.", "New books: 3. Books updated: 0."]);
    expect(saidNow()[0].detail).toBe("There is not enough room left on this device.");
  });
});
