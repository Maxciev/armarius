// @vitest-environment jsdom
// A Kobo's own sync (docs/NETWORK.md, decision 12), in Settings › E-readers: a trial, its costs said
// before it is turned on; on and off with the reader plugged in, its shelf changed without it. No
// reader and no server are there: Tauri is stood in for.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { SERVED_OFF } from "./served";
import { saidNow } from "./messages";
import type { KnownReader, ReaderSync } from "./readers";
import type { ReaderDevice } from "./types";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const OFF: ReaderSync = { on: false, shelf: null, asked: null };
const kobo = (sync: ReaderSync | null = OFF): KnownReader => ({ key: "kobo-1", name: "Kobo Clara", profile: "kobo", seenAt: "2026-12-01T10:00:00Z", books: [1], sync });
const SHELF = { id: "winter", name: "Winter", search: null, pinned: false, books: [1], created: "2026-12-01T10:00:00Z" };

async function openPart(change: { sync?: ReaderSync; there?: boolean; reach?: "computer" | "network" | "off" } = {}) {
  const { sync = OFF, there = true, reach = "network" } = change;
  const backend = new Backend();
  backend.readers = [kobo(sync), { ...kobo(null), key: "kindle-1", name: "Kindle", profile: "kindle" }];
  if (there) backend.plugged = [{ key: "kobo-1", name: "Kobo Clara", profile: "kobo", root: "K:\\", books: [] } as unknown as ReaderDevice];
  backend.served = { ...SERVED_OFF, on: reach !== "off", reach: reach === "network" ? "network" : "computer" };
  backend.hasServedPassword = true;
  backend.answer("shelves", () => [SHELF]);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Settings\b/ }));
  await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "E-readers" }));
  const part = within(await screen.findByRole("group", { name: "Wi-Fi sync with Armarius (a trial)" }));
  return { backend, user, part };
}
const books = (part: { getByRole: typeof screen.getByRole }) => part.getByRole<HTMLSelectElement>("combobox", { name: "Books to sync" });
const sync = (backend: Backend) => backend.readers[0].sync;

describe("a Kobo's own sync", () => {
  it("is offered to a Kobo alone, and says what it costs before it is turned on", async () => {
    const { user, part } = await openPart();
    expect(screen.getAllByRole("group", { name: /a trial/ })).toHaveLength(1);
    expect(part.queryByRole("button", { name: "Turn on" })).toBeNull();
    await user.click(part.getByRole("button", { name: "Set up…" }));
    const said = part.getByRole("list").textContent;
    expect(said).toMatch(/no longer syncs with the Kobo store/);
    expect(said).toMatch(/already be signed in to a Kobo account/);
    expect(said).toMatch(/may erase those made in books received this way/);
    expect(said).toMatch(/after making a copy of it/);
    expect(part.getByText(/no longer part of this choice are taken off the Kobo .* A book you finish leaves “To read” by itself\./)).toBeTruthy();
    expect(await part.findByText(/This computer’s address, http:\/\/192\.168\.1\.20:8380 today, must stay the same/)).toBeTruthy();
    await user.click(part.getByRole("button", { name: "Cancel" }));
    expect(part.queryByRole("list")).toBeNull();
  });

  it("is turned on for a shelf, then for the whole library, then off", async () => {
    const { backend, user, part } = await openPart();
    await user.click(part.getByRole("button", { name: "Set up…" }));
    await part.findByText(/192\.168\.1\.20/);
    await user.selectOptions(books(part), "Winter");
    // (nothing is written by a choice alone)
    expect(sync(backend)).toEqual(OFF);
    await user.click(part.getByRole("button", { name: "Turn on" }));
    await waitFor(() => expect(sync(backend)).toEqual({ on: true, shelf: "winter", asked: null }));
    expect(await part.findByText(/has not synced yet/)).toBeTruthy();
    // (another shelf chosen now is followed at once: what it takes away is still said)
    expect(part.getByText(/no longer part of this choice/)).toBeTruthy();
    expect(saidNow()[0]?.text).toBe("Kobo Clara now syncs with Armarius.");

    backend.plugged = [];
    await user.selectOptions(books(part), "The whole library");
    await waitFor(() => expect(sync(backend)?.shelf).toBeNull());
    // (its buttons wait for the answer)
    await waitFor(() => expect(part.getByRole<HTMLButtonElement>("button", { name: "Turn off" }).disabled).toBe(false));

    await user.click(part.getByRole("button", { name: "Turn off" }));
    await waitFor(() => expect(saidNow()[0]?.text).toBe("Plug in Kobo Clara with its cable first."));
    expect(sync(backend)?.on).toBe(true);
    backend.plugged = [{ key: "kobo-1" } as unknown as ReaderDevice];
    await user.click(part.getByRole("button", { name: "Turn off" }));
    await waitFor(() => expect(sync(backend)).toEqual(OFF));
    expect(await part.findByRole("button", { name: "Set up…" })).toBeTruthy();
  });

  it.each(["computer", "off"] as const)("cannot be turned on while the server reaches no reader (%s)", async (reach) => {
    const { user, part } = await openPart({ reach });
    await user.click(part.getByRole("button", { name: "Set up…" }));
    expect((await part.findByRole("status")).textContent).toMatch(/In Settings › Sharing, turn it on for the devices on your home network/);
    expect(part.getByRole<HTMLButtonElement>("button", { name: "Turn on" }).disabled).toBe(true);
  });

  it("goes by who sharing is for, not by how the address looks (a run listens on this computer alone)", async () => {
    const { backend, user, part } = await openPart();
    backend.answer("served_state", () => ({ listening: true, failed: null, addresses: ["http://127.0.0.1:50123"], today: [] }));
    await user.click(part.getByRole("button", { name: "Set up…" }));
    expect(await part.findByText(/127\.0\.0\.1:50123 today/)).toBeTruthy();
    expect(part.getByRole<HTMLButtonElement>("button", { name: "Turn on" }).disabled).toBe(false);
  });

  it("synced while it is looked at, says so at once", async () => {
    const { backend, part } = await openPart({ sync: { on: true, shelf: null, asked: null } });
    expect(part.getByText(/has not synced yet/)).toBeTruthy();
    backend.readers = [kobo({ on: true, shelf: null, asked: "2026-12-20T10:00:00Z" })];
    await act(async () => emit("readers-changed"));
    expect(await part.findByText(/^On\. Last sync: .*2026/)).toBeTruthy();
  });

  it("says when it last synced, and a shelf that is gone; the address is written anew only plugged in", async () => {
    const { user, part } = await openPart({ sync: { on: true, shelf: "gone", asked: "2026-12-20T10:00:00Z" }, there: false });
    expect(part.getByText(/^On\. Last sync: .*2026/)).toBeTruthy();
    await waitFor(() => expect(books(part).selectedOptions[0].textContent).toBe("A shelf that no longer exists"));
    await part.findByText(/192\.168\.1\.20/);
    await user.click(part.getByRole("button", { name: "Update the address" }));
    await waitFor(() => expect(saidNow()[0]?.text).toBe("Plug in Kobo Clara with its cable first."));
  });
});
