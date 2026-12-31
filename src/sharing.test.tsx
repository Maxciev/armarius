// @vitest-environment jsdom
// Settings › Sharing, the library given to the house's other devices (docs/NETWORK.md): turned on
// only with a password, each switch saved, the addresses to type, who called, and each fault said.
// No server is there: Tauri is stood in for.
import "./testing/window";
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";
import { LEAST_PASSWORD, SERVED_OFF, type Served, type ServedCaller, type ServedState } from "./served";
import { errorMessage } from "./library";
import { saidNow } from "./messages";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const HOUSE: Served = { ...SERVED_OFF, on: true, reach: "network" };

async function openPart(backend = new Backend()) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Settings\b/ }));
  await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "Sharing" }));
  await screen.findByRole("region", { name: "Sharing" });
  return { backend, user };
}

/** The server on, with its password. */
const on = (served: Partial<Served> = {}, today: ServedCaller[] = []) => {
  const backend = new Backend();
  Object.assign(backend, { served: { ...HOUSE, ...served }, hasServedPassword: true, servedToday: today });
  return backend;
};
const theSwitch = () => screen.getByRole<HTMLInputElement>("checkbox", { name: "Share my library" });
const thing = (name: RegExp) => within(screen.getByRole("list", { name: "What is shared" })).getByRole<HTMLInputElement>("checkbox", { name });
const reach = (name: string) => within(screen.getByRole("radiogroup", { name: "Who can access it" })).getByRole<HTMLInputElement>("radio", { name });
const password = () => screen.getByLabelText<HTMLInputElement>("Password");
const port = () => screen.getByRole<HTMLInputElement>("textbox", { name: "Port" });
const addresses = async () => within(await screen.findByRole("region", { name: "Addresses to enter" }));
const say = (event: string, payload: unknown) => act(() => emit(event, payload));
const failedWith =
  (code: string, detail = "") =>
  () => {
    throw { code, detail };
  };

