// @vitest-environment jsdom
// Signing in to the mail account at Google or at Microsoft (docs/MAIL.md, "Signing in without a
// password"): the button where the build can, the wait while the user is in their browser, the
// account signed in, and a leave the provider no longer takes. Every address is made up, no page of
// a provider is opened, and nothing leaves: Tauri is stood in for.
import "./testing/window";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import "./i18n";
import App from "./App";
import "./testing/pages";
import { BY_MAIL, Backend, signedInAt, takeInstalled } from "./testing/backend";
import { PROVIDERS } from "./mailProviders";
import type { MailSignIn } from "./types";

afterEach(() => {
  // (no sign-in opens a page by the window: the Rust side does, and it is stood in for)
  for (const backend of takeInstalled()) {
    expect(backend.wholeAsked).toEqual([]);
    expect(backend.asked("plugin:opener|open_url")).toEqual([]);
  }
  localStorage.clear();
});

const PAGE = "https://sign-in.example.com/consent?state=made-up";

/** A build that can sign in at both, unless told otherwise. */
function able(...at: MailSignIn[]): Backend {
  const backend = new Backend();
  backend.mailSignIns = at.length ? at : ["google", "microsoft"];
  backend.answer("device_profiles", () => []);
  return backend;
}

async function toReaders(user: UserEvent) {
  await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Settings\b/ }));
  await user.click(within(await screen.findByRole("navigation", { name: "Settings" })).getByRole("button", { name: "E-readers" }));
  await screen.findByRole("region", { name: "By e-mail" });
}

async function open(backend: Backend) {
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  await toReaders(user);
  return { backend, user };
}

/** Signed in at a provider already. */
function signedIn(provider: MailSignIn, backend = able()): Backend {
  backend.mail = signedInAt(provider);
  backend.hasMailSession = true;
  return backend;
}

/** The user is in their browser: `back` ends the command as the Rust side does. */
function browsing(backend: Backend) {
  let back = { with: (_: unknown) => {}, failing: (_: unknown) => {} };
  backend.answer(
    "mail_sign_in",
    () =>
      new Promise((done, fail) => {
        back = { with: done, failing: fail };
      }),
  );
  return { with: (answer: unknown) => act(async () => back.with(answer)), failing: (error: unknown) => act(async () => back.failing(error)) };
}

const part = () => screen.getByRole("region", { name: "By e-mail" });
const button = (name: string) => within(part()).queryByRole<HTMLButtonElement>("button", { name });
const GOOGLE = "Sign in with Google";
const MICROSOFT = "Sign in with Microsoft";
const choose = (user: UserEvent, name: string) => user.selectOptions(within(part()).getByRole("combobox", { name: "Mail provider" }), name);
const said = () => [...document.querySelectorAll(".toast")].map((s) => s.textContent);
const saying = (words: RegExp) => waitFor(() => expect(said()).toEqual(expect.arrayContaining([expect.stringMatching(words)])));

