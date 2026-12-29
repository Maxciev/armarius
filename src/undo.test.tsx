// @vitest-environment jsdom
// Ctrl+Z (session 33 of the audit): the window drawn whole on the stand-in for Tauri, which keeps
// a journal of gestures as the Rust side does (`testing/backend.ts`). What is taken back, and
// what is left alone, is the Rust side's: tested in `folder/undo.rs`.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import i18n from "./i18n";
import App from "./App";
import "./testing/pages";
import { turnGesture } from "./undo";
import { Backend, madeUpBooks, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
});

async function open(backend = new Backend(madeUpBooks(24).map((b) => ({ ...b, read: undefined })))) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  // (in the order of titles: the head's one menu of orders)
  await user.click(screen.getByRole("button", { name: /^Sort by:/ }));
  await user.click(screen.getByRole("menuitemradio", { name: "Title" }));
  return { backend, user };
}

function cover(title: string): HTMLElement {
  return screen.getByRole("button", { name: new RegExp(`^(Read)?${title}(?!\\d)`) });
}

/** The message at the top of the page. */
function said(): HTMLElement {
  return screen.getByRole("status");
}

async function markRead(user: ReturnType<typeof userEvent.setup>, title: string) {
  await user.pointer({ keys: "[MouseRight]", target: cover(title) });
  await user.click(await screen.findByRole("menuitem", { name: "Mark as read" }));
  await waitFor(() => expect(within(cover(title)).getByLabelText("Read")).toBeTruthy());
}