describe("sharing the library", () => {
  it("says what it is: a copy for the house, plain HTTP, never the Internet, Armarius open", async () => {
    await openPart();
    const part = screen.getByRole("region", { name: "Sharing" }).textContent;
    expect(part).toMatch(/No book can be added, changed or removed from there/);
    expect(part).toMatch(/off until you turn it on, and works only while Armarius is open/);
    expect(part).toMatch(/For your home only, never for the Internet\. What is sent is not encrypted \(plain HTTP\).*including the password/);
  });

  it("is turned on only with a password, which is sent once and never shown back", async () => {
    const { backend, user } = await openPart();
    expect([theSwitch().checked, theSwitch().disabled]).toEqual([false, true]);
    expect(document.getElementById(theSwitch().getAttribute("aria-describedby")!)!.textContent).toBe("Choose a password first, below.");
    expect(screen.queryByRole("region", { name: "Addresses to enter" })).toBeNull();
    expect(screen.queryByRole("region", { name: "Who connected today" })).toBeNull();

    const saveIt = () => within(password().form!).getByRole<HTMLButtonElement>("button", { name: "Save" });
    expect([password().type, saveIt().disabled]).toEqual(["password", true]);
    // (spaces alone are no password)
    await user.type(password(), "   ");
    expect(saveIt().disabled).toBe(true);
    await user.clear(password());
    await user.type(password(), "a lantern{Enter}");
    await waitFor(() => expect(backend.asked("set_served")).toEqual([{ served: SERVED_OFF, password: "a lantern" }]));
    await waitFor(() => expect(theSwitch().disabled).toBe(false));
    expect(password().value).toBe("");
    expect(screen.getByText("Saved. Leave empty to keep it.")).toBeTruthy();
    expect(document.body.innerHTML).not.toContain("a lantern");

    await user.click(theSwitch());
    await waitFor(() => expect(backend.asked("set_served")[1]).toEqual({ served: { ...SERVED_OFF, on: true }, password: null }));
    expect(await screen.findByText("Nobody yet.")).toBeTruthy();
    await user.click(theSwitch());
    await waitFor(() => expect(backend.served.on).toBe(false));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Addresses to enter" })).toBeNull());
  });

  it("on without a password (its place in the system emptied), it can still be turned off", async () => {
    const backend = on();
    backend.hasServedPassword = false;
    const { user } = await openPart(backend);
    expect(theSwitch().disabled).toBe(false);
    await user.click(theSwitch());
    await waitFor(() => expect(backend.served.on).toBe(false));
    await waitFor(() => expect(theSwitch().disabled).toBe(true));
  });

  it("says where the password is kept: the secure store, or the settings file", async () => {
    await openPart();
    expect(screen.getByText(/It is kept in your system’s secure store/)).toBeTruthy();
  });

  it("saves each thing given, and who can reach it, with what the system may ask", async () => {
    const { backend, user } = await openPart();
    expect([reach("This computer only").checked, reach("The devices on my home network").checked]).toEqual([true, false]);
    // (said before it is chosen)
    expect(document.getElementById(reach("The devices on my home network").getAttribute("aria-describedby")!)!.textContent).toMatch(/may ask whether to let Armarius through its firewall/);
    await user.click(reach("The devices on my home network"));
    await waitFor(() => expect(backend.served).toEqual({ ...SERVED_OFF, reach: "network" }));
    // (there is no Armarius for a phone yet: what one would take is off until it is asked for)
    expect(thing(/^Your books, for Armarius on a phone/).checked).toBe(false);
    for (const [key, name] of Object.entries({ catalogue: /^The catalogue/, pages: /^The library in a browser/, koreader: /^Your reading position/ })) {
      expect(thing(name).checked).toBe(true);
      await user.click(thing(name));
      await waitFor(() => expect(backend.served[key as "pages"]).toBe(false));
      await waitFor(() => expect(thing(name).checked).toBe(false));
    }
  });

  it("two switches pressed at once are both kept", async () => {
    const backend = on();
    const { user } = await openPart(backend);
    const waiting: (() => void)[] = [];
    backend.answer("set_served", (args) => new Promise((done) => waiting.push(() => done({ keysInVault: true, hasServedPassword: true, served: args.served }))));
    await user.click(thing(/^The catalogue/));
    await user.click(thing(/^The library in a browser/));
    expect(backend.asked("set_served")[1]).toEqual({ served: { ...HOUSE, catalogue: false, pages: false }, password: null });
    await act(async () => waiting.forEach((go) => go()));
    await waitFor(() => expect([thing(/^The catalogue/).checked, thing(/^The library in a browser/).checked]).toEqual([false, false]));
  });

  it("takes another port when the field is left, and refuses one that is none", async () => {
    const { backend, user } = await openPart(on());
    expect(port().value).toBe("8380");
    await user.clear(port());
    await user.type(port(), "80{Enter}");
    expect(backend.asked("set_served")).toEqual([]);
    expect(port().getAttribute("aria-invalid")).toBe("true");
    expect(saidNow()[0].text).toBe("A port is a number from 1024 to 65535.");
    await user.clear(port());
    await user.type(port(), "8o381{Enter}");
    await waitFor(() => expect(backend.asked("set_served")).toEqual([{ served: { ...HOUSE, port: 8381 }, password: null }]));
    expect((await addresses()).getByText("http://192.168.1.20:8381/opds")).toBeTruthy();
    // (emptied, it is as it was)
    await user.clear(port());
    await user.tab();
    expect(port().value).toBe("8381");
    expect(backend.asked("set_served")).toHaveLength(1);
  });
});

describe("what is typed on the other device", () => {
  it("shows an address for each thing given, the first the computer has, and copies it", async () => {
    const { user } = await openPart(on({ armarius: true }));
    const copied = vi.spyOn(navigator.clipboard, "writeText");
    const region = await addresses();
    expect(region.getAllByRole("definition").map((d) => d.querySelector("code")!.textContent)).toEqual([
      "http://192.168.1.20:8380/opds",
      "http://192.168.1.20:8380/",
      "http://192.168.1.20:8380/kosync",
      "http://192.168.1.20:8380",
    ]);
    expect(region.getByText(/any user name and your password/)).toBeTruthy();
    // (the others the computer has, bare)
    expect(region.getByText("http://10.0.0.7:8380")).toBeTruthy();
    await user.click(region.getAllByRole("button", { name: "Copy" })[0]);
    expect(copied).toHaveBeenCalledWith("http://192.168.1.20:8380/opds");
    expect(await region.findByRole("button", { name: "Copied" })).toBeTruthy();

    // (what is no longer given has no address)
    await user.click(thing(/^The library in a browser/));
    await waitFor(() => expect(region.queryByText("http://192.168.1.20:8380/")).toBeNull());
    await user.click(thing(/^The catalogue/));
    await user.click(thing(/^Your reading position/));
    await user.click(thing(/^Your books, for Armarius/));
    expect(await region.findByText(/^Nothing is shared/)).toBeTruthy();
  });
});

