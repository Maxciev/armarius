// @vitest-environment jsdom
// What Linux alone puts in the way, said where it is met (session 70 of the audit): a device
// plugged in that the system or another program keeps to itself, on the E-reader page; the keys
// kept in the settings file, in Settings. And the formats the two files for Linux declare to the
// system: those of Windows and of the Mac.
import "./testing/window";
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

async function open(backend: Backend, page: string) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: new RegExp(`^${page}\\b`) }));
  return user;
}

describe("a device plugged in that cannot be opened", () => {
  it("the system does not let the user: what to install; another program holds it: where to eject it", async () => {
    const backend = new Backend();
    backend.answer("devices_refused", () => [
      { name: "Kindle Scribe", why: "denied" },
      { name: "Supernote", why: "held" },
    ]);
    await open(backend, "E-reader");
    expect((await screen.findByText(/“Kindle Scribe” is plugged in/)).textContent).toMatch(/“libmtp” package.*unplug the cable/);
    expect(screen.getByText(/Another program is using “Supernote”/).textContent).toMatch(/Eject it there/);
  });

  it("nothing in the way: nothing said", async () => {
    await open(new Backend(), "E-reader");
    await screen.findByRole("button", { name: "Search again" });
    expect(screen.queryByText(/libmtp|Another program/)).toBeNull();
  });
});

it("the keys kept in the settings file are said to be, where they are typed", async () => {
  const backend = new Backend();
  backend.answer("get_settings", () => ({
    keysInVault: false,
    hasGoogleBooksKey: true,
    hasHardcoverToken: false,
    hardcoverTokenFromEnv: false,
    hardcoverKeySaved: false,
    hardcoverSignIn: true,
    hardcoverSignedIn: false,
    hardcoverAccount: null,
    hardcoverShelves: false,
    hardcoverSignInEnded: false,
    watchFrequency: "weekly",
    preferredStore: null,
    dictionary: false,
  }));
  const user = await open(backend, "Settings");
  await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "Sources" }));
  expect((await screen.findAllByText(/no secure store, or it stayed locked/)).length).toBeGreaterThan(0);
  expect(screen.queryByText(/which encrypts them/)).toBeNull();
});

it("the files for Linux declare the formats Windows' and the Mac's do, each with the type the system knows it by", () => {
  const conf = (name: string) => JSON.parse(readFileSync(`src-tauri/${name}`, "utf8")).bundle;
  const linux = conf("tauri.linux.conf.json");
  const formats = (associations: { ext: string[] }[]) => [...new Set(associations.flatMap((a) => a.ext))].sort();
  expect(formats(linux.fileAssociations)).toEqual(formats(conf("tauri.conf.json").fileAssociations));
  for (const association of linux.fileAssociations) expect(association.mimeType).toMatch(/^[a-z]+\/[a-z0-9.+-]+$/);
  // the types that only Armarius's own list names
  const own = readFileSync("src-tauri/linux/armarius.xml", "utf8");
  for (const [, type] of own.matchAll(/mime-type type="([^"]+)"/g)) expect(linux.fileAssociations.map((a: { mimeType: string }) => a.mimeType)).toContain(type);
});