describe("the button that signs in", () => {
  it("is not there in a build that cannot: Gmail takes a password, Outlook.com is not possible", async () => {
    const backend = new Backend().answer("device_profiles", () => []);
    const { user } = await open(backend);
    const none = () => expect([button(GOOGLE), button(MICROSOFT)]).toEqual([null, null]);
    none();
    await choose(user, "Gmail");
    none();
    expect(within(part()).getByLabelText("App password")).toBeTruthy();
    expect(part().textContent).not.toMatch(/Or with a password/);
    await choose(user, "Outlook.com (Hotmail)");
    none();
    expect(part().textContent).toMatch(/sending from it is not possible yet/);
  });

  // (as a window newer than its Rust side is answered: the field is not there at all)
  it("is not there when the Rust side says nothing of it", async () => {
    const settings = { keysInVault: true, watchFrequency: "weekly", preferredStore: null, mail: null, hasMailPassword: false };
    await open(
      able()
        .answer("get_settings", () => settings)
        .answer("device_profiles", () => []),
    );
    expect(button(GOOGLE)).toBeNull();
    expect(within(part()).getByLabelText("Your e-mail address")).toBeTruthy();
  });

  it("is there for the provider chosen, the password beside it for Gmail, and says what is given leave to", async () => {
    const { user } = await open(able());
    // (none chosen yet: each there is)
    expect([button(GOOGLE), button(MICROSOFT)].every(Boolean)).toBe(true);
    await user.type(within(part()).getByLabelText("Your e-mail address"), "someone@gmail.com");
    expect(button(GOOGLE)).toBeTruthy();
    expect(button(MICROSOFT)).toBeNull();
    expect(part().textContent).toMatch(/given permission to send from it, not to read your messages\./);
    // Google's page leaves that box unticked: said before the user goes there
    expect(part().textContent).toMatch(/At Google, tick the box that allows Armarius to send e-mail: it is not ticked for you/);
    expect(part().textContent).toMatch(/Or with a password:/);
    // the button first, then the password
    const password = within(part()).getByLabelText("App password");
    expect(button(GOOGLE)!.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await choose(user, "Outlook.com (Hotmail)");
    expect(button(MICROSOFT)).toBeTruthy();
    expect(button(GOOGLE)).toBeNull();
    expect(part().textContent).not.toMatch(/tick the box/);
    expect(part().textContent).not.toMatch(/not possible yet/);
    expect(within(part()).queryByLabelText(/password/i)).toBeNull();
    expect(button("Save and try")).toBeNull();
  });

  it("is only at the provider the build can sign in at", async () => {
    const { user } = await open(able("microsoft"));
    await choose(user, "Gmail");
    expect(button(GOOGLE)).toBeNull();
    await choose(user, "Outlook.com (Hotmail)");
    expect(button(MICROSOFT)).toBeTruthy();
  });

  it("changes nothing of the form of every other provider", async () => {
    const { user } = await open(able());
    for (const { name } of PROVIDERS.filter((p) => !p.signIn)) {
      await choose(user, name);
      expect([name, button(GOOGLE), button(MICROSOFT)]).toEqual([name, null, null]);
      expect(within(part()).getByLabelText(/^(App password|Password)$/)).toBeTruthy();
      expect(part().textContent).not.toMatch(/Or with a password|given permission/);
      expect(button("Save and try")).toBeTruthy();
    }
    await choose(user, "Another provider");
    expect(button(GOOGLE)).toBeNull();
    expect(within(part()).getByLabelText("Server (SMTP)")).toBeTruthy();
  });

  it("Gmail with a password beside it is saved as it was, signed in nowhere", async () => {
    const { user, backend } = await open(able());
    await user.type(within(part()).getByLabelText("Your e-mail address"), "someone@gmail.com");
    await user.type(within(part()).getByLabelText("App password"), "made-up-word");
    await user.click(button("Save and try")!);
    const account = { ...signedInAt("google"), signIn: null };
    await waitFor(() => expect(backend.asked("set_mail_account")).toEqual([{ account, password: "made-up-word" }]));
    await saying(/It works/);
    expect(backend.asked("mail_sign_in")).toEqual([]);
    expect(button("Change")).toBeTruthy();
    expect(button("Sign out")).toBeNull();
  });
});

describe("while the user is in their browser", () => {
  it("says so, gives the address to open by hand, and ends with the account the provider said", async () => {
    const backend = able();
    const browser = browsing(backend);
    const { user } = await open(backend);
    const copied = vi.spyOn(navigator.clipboard, "writeText");
    await user.click(button(GOOGLE)!);
    expect(backend.asked("mail_sign_in")).toEqual([
      { provider: "google", done: "You are signed in. You can close this tab and go back to Armarius.", failed: "Signing in did not work. Go back to Armarius and try again." },
    ]);
    expect(within(part()).getByText("Approve the access in your browser, then come back here.")).toBeTruthy();
    expect(button(GOOGLE)).toBeNull();
    // (the address is given once it is known)
    expect(button("Browser did not open? Copy the link")).toBeNull();
    await act(() => backend.emit("mail-sign-in", PAGE));
    await user.click(button("Browser did not open? Copy the link")!);
    await waitFor(() => expect(button("Link copied")).toBeTruthy());
    expect(copied).toHaveBeenCalledWith(PAGE);

    // Settings left and opened again: still waited for, and asked once
    await user.click(within(screen.getByRole("navigation", { name: "Settings" })).getByRole("button", { name: "Sources" }));
    await user.click(within(screen.getByRole("navigation", { name: "Settings" })).getByRole("button", { name: "E-readers" }));
    expect(button("Stop")).toBeTruthy();
    expect(button(GOOGLE)).toBeNull();

    backend.mail = signedInAt("google");
    backend.hasMailSession = true;
    const settings = { ...backendSettings(backend) };
    await browser.with(settings);
    expect(within(part()).getByText("someone@gmail.com")).toBeTruthy();
    expect(part().textContent).toMatch(/Signed in with Google\./);
    expect(button("Stop")).toBeNull();
    expect(backend.asked("mail_sign_in")).toHaveLength(1);
  });

  it("stopped: nothing is said, nothing changed, and what was typed is still there", async () => {
    const backend = able();
    const browser = browsing(backend);
    const { user } = await open(backend);
    await user.type(within(part()).getByLabelText("Your e-mail address"), "someone@gmail.com");
    await user.click(button(GOOGLE)!);
    await user.click(button("Stop")!);
    expect(backend.asked("cancel_mail_sign_in")).toHaveLength(1);
    // (until the Rust side has ended it)
    expect(button("Stopping…")!.disabled).toBe(true);
    await browser.with(null);
    expect(button(GOOGLE)).toBeTruthy();
    expect(within(part()).getByLabelText<HTMLInputElement>("Your e-mail address").value).toBe("someone@gmail.com");
    expect(said()).toEqual([]);
  });

  it("a Stop that did not work is said, and can be asked again", async () => {
    const backend = able().answer("cancel_mail_sign_in", () => {
      throw { code: "internal", detail: "made up" };
    });
    const browser = browsing(backend);
    const { user } = await open(backend);
    await user.click(button(GOOGLE)!);
    await user.click(button("Stop")!);
    await saying(/Signing in could not be stopped\./);
    expect(button("Stop")!.disabled).toBe(false);
    await browser.with(null);
  });

  it.each([
    ["mailSignInRefused", "", /was not given permission to send\. Sign in again, and accept it on your mail provider’s page\. At Google, it is a box to tick, which is not ticked for you\./],
    ["mailSignInTimeout", "", /took too long\. Try again\./],
    ["mailSignInUnavailable", "", /cannot sign in to this mail provider: use a password, or an account elsewhere\./],
    ["mailSignInFailed", "invalid_client", /Try again in a moment\. \(invalid_client\)/],
  ])("%s is said in plain words, and the button is there again", async (code, detail, words) => {
    const backend = able();
    const browser = browsing(backend);
    const { user } = await open(backend);
    await user.click(button(MICROSOFT)!);
    await browser.failing({ code, detail });
    await saying(/Signing in with Microsoft did not work\./);
    await saying(words);
    expect(said().join()).not.toMatch(/mail[A-Z]/);
    expect(button(MICROSOFT)).toBeTruthy();
    expect(button("Stop")).toBeNull();
  });
});

describe("an account signed in to", () => {
  it.each([
    ["google", GOOGLE, "someone@gmail.com", "Google"],
    ["microsoft", MICROSOFT, "someone@outlook.com", "Microsoft"],
  ] as const)("at %s shows its address and how, with no password; tried, then signed out", async (_, name, address, called) => {
    const { user, backend } = await open(able());
    await user.click(button(name)!);
    expect(await within(part()).findByText(address)).toBeTruthy();
    expect(part().textContent).toContain(`Signed in with ${called}.`);
    // where the leave is kept, and that there is no password
    expect(part().textContent).toMatch(/does not have its password: the permission to send is kept in your system’s secure store/);
    expect(part().querySelector("input")).toBeNull();
    expect(button("Change")).toBeNull();
    await user.click(button("Try it")!);
    await saying(new RegExp(`It works: ${address.replace(".", "\\.")} sent a message to itself`));
    expect(backend.asked("check_mail_account")).toHaveLength(1);
    await user.click(button("Sign out")!);
    await waitFor(() => expect(backend.asked("set_mail_account")).toEqual([{ account: null, password: null }]));
    await waitFor(() => expect(button(name)).toBeTruthy());
    expect(within(part()).getByLabelText<HTMLInputElement>("Your e-mail address").value).toBe("");
  });

  it("at Microsoft with an address of another house: said under the account, and when tried", async () => {
    const backend = signedIn("microsoft");
    backend.mail = { ...signedInAt("microsoft"), address: "someone@gmail.com", username: "someone@gmail.com" };
    const { user } = await open(backend);
    expect(await within(part()).findByText("someone@gmail.com")).toBeTruthy();
    expect(part().textContent).toContain("Signed in with Microsoft.");
    expect(within(part()).getByRole("note").textContent).toMatch(/has its address at another provider\. Messages leave from Microsoft’s servers under that address/);
    await user.click(button("Try it")!);
    await saying(/someone@gmail\.com sent a message to itself, through Microsoft’s servers: look for it in the junk folder too/);
    expect(said().join(" ")).not.toMatch(/It works/);
  });

  it.each([
    ["microsoft", "someone@hotmail.fr"],
    ["google", "someone@example.org"],
  ] as const)("at %s, %s is not said to be of another house", async (provider, address) => {
    const backend = signedIn(provider);
    backend.mail = { ...signedInAt(provider), address, username: address };
    const { user } = await open(backend);
    expect(await within(part()).findByText(address)).toBeTruthy();
    expect(within(part()).queryByRole("note")).toBeNull();
    await user.click(button("Try it")!);
    await saying(/It works: .+ sent a message to itself/);
  });

  it("signing out says so for as long as the provider is waited for, and is asked once", async () => {
    const backend = signedIn("google");
    let told = () => {};
    backend.answer("set_mail_account", () => {
      backend.mail = null;
      backend.hasMailSession = false;
      return new Promise((done) => (told = () => done(backendSettings(backend))));
    });
    const { user } = await open(backend);
    await user.click(button("Sign out")!);
    expect(within(part()).getByRole("status").textContent).toBe("Signing out…");
    expect([button("Sign out"), button("Try it")]).toEqual([null, null]);
    // (Settings left and opened again: still under way)
    await user.click(within(screen.getByRole("navigation", { name: "Settings" })).getByRole("button", { name: "Sources" }));
    await user.click(within(screen.getByRole("navigation", { name: "Settings" })).getByRole("button", { name: "E-readers" }));
    expect(within(part()).getByRole("status").textContent).toBe("Signing out…");
    await act(async () => told());
    expect(within(part()).getByLabelText<HTMLInputElement>("Your e-mail address").value).toBe("");
    expect(backend.asked("set_mail_account")).toHaveLength(1);
    expect(said()).toEqual([]);
  });

  it("a sign-out that did not work is said, the account still there", async () => {
    const backend = signedIn("microsoft").answer("set_mail_account", () => {
      throw { code: "internal", detail: "made up" };
    });
    const { user } = await open(backend);
    await user.click(button("Sign out")!);
    await waitFor(() => expect(said()).toHaveLength(1));
    expect(button("Sign out")).toBeTruthy();
    expect(within(part()).getByText("someone@outlook.com")).toBeTruthy();
  });

  it("takes the place of the account that had a password", async () => {
    const backend = able();
    backend.mail = { address: "someone@free.fr", host: "smtp.free.fr", port: 587, security: "starttls", username: "someone@free.fr", signIn: null };
    backend.hasMailPassword = true;
    const { user } = await open(backend);
    await user.click(button("Change")!);
    await choose(user, "Outlook.com (Hotmail)");
    expect(button("Cancel")).toBeTruthy();
    await user.click(button(MICROSOFT)!);
    expect(await within(part()).findByText("someone@outlook.com")).toBeTruthy();
    expect(part().textContent).not.toContain("someone@free.fr");
    await user.click(button("Sign out")!);
    // (the form, and not the account being changed)
    await waitFor(() => expect(button("Cancel")).toBeNull());
  });

  it("on a system with no secure store, says where the leave is kept", async () => {
    const backend = signedIn("google");
    const settings = { ...backendSettings(backend), keysInVault: false };
    await open(backend.answer("get_settings", () => settings));
    expect(part().textContent).toMatch(/the permission to send is kept in Armarius’s settings file, not encrypted/);
  });

  it("a fault of the server when tried leaves it signed in", async () => {
    const { user } = await open(
      signedIn("google").answer("check_mail_account", () => {
        throw { code: "mailUnreachable", detail: "" };
      }),
    );
    await user.click(button("Try it")!);
    await saying(/The mail server cannot be reached/);
    await waitFor(() => expect(button("Try it")).toBeTruthy());
    expect(part().querySelector("input")).toBeNull();
  });
});

describe("a leave the provider no longer takes", () => {
  /** Signed in, and the provider has taken the leave back: Armarius finds out when it next uses it. */
  function over(provider: MailSignIn): Backend {
    const backend = signedIn(provider);
    backend.leaveTaken = false;
    return backend;
  }

  it("is said when tried, with the sign-in in its place", async () => {
    const backend = over("google");
    const { user } = await open(backend);
    await user.click(button("Try it")!);
    await waitFor(() => expect(part().textContent).toMatch(/Google no longer lets Armarius send from someone@gmail\.com\. Sign in again\./));
    expect(part().textContent).toMatch(/At Google, tick the box/);
    // (nothing over the button, nor said twice; and no word of a permission kept)
    expect(said()).toEqual([]);
    expect(part().textContent).not.toMatch(/is kept in/);
    expect(button("Try it")).toBeNull();
    expect(button(MICROSOFT)).toBeNull();
    await user.click(button(GOOGLE)!);
    await waitFor(() => expect(button("Try it")).toBeTruthy());
    expect(part().textContent).not.toMatch(/no longer lets/);
  });

  it("is said after a sending, leads back to the sign-in, and is not asked again for nothing", async () => {
    const backend = over("microsoft");
    backend.readers = [{ key: "mail:1", name: "Kindle", owner: "Ada", profile: "kindle", seenAt: "", books: [], address: "ada@kindle.com", mailFormats: BY_MAIL }];
    const { user } = await open(backend);
    const send = async () => {
      await user.click(within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: /^Library/ }));
      const cover = (await screen.findAllByRole("button", { name: /Book 001/ }))[0];
      await user.pointer({ keys: "[MouseRight]", target: cover });
      await user.click(await screen.findByRole("menuitem", { name: /^Send by e-mail to/ }));
    };
    await send();
    await saying(/no longer lets Armarius send/);
    await user.click(within(document.querySelector<HTMLElement>(".toast")!).getByRole("button", { name: "Settings › E-readers" }));
    await screen.findByRole("region", { name: "By e-mail" });
    expect(part().textContent).toMatch(/Microsoft no longer lets Armarius send from someone@outlook\.com\. Sign in again\./);
    expect(part().textContent).not.toMatch(/tick the box/);
    expect(button(MICROSOFT)).toBeTruthy();
    // known to be lost: the next sending leads there by itself
    await send();
    expect(await screen.findByRole("region", { name: "By e-mail" })).toBeTruthy();
    expect(backend.asked("mail_send")).toHaveLength(1);
  });

  it("is still lost after another setting is changed: the settings that come back say so too", async () => {
    const backend = over("google").answer("set_watch_frequency", () => backendSettings(backend));
    const { user } = await open(backend);
    await user.click(button("Try it")!);
    await waitFor(() => expect(button(GOOGLE)).toBeTruthy());
    const settings = within(screen.getByRole("navigation", { name: "Settings" }));
    await user.click(settings.getByRole("button", { name: "Sources" }));
    await user.click(await screen.findByRole("radio", { name: "Only when I ask" }));
    await waitFor(() => expect(backend.asked("set_watch_frequency")).toHaveLength(1));
    await user.click(settings.getByRole("button", { name: "E-readers" }));
    expect(part().textContent).toMatch(/Google no longer lets Armarius send/);
    expect(button("Try it")).toBeNull();
  });

  it("found lost at the opening is shown so; signing out gives the form back", async () => {
    const backend = signedIn("google");
    backend.hasMailSession = false;
    const { user } = await open(backend);
    expect(part().textContent).toMatch(/Google no longer lets Armarius send/);
    await user.click(button("Sign out")!);
    await waitFor(() => expect(within(part()).getByLabelText("Your e-mail address")).toBeTruthy());
  });

  it("in a build that can no longer sign in there, gives the form", async () => {
    const backend = signedIn("google", able("microsoft"));
    backend.hasMailSession = false;
    await open(backend);
    expect(within(part()).getByLabelText<HTMLInputElement>("Your e-mail address").value).toBe("someone@gmail.com");
    expect(within(part()).getByLabelText("App password")).toBeTruthy();
    expect(button(GOOGLE)).toBeNull();
    // (a password is asked for again: it is a password's place that is said, no permission being kept)
    expect(part().textContent).toMatch(/Its password is kept in/);
    expect(part().textContent).not.toMatch(/permission to send is kept/);
  });
});

/** What `get_settings` answers of this backend now. */
function backendSettings(backend: Backend) {
  return {
    keysInVault: true,
    hardcoverSignIn: true,
    watchFrequency: "weekly",
    preferredStore: null,
    dictionary: false,
    mail: backend.mail,
    hasMailPassword: backend.hasMailPassword,
    hasMailSession: backend.hasMailSession,
    mailSignIns: backend.mailSignIns,
    connector: backend.connector,
  };
}