describe("who called today", () => {
  const at = (hours: number) => new Date(new Date().setHours(hours, 5, 0, 0)).toISOString();
  const PHONE: ServedCaller = { address: "192.168.1.27", what: "pages", name: null, calls: 1, books: 0, last: at(9) };
  const READER: ServedCaller = { address: "192.168.1.34", what: "koreader", name: "Kobo Libra", calls: 41, books: 0, last: at(10) };
  const called = () =>
    within(screen.getByRole("list", { name: "Who connected today" }))
      .getAllByRole("listitem")
      .map((li) => li.textContent);

  it("lists each device, the last first, and hears of the next one", async () => {
    await openPart(on({}, [PHONE, READER]));
    await screen.findByText("Kobo Libra");
    expect(called()).toEqual([
      expect.stringMatching(/^10:05.*Kobo Libra 192\.168\.1\.34 Your reading position, between KOReader devices41 requests$/),
      expect.stringMatching(/^09:05.*192\.168\.1\.27 The library in a browser1 request$/),
    ]);
    // (a name is what the device says it is; a date that cannot be read is not shown)
    const state: ServedState = { listening: true, failed: null, addresses: ["http://192.168.1.20:8380"], today: [{ ...PHONE, what: "kobo", name: "<b>Kobo</b>", last: "?" }], waited: [] };
    await say("served-state", state);
    expect(called()).toEqual(["<b>Kobo</b> 192.168.1.27 Kobo1 request"]);
  });

  it("says on how many books' cards a device wrote, and which addresses tried passwords", async () => {
    const backend = on({}, [{ ...READER, books: 1200 }, PHONE]);
    backend.servedWaited = ["192.168.1.61", "192.168.1.62"];
    await openPart(backend);
    await screen.findByText("Kobo Libra");
    expect(called()[0]).toMatch(/KOReader devicesBooks whose reading progress was recorded: 1,20041 requests$/);
    expect(called()[1]).not.toMatch(/recorded/);
    expect(screen.getByText(/^Too many wrong passwords came from: 192\.168\.1\.61 · 192\.168\.1\.62\. If that/)).toBeTruthy();
  });

  it("stays to be read once the sharing is turned off", async () => {
    const { user } = await openPart(on({}, [READER]));
    await screen.findByText("Kobo Libra");
    await user.click(theSwitch());
    await waitFor(() => expect(theSwitch().checked).toBe(false));
    expect(await screen.findByText("Kobo Libra")).toBeTruthy();
  });
});

