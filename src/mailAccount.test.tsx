// @vitest-environment jsdom
// Settings › E-readers, "By e-mail" (docs/MAIL.md): the mail account saved and tried, its password
// never shown back; the address of a reader, and a reader added by hand. Every address and every
// password is made up, and nothing leaves: Tauri is stood in for.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";

afterEach(() => {
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

const FAMILIES = [
  { id: "kobo", name: "Kobo", formats: ["KEPUB", "EPUB"] },
  { id: "kindle", name: "Kindle", formats: ["AZW3"] },
  { id: "generic", name: "", formats: ["EPUB"] },
];

async function open(backend = new Backend()) {
  if (!backend.readers.length) backend.readers = [{ key: "kobo-1", name: "Kobo Clara", profile: "kobo", seenAt: "2026-12-01T10:00:00Z", books: [1, 2] }];
  backend.answer("device_profiles", () => FAMILIES);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Settings\b/ }));
  await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "E-readers" }));
  await screen.findByRole("region", { name: "By e-mail" });
  return { backend, user };
}

const part = () => screen.getByRole("region", { name: "By e-mail" });
const field = (name: string) => within(part()).getByLabelText<HTMLInputElement>(name);
const provider = () => within(part()).getByRole<HTMLSelectElement>("combobox", { name: "Mail provider" });
const save = () => within(part()).getByRole<HTMLButtonElement>("button", { name: "Save and try" });
const saying = (words: RegExp) => waitFor(() => expect([...document.querySelectorAll(".toast")].map((s) => s.textContent)).toEqual(expect.arrayContaining([expect.stringMatching(words)])));

describe("the mail account", () => {
  it("says of GMX and WEB.DE, and of them alone, that the mailbox lets no application in until told to", async () => {
    const { user, backend } = await open();
    await user.type(field("Your e-mail address"), "someone@gmx.de");
    expect(part().textContent).toMatch(/GMX refuses every application, even with the right password, until POP3\/IMAP access is turned on/);
    await user.click(within(part()).getByRole("button", { name: "How to turn it on" }));
    await user.selectOptions(provider(), "GMX (gmx.com, gmx.fr)");
    await user.click(within(part()).getByRole("button", { name: "How to turn it on" }));
    await user.selectOptions(provider(), "WEB.DE");
    expect(part().textContent).toMatch(/WEB\.DE refuses every application/);
    await user.click(within(part()).getByRole("button", { name: "How to turn it on" }));
    await waitFor(() =>
      expect(backend.asked("plugin:opener|open_url").map((a) => a.url)).toEqual([
        "https://hilfe.gmx.net/pop-imap/einschalten.html",
        "https://support.gmx.com/pop-imap/toggle.html",
        "https://hilfe.web.de/pop-imap/einschalten.html",
      ]),
    );
    for (const other of ["Gmail", "Free"]) {
      await user.selectOptions(provider(), other);
      expect(part().textContent).not.toMatch(/POP3\/IMAP/);
    }
  });

  it("is found by its address, saved, then tried; the password is never shown back", async () => {
    const { user, backend } = await open();
    expect(part().textContent).toMatch(/Its password is kept in your system’s secure store/);
    await user.type(field("Your e-mail address"), "someone@gmail.com");
    expect(provider().selectedOptions[0].textContent).toBe("Gmail");
    // a provider that wants a password made for one application: said, with where one is made
    expect(part().textContent).toMatch(/Gmail requires a password made for one application/);
    await user.click(within(part()).getByRole("button", { name: "Create one" }));
    await waitFor(() => expect(backend.asked("plugin:opener|open_url").map((a) => a.url)).toEqual(["https://myaccount.google.com/apppasswords"]));
    expect(save().disabled).toBe(true);
    expect(field("App password").type).toBe("password");
    await user.type(field("App password"), "made-up-word");
    await user.click(save());
    const account = { address: "someone@gmail.com", host: "smtp.gmail.com", port: 465, security: "tls", username: "someone@gmail.com", signIn: null };
    await waitFor(() => expect(backend.asked("set_mail_account")).toEqual([{ account, password: "made-up-word" }]));
    await saying(/It works: someone@gmail\.com sent a message to itself\./);
    expect(backend.asked("check_mail_account")).toHaveLength(1);

    // opened again: the password is said to be saved, its field is empty, and it is kept
    expect(within(part()).getByText("someone@gmail.com")).toBeTruthy();
    await user.click(within(part()).getByRole("button", { name: "Change" }));
    expect(field("App password").value).toBe("");
    expect(field("App password").placeholder).toBe("Saved. Leave empty to keep it.");
    expect(document.body.innerHTML).not.toContain("made-up-word");
    await user.click(save());
    await waitFor(() => expect(backend.asked("set_mail_account")[1]).toEqual({ account, password: null }));
    // (another server asks for its own)
    await user.click(await within(part()).findByRole("button", { name: "Change" }));
    await user.selectOptions(provider(), "Free");
    expect(field("Password").placeholder).toBe("");
    expect(save().disabled).toBe(true);
    await user.click(within(part()).getByRole("button", { name: "Cancel" }));

    await user.click(within(part()).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(backend.asked("set_mail_account")[2]).toEqual({ account: null, password: null }));
    await waitFor(() => expect(field("Your e-mail address").value).toBe(""));
  });

  it("refused when tried: said in plain words, and what was typed is there to be put right", async () => {
    const backend = new Backend().answer("check_mail_account", () => {
      throw { code: "mailRefused", detail: "" };
    });
    const { user } = await open(backend);
    await user.type(field("Your e-mail address"), "someone@free.fr");
    await user.type(field("Password"), "made-up-word");
    await user.click(save());
    await saying(/Your mail provider refused this address or this password\./);
    await waitFor(() => expect(field("Your e-mail address").value).toBe("someone@free.fr"));
    expect(field("Password").value).toBe("");
  });

  it("at a provider of no list, its server is typed by hand", async () => {
    const { user, backend } = await open();
    await user.type(field("Your e-mail address"), "someone@example.com");
    await user.tab();
    expect(provider().selectedOptions[0].textContent).toBe("Another provider");
    await user.type(field("Server (SMTP)"), "smtp.example.com");
    expect(field("Port").value).toBe("465");
    await user.selectOptions(within(part()).getByRole("combobox", { name: "Connection" }), "STARTTLS");
    expect(field("Port").value).toBe("587");
    await user.type(field("Password"), "made-up-word");
    await user.click(save());
    await waitFor(() =>
      expect(backend.asked("set_mail_account")[0].account).toEqual({
        address: "someone@example.com",
        host: "smtp.example.com",
        port: 587,
        security: "starttls",
        username: "someone@example.com",
        signIn: null,
      }),
    );
  });

  it("at Outlook.com or Hotmail, is said not to be possible yet, and asks for no password", async () => {
    const { user } = await open();
    await user.type(field("Your e-mail address"), "someone@hotmail.com");
    expect(part().textContent).toMatch(/Outlook\.com \(Hotmail\) no longer accepts a password from an application: sending from it is not possible yet\./);
    expect(within(part()).queryByLabelText("Password")).toBeNull();
    expect(within(part()).queryByRole("button", { name: "Save and try" })).toBeNull();
  });

  it("on a system with no secure store, says where the password is kept", async () => {
    const backend = new Backend();
    const settings = { keysInVault: false, watchFrequency: "weekly", preferredStore: null, mail: null, hasMailPassword: false };
    await open(backend.answer("get_settings", () => settings));
    expect(part().textContent).toMatch(/kept in Armarius’s settings file, not encrypted/);
  });
});