describe("Ctrl+Z", () => {
  it("says what a gesture did, with Undo beside it, which takes it back", async () => {
    const { user, backend } = await open();
    await markRead(user, "Book 005");
    await waitFor(() => expect(said().textContent).toContain("Marked as read: “Book 005”"));
    await user.click(within(said()).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(within(cover("Book 005")).queryByLabelText("Read")).toBeNull());
    expect(backend.asked("gesture_turn")).toEqual([{ back: true, number: 1 }]);
    expect(said().textContent).toContain("Undone — Marked as read: “Book 005”");
  });

  it("takes back the last gesture on any page, and Ctrl+Shift+Z does it again", async () => {
    const { user, backend } = await open();
    await markRead(user, "Book 003");
    await markRead(user, "Book 004");
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(within(cover("Book 004")).queryByLabelText("Read")).toBeNull());
    expect(within(cover("Book 003")).getByLabelText("Read")).toBeTruthy();
    await user.keyboard("{Control>}{Shift>}z{/Shift}{/Control}");
    await waitFor(() => expect(within(cover("Book 004")).getByLabelText("Read")).toBeTruthy());
    expect(backend.asked("gesture_turn")).toEqual([
      { back: true, number: null },
      { back: false, number: null },
    ]);
    expect(said().textContent).toContain("Redone");
  });

  it("refuses Redo on an older message while an earlier gesture waits, and does it again in its turn", async () => {
    const { user, backend } = await open();
    const read = () => backend.books.find((b) => b.title === "Book 005")?.read;
    await markRead(user, "Book 005");
    await user.pointer({ keys: "[MouseRight]", target: cover("Book 005") });
    await user.click(await screen.findByRole("menuitem", { name: "Mark as unread" }));
    await waitFor(() => expect(backend.gestures).toHaveLength(2));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(said().textContent).toContain("Undone — Marked as unread"));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(said().textContent).toContain("Undone — Marked as read"));
    expect(read()).toBeUndefined();
    // (what the button "Redo" of the first message runs: the message stays in "Messages")
    await act(() => turnGesture(false, 2));
    expect((await screen.findByRole("alert")).textContent).toContain("Some books were left as they are");
    expect(read()).toBeUndefined();
    await act(() => turnGesture(false));
    expect(read()).toBe("read");
    await act(() => turnGesture(false));
    expect(backend.gestures.map((g) => g.done)).toEqual([true, true]);
    expect(read()).not.toBe("read");
  });

  it("is a letter while text is typed", async () => {
    const { user, backend } = await open();
    await markRead(user, "Book 005");
    await user.click(screen.getByRole("searchbox", { name: "Search" }));
    await user.keyboard("{Control>}z{/Control}");
    expect(backend.asked("gesture_turn")).toEqual([]);
  });

  it("says when there is nothing to take back", async () => {
    const { user } = await open();
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(said().textContent).toContain("Nothing to undo"));
  });

  it("shows a long one under way, with a Stop", async () => {
    const { user, backend } = await open();
    await markRead(user, "Book 005");
    const release = backend.hold("gesture_turn");
    await user.keyboard("{Control>}z{/Control}");
    await act(() => backend.emit("gesture-turning", [120, 300]));
    const line = await screen.findByText("Undoing");
    expect(line).toBeTruthy();
    expect(screen.getByText("120 of 300")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Stop: Undoing" }));
    expect(backend.asked("cancel_gesture_turn")).toHaveLength(1);
    await act(release);
    await waitFor(() => expect(screen.queryByText("Undoing")).toBeNull());
  });

  it("says which books were left alone, changed since", async () => {
    const backend = new Backend(madeUpBooks(24).map((b) => ({ ...b, read: undefined })));
    backend.answer("gesture_turn", () => ({
      number: 4,
      what: { kind: "edit", count: 1, name: "Book 007" },
      count: 0,
      changed: [],
      gone: [],
      shelves: false,
      left: [{ title: "Book 007", error: { code: "changedSince", detail: "Book 007" } }],
      kept: false,
      stopped: false,
    }));
    const { user } = await open(backend);
    await user.keyboard("{Control>}z{/Control}");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Some books were left as they are");
    expect(alert.textContent).toContain("“Book 007” (Changed since: left as it is.)");
  });

  // (session 75d of the audit, point 6: a removed book the system's bin would not give back was
  // said "changed since", under a headline that was not its reason)
  it("says a book not taken out of the bin with its own reason, not as changed since", async () => {
    const backend = new Backend(madeUpBooks(24).map((b) => ({ ...b, read: undefined })));
    backend.answer("gesture_turn", () => ({
      number: 5,
      what: { kind: "remove", count: 1, name: "Book 007" },
      count: 0,
      changed: [],
      gone: [],
      shelves: false,
      // (what the Rust side sends since session 75g: the bin's answer by name, said in the user's words)
      left: [{ title: "Book 007", error: { code: "notInSystemBin", detail: "it is no longer in the recycle bin" } }],
      kept: false,
      stopped: false,
    }));
    const { user } = await open(backend);
    await user.keyboard("{Control>}z{/Control}");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("This could not be undone");
    expect(alert.textContent).toContain("“Book 007” (It is no longer in the recycle bin.)");
    expect(alert.textContent).not.toContain("changed since");
  });

  it("says what is not taken back", async () => {
    const backend = new Backend();
    backend.answer("gesture_turn", () => ({ number: 2, what: { kind: "sent", count: 3, name: "" }, count: 0, changed: [], gone: [], shelves: false, left: [], kept: true, stopped: false }));
    const { user } = await open(backend);
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(said().textContent).toContain("Sent to the e-reader: 3 books — this cannot be undone"));
  });

  it("says what two computers changed at once and was put together, with its own Undo", async () => {
    const backend = new Backend(madeUpBooks(24).map((b) => ({ ...b, read: undefined })));
    let last = { number: 7, what: { kind: "merged", count: 1, name: "Book 007" } };
    backend.answer("gesture_last", () => last);
    backend.answer("gesture_turn", () => ({ number: 7, what: last.what, count: 1, changed: [backend.books[6]], gone: [], shelves: false, left: [], kept: false, stopped: false }));
    const { user } = await open(backend);
    await act(() => backend.emit("library-changed", { whole: false, books: [{ ...backend.books[6], tags: ["both"] }], gone: [], merged: 1 }));
    await waitFor(() => expect(said().textContent).toContain("Changed on two computers, put together: “Book 007”"));
    await user.click(within(said()).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(backend.asked("gesture_turn")).toEqual([{ back: true, number: 7 }]));
    // a gesture of the user's came since: this Undo would take that one back
    last = { number: 8, what: { kind: "read", count: 1, name: "Book 003" } };
    await act(() => backend.emit("library-changed", { whole: false, books: [], gone: [], merged: 2 }));
    await waitFor(() => expect(said().textContent).toContain("Changed on two computers, put together: 2 books"));
    expect(within(said()).queryByRole("button", { name: "Undo" })).toBeNull();
  });

  it("says a copy left to the user, and asks for the shelves another computer changed", async () => {
    const { backend } = await open();
    await act(() => backend.emit("library-changed", { whole: false, books: [], gone: [], left: 1 }));
    await waitFor(() => expect(within(said()).getByRole("button", { name: i18n.t("found.see") })).toBeTruthy());
    const asked = backend.asked("shelves").length;
    await act(() => backend.emit("shelves-changed", null));
    await waitFor(() => expect(backend.asked("shelves")).toHaveLength(asked + 1));
  });
});