describe("what goes wrong", () => {
  it("on and not listening, says why, and gives no address", async () => {
    const backend = on();
    backend.servedFailed = "servedPortTaken";
    await openPart(backend);
    expect((await screen.findByText(/Another program on this computer already uses this port/)).className).toContain("banner-error");
    expect(screen.queryByRole("region", { name: "Addresses to enter" })).toBeNull();
    for (const [failed, said] of [
      ["servedNoPassword", /^Sharing needs a password/],
      ["servedFailed", /^Sharing could not start/],
      [null, /^Sharing is on, but no device can reach it/],
    ] as const) {
      await say("served-state", { listening: false, failed, addresses: [], today: [], waited: [] });
      expect(screen.getByText(said).className).toContain("banner-error");
    }
  });

  it("on another network, says it is paused, and shares there once the user says so", async () => {
    const backend = on();
    backend.servedFailed = "servedOtherNetwork";
    const { user } = await openPart(backend);
    expect((await screen.findByText(/^Sharing is paused: this computer is on another network/)).className).toContain("banner-warn");
    expect(screen.queryByRole("region", { name: "Addresses to enter" })).toBeNull();
    // (the message at the bottom of the page says the same words)
    const part = () => within(screen.getByRole("region", { name: "Sharing" }));
    const here = () => screen.queryByRole<HTMLButtonElement>("button", { name: "Share on this network too" });
    // (not said to be done when it was not)
    backend.answer("served_here", failedWith("servedNoNetwork"));
    await user.click(here()!);
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ failed: true, detail: expect.stringMatching(/does not recognize a home network here/) }));
    await waitFor(() => expect(here()!.disabled).toBe(false));
    expect(backend.asked("served_here")).toHaveLength(1);

    await say("served-state", { listening: true, failed: null, addresses: ["http://192.168.1.20:8380"], today: [], waited: [] });
    expect([here(), part().queryByText(/^Sharing is paused/)]).toEqual([null, null]);
    expect(await addresses()).toBeTruthy();
    // where no network is recognised there is nothing to allow
    await say("served-state", { listening: false, failed: "servedNoNetwork", addresses: [], today: [], waited: [] });
    expect(part().getByText(/^Sharing is paused: Armarius does not recognize/).className).toContain("banner-warn");
    expect(here()).toBeNull();
  });

  it("turned on, does not say that nothing listens before the server has answered", async () => {
    const backend = on({ on: false });
    const { user } = await openPart(backend);
    await waitFor(() => expect(backend.asked("served_state")).toHaveLength(1));
    let answer: (state: ServedState) => void = () => {};
    backend.answer("served_state", () => new Promise((done) => (answer = done)));
    await user.click(theSwitch());
    await waitFor(() => expect(backend.asked("served_state")).toHaveLength(2));
    expect(document.querySelector(".banner-error")).toBeNull();
    await act(async () => answer({ listening: false, failed: "servedFailed", addresses: [], today: [], waited: [] }));
    expect(await screen.findByText(/^Sharing could not start/)).toBeTruthy();
  });

  it("not saved, is said, and everything stays as it was", async () => {
    const { backend, user } = await openPart(on({ on: false }));
    backend.answer("set_served", failedWith("servedNoPassword"));
    await user.click(theSwitch());
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ failed: true, detail: "Sharing needs a password: choose one in Settings › Sharing." }));
    expect(theSwitch().checked).toBe(false);
    // (a password not saved is still in its field, to be tried again)
    await user.type(password(), "a lantern{Enter}");
    await waitFor(() => expect(saidNow()).toHaveLength(2));
    expect(password().value).toBe("a lantern");
    await user.clear(port());
    await user.type(port(), "9000{Enter}");
    await waitFor(() => expect(port().value).toBe("8380"));
  });

  it("says beforehand the least length the Rust side takes", async () => {
    await openPart(new Backend());
    expect(screen.getByText(/Use at least 8 characters\./)).toBeTruthy();
    expect(readFileSync("src-tauri/src/settings.rs", "utf8")).toContain(`const LEAST_PASSWORD: usize = ${LEAST_PASSWORD};`);
  });

  it("a password too short is said, with the length it takes, and nothing is kept", async () => {
    const { backend, user } = await openPart(new Backend());
    await user.type(password(), "lantern{Enter}");
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ failed: true, detail: "This password is too short: choose one of at least 8 characters." }));
    expect([backend.hasServedPassword, password().value]).toEqual([false, "lantern"]);
  });

  it("a password anyone would try is said so", async () => {
    const { user } = await openPart(new Backend().answer("set_served", failedWith("servedPasswordCommon")));
    await user.type(password(), "password1{Enter}");
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ failed: true, detail: "This password is one of the first anyone would try: choose another." }));
  });

  it("the state not read, is said", async () => {
    await openPart(on().answer("served_state", failedWith("internal", "no answer")));
    await waitFor(() => expect(saidNow()[0]).toMatchObject({ failed: true, text: "The state of sharing could not be read." }));
  });

  it("a Rust side that has no server offers nothing to press, and is asked nothing", async () => {
    const backend = new Backend();
    backend.answer("get_settings", () => ({ keysInVault: true, watchFrequency: "weekly", preferredStore: null, mail: null, hasMailPassword: false, mailSignIns: [] }));
    await openPart(backend);
    expect([theSwitch(), thing(/^The catalogue/), reach("This computer only"), port(), password()].map((e) => e.disabled)).toEqual([true, true, true, true, true]);
    expect(backend.asked("served_state")).toEqual([]);
  });

  it("each code of the server has its words", () => {
    for (const code of ["servedPortTaken", "servedNoPassword", "servedFailed", "servedOtherNetwork", "servedNoNetwork"])
      expect(errorMessage({ code, detail: "" })).toMatch(/^(Another program|Sharing)/);
  });
});