describe("a reader's address", () => {
  it("is saved when the field is left, taken away when it is emptied, and refused when it is not one", async () => {
    const { user, backend } = await open();
    const address = () => screen.getByRole<HTMLInputElement>("textbox", { name: "E-mail address" });
    await user.type(address(), "someone@example");
    await user.tab();
    await saying(/This is not an e-mail address: someone@example\./);
    expect(backend.asked("reader_set_address")).toEqual([]);
    await user.type(address(), ".com{Enter}");
    await waitFor(() => expect(backend.asked("reader_set_address")).toEqual([{ key: "kobo-1", address: "someone@example.com" }]));
    await waitFor(() => expect(backend.readers[0].address).toBe("someone@example.com"));
    await user.clear(address());
    await user.tab();
    await waitFor(() => expect(backend.asked("reader_set_address")[1]).toEqual({ key: "kobo-1", address: null }));
  });

  // (an address the window lets through and the Rust side does not: letters outside ASCII)
  it("refused by the Rust side, is said in the same words, and what was typed stays there", async () => {
    const backend = new Backend().answer("reader_set_address", (args) => {
      throw { code: "mailBadAddress", detail: args.address };
    });
    const { user } = await open(backend);
    const address = screen.getByRole<HTMLInputElement>("textbox", { name: "E-mail address" });
    await user.type(address, "adèle@example.com{Enter}");
    await saying(/This is not an e-mail address: adèle@example\.com\. It was not saved\./);
    expect(address.value).toBe("adèle@example.com");
  });

  it("a reader never plugged in is added by its family, its name and its address, shown as what it is, and forgotten", async () => {
    const { user, backend } = await open();
    // (nothing about a Kindle while there is none)
    expect(screen.queryByText(/Send to Kindle/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Add an e-reader by hand…" }));
    const form = screen.getByRole("form", { name: "Add an e-reader by hand…" });
    expect(screen.getByText(/A Kindle’s address is in its settings, under “Send to Kindle”/)).toBeTruthy();
    const add = within(form).getByRole<HTMLButtonElement>("button", { name: "Add" });
    expect(add.disabled).toBe(true);
    await user.type(within(form).getByLabelText("Name"), "Ada’s Kindle");
    await user.type(within(form).getByLabelText("E-mail address"), "someone@kindle.com");
    await user.click(add);
    await waitFor(() => expect(backend.asked("reader_add")).toEqual([{ name: "Ada’s Kindle", profile: "kindle", address: "someone@kindle.com" }]));
    expect(await screen.findByRole("radiogroup", { name: "Ada’s Kindle" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Approved addresses" }));
    await waitFor(() => expect(backend.asked("plugin:opener|open_url").map((a) => a.url)).toEqual([expect.stringMatching(/^https:\/\/www\.amazon\./)]));

    // on the reader's page: where its books go, not a day it was seen
    const menu = screen.getByRole("navigation", { name: "Main navigation" });
    await user.click(within(menu).getByRole("button", { name: "E-reader" }));
    expect(await screen.findByText("someone@kindle.com · books sent by e-mail: 0")).toBeTruthy();
    await user.click(within(menu).getByRole("button", { name: /^Settings\b/ }));
    await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "E-readers" }));
    // only the one added by hand is forgotten from here
    await user.click(await screen.findByRole("button", { name: "Forget this e-reader" }));
    await waitFor(() => expect(backend.asked("reader_forget")).toEqual([{ key: "mail:2" }]));
    await waitFor(() => expect(screen.queryByRole("radiogroup", { name: "Ada’s Kindle" })).toBeNull());
  });
});
