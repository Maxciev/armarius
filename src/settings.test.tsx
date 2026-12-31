// @vitest-environment jsdom
// Settings, one part at a time (session 50 of the audit): every setting there was before is found
// in its part, and nowhere else; the links of other pages open the part they are about; Look
// opens on the three themes (session 57b), the five ready made (session T, and Omarchy since), "follow the system", the
// bookcase composed under them, and one chosen is shown at once.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ATTRIBUTES } from "./dress";
import i18n from "./i18n";
import App from "./App";
import { privacyAt } from "./components/Privacy";
import "./testing/pages";
import { Backend, takeInstalled } from "./testing/backend";

afterEach(async () => {
  await act(() => i18n.changeLanguage("en"));
  for (const backend of takeInstalled()) expect(backend.wholeAsked).toEqual([]);
  localStorage.clear();
});

async function open(backend = new Backend()) {
  backend.readers = [{ key: "kobo-1", name: "Kobo Clara", profile: "kobo", seenAt: "2026-12-01T10:00:00Z", books: [1, 2] }];
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await screen.findByText(/^\d+ books · /);
  return { backend, user };
}

function nav(name: string): HTMLElement {
  return within(screen.getByRole("navigation", { name: "Main navigation" })).getByRole("button", { name: new RegExp(`^${name}\\b`) });
}

/** The list of Settings' parts. */
function parts(): HTMLElement {
  return screen.getByRole("navigation", { name: "Settings" });
}

/** The part shown, by the name of its entry in the list. */
function shownPart(): string | null {
  return (
    within(parts())
      .getAllByRole("button")
      .find((b) => b.getAttribute("aria-current") === "page")?.textContent ?? null
  );
}

/** Every setting of today, by the part it is in: what finds it on the page. */
const EVERY_SETTING: Record<string, { name: string; find: () => HTMLElement | null }[]> = {
  Look: [
    { name: "the themes", find: () => screen.queryByRole("radiogroup", { name: "Look" }) },
    { name: "the terminal", find: () => screen.queryByRole("radio", { name: "Terminal theme" }) },
    { name: "following the system", find: () => screen.queryByRole("radio", { name: "Follow the system" }) },
    { name: "composing one's bookcase", find: () => screen.queryByRole("heading", { name: "Design your bookcase" }) },
    { name: "its column", find: () => screen.queryByRole("radiogroup", { name: "Column" }) },
    { name: "its back", find: () => screen.queryByRole("radiogroup", { name: "Back" }) },
    { name: "Advanced", find: () => screen.queryByText("Advanced") },
    { name: "importing a theme", find: () => screen.queryByRole("button", { name: "Import a theme…" }) },
    { name: "a theme made with an AI", find: () => screen.queryByText("Make your own theme with your AI") },
    { name: "the accent", find: () => screen.queryByRole("radiogroup", { name: "Accent colour" }) },
    { name: "the covers' size", find: () => screen.queryByRole("radiogroup", { name: "Covers" }) },
    { name: "the wooden shelves", find: () => screen.queryByRole("checkbox", { name: "On wooden shelves" }) },
    { name: "evening reading", find: () => screen.queryByRole("radiogroup", { name: "Evening reading" }) },
    { name: "the interface's size", find: () => screen.queryByRole("radiogroup", { name: "Interface size" }) },
    { name: "higher contrast", find: () => screen.queryByRole("checkbox", { name: "Higher contrast" }) },
  ],
  "My library": [
    { name: "the folder read again", find: () => screen.queryByRole("button", { name: "Read the folder again" }) },
    { name: "the text's index", find: () => screen.queryByRole("heading", { name: "The index of the books’ text" }) },
    { name: "every folder renamed", find: () => screen.queryByRole("button", { name: "Rename every folder…" }) },
    { name: "another library chosen", find: () => screen.queryByRole("heading", { name: "My library" }) },
    { name: "this computer's name", find: () => screen.queryByRole("textbox", { name: "Name of this computer" }) },
  ],
  "E-readers": [
    { name: "a reader's colour", find: () => screen.queryByRole("radiogroup", { name: "Kobo Clara" }) },
    { name: "whose reader it is", find: () => screen.queryByRole("textbox", { name: "Belongs to" }) },
    { name: "a reader's e-mail address", find: () => screen.queryByRole("textbox", { name: "E-mail address" }) },
    { name: "a reader added by hand", find: () => screen.queryByRole("button", { name: "Add an e-reader by hand…" }) },
    { name: "the mail account", find: () => screen.queryByRole("region", { name: "By e-mail" }) },
  ],
  People: [{ name: "someone added", find: () => screen.queryByRole("textbox", { name: "First name of who joins" }) }],
  Sources: [
    { name: "Hardcover", find: () => screen.queryByRole("button", { name: "Sign in to Hardcover" }) },
    // (a password field has no role: it is found by its label)
    { name: "Google Books' key", find: () => screen.queryByLabelText("Google Books key", { selector: "input" }) },
    { name: "the preferred store", find: () => screen.queryByRole("radiogroup", { name: "Preferred store" }) },
    { name: "the release watch", find: () => screen.queryByRole("radiogroup", { name: "Check for new releases" }) },
  ],
  "Language and opening": [
    { name: "the language", find: () => screen.queryByRole("combobox", { name: "Language" }) },
    { name: "the opening page", find: () => screen.queryByRole("radiogroup", { name: "Opening page" }) },
  ],
  Assistant: [
    { name: "the connector", find: () => screen.queryByRole("checkbox", { name: "Let an assistant work with Armarius" }) },
    { name: "what it may do", find: () => screen.queryByRole("list", { name: "What it may do" }) },
  ],
  Sharing: [
    { name: "the library given to the house", find: () => screen.queryByRole("checkbox", { name: "Share my library" }) },
    { name: "who can reach it", find: () => screen.queryByRole("radiogroup", { name: "Who can access it" }) },
    { name: "what it gives", find: () => screen.queryByRole("list", { name: "What is shared" }) },
  ],
  About: [
    { name: "the updates", find: () => screen.queryByRole("heading", { name: "Updates" }) },
    { name: "the guide", find: () => screen.queryByRole("button", { name: "The guide armarius.app/guide" }) },
    { name: "a message", find: () => screen.queryByRole("button", { name: "Write a message" }) },
    { name: "the address copied", find: () => screen.queryByRole("button", { name: "Copy the address" }) },
    { name: "the journal of faults", find: () => screen.queryByRole("button", { name: "Copy the error log" }) },
    { name: "its folder", find: () => screen.queryByRole("button", { name: "Open the error log’s folder" }) },
    { name: "the shortcuts", find: () => screen.queryByRole("heading", { name: "Keyboard shortcuts" }) },
    { name: "the licences", find: () => screen.queryByRole("button", { name: "Show the licences" }) },
  ],
};

describe("Settings, one part at a time", () => {
  it("finds every setting of today in its part, and only there", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    expect(shownPart()).toBe("Look");
    expect(
      within(parts())
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(Object.keys(EVERY_SETTING));
    for (const [part, settings] of Object.entries(EVERY_SETTING)) {
      await user.click(within(parts()).getByRole("button", { name: part }));
      expect(shownPart()).toBe(part);
      for (const setting of settings) {
        expect(setting.find(), `${part}: ${setting.name}`).toBeTruthy();
      }
      // what belongs to the other parts is not drawn
      for (const [other, theirs] of Object.entries(EVERY_SETTING)) {
        if (other === part) continue;
        for (const setting of theirs) {
          expect(setting.find(), `${part} holds ${other}: ${setting.name}`).toBeNull();
        }
      }
    }
    // "Coming soon" is gone
    expect(screen.queryByText("Coming soon")).toBeNull();
  }, 20_000);

  // (session 62)
  it("says that no speaker has read the language chosen, unless one has", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    await user.click(within(parts()).getByRole("button", { name: "Language and opening" }));
    expect(screen.queryByText("Machine translation, not yet checked by a speaker.")).toBeNull();
    await user.selectOptions(screen.getByRole("combobox", { name: "Language" }), "de");
    expect(await screen.findByText(/^Von einer Maschine übersetzt/)).toBeTruthy();
    await user.selectOptions(screen.getByRole("combobox", { name: "Sprache" }), "fr");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Langue" })).toBeTruthy());
    expect(screen.queryByText(/machine/)).toBeNull();
    await user.selectOptions(screen.getByRole("combobox", { name: "Langue" }), "en");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Language" })).toBeTruthy());
  });

  // (session 74)
  it("opens the guide on the website, in the window's language when the website has it, in English otherwise", async () => {
    const { backend, user } = await open();
    const opened = () => backend.asked("plugin:opener|open_url").map((asked) => asked.url);
    await user.click(nav("Settings"));
    await user.click(within(parts()).getByRole("button", { name: "About" }));
    for (const [language, address] of [
      ["en", "armarius.app/guide"],
      ["fr", "armarius.app/fr/guide"],
      ["de", "armarius.app/de/guide"],
      ["es", "armarius.app/es/guide"],
      ["pt-BR", "armarius.app/pt-br/guide"],
      ["zh-Hans", "armarius.app/zh-hans/guide"],
      // (the site has no pages in Traditional characters)
      ["zh-Hant", "armarius.app/guide"],
      ["it", "armarius.app/it/guide"],
    ]) {
      await act(() => i18n.changeLanguage(language));
      await user.click(screen.getByRole("button", { name: `${i18n.t("settings.guide")} ${address}` }));
      await waitFor(() => expect(opened().slice(-1)).toEqual([`https://${address}/`]));
    }
    expect(opened()).toHaveLength(8);
  });

  // (docs/MAIL.md, "For the website": Google asks that the page be found in the application)
  it("opens the privacy page on the website, from About and from beside the sign-in to a mail account", async () => {
    const backend = new Backend().answer("device_profiles", () => []);
    backend.mailSignIns = ["google", "microsoft"];
    const { user } = await open(backend);
    const opened = () => backend.asked("plugin:opener|open_url").map((asked) => asked.url);
    const english = "https://armarius.app/privacy/";
    await user.click(nav("Settings"));
    await user.click(within(parts()).getByRole("button", { name: "About" }));
    await user.click(screen.getByRole("button", { name: "Privacy armarius.app/privacy" }));
    await waitFor(() => expect(opened()).toEqual([english]));
    await user.click(within(parts()).getByRole("button", { name: "E-readers" }));
    const byMail = await screen.findByRole("region", { name: "By e-mail" });
    await within(byMail).findByRole("button", { name: "Sign in with Google" });
    await user.click(within(byMail).getByRole("button", { name: "Privacy" }));
    await waitFor(() => expect(opened()).toEqual([english, english]));
    await act(() => i18n.changeLanguage("fr"));
    await user.click(within(screen.getByRole("region", { name: "Par e-mail" })).getByRole("button", { name: "Confidentialité" }));
    await waitFor(() => expect(opened()).toEqual([english, english, "https://armarius.app/fr/confidentialite/"]));
  });

  it("knows the privacy page's address in each language the website has", () => {
    expect(["en", "fr", "de", "es", "pt-BR", "zh-Hans", "zh-Hant", "it"].map(privacyAt)).toEqual([
      "https://armarius.app/privacy/",
      "https://armarius.app/fr/confidentialite/",
      "https://armarius.app/de/datenschutz/",
      "https://armarius.app/es/privacidad/",
      "https://armarius.app/pt-br/privacidade/",
      "https://armarius.app/zh-hans/privacy/",
      "https://armarius.app/privacy/",
      "https://armarius.app/it/privacy/",
    ]);
  });

  it("shows the licences, and says Armarius's own with the address of its source", async () => {
    const backend = new Backend().answer("licences_text", () => "Armarius: licences and notices\n\n- react 19.3.1: MIT [1]\n");
    const { user } = await open(backend);
    await user.click(nav("Settings"));
    await user.click(within(parts()).getByRole("button", { name: "About" }));
    expect(screen.getByText(/Armarius is free software, under the GPL, version 3 \(GPL-3\.0\)/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "github.com/Maxciev/armarius" })).toBeTruthy();
    // ISFDB asks to be named, with the licence of its data
    expect(screen.getByText(/Internet Speculative Fiction Database/)).toBeTruthy();
    for (const name of ["isfdb.org", "creativecommons.org/licenses/by/4.0"]) expect(screen.getByRole("button", { name })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Show the licences" }));
    const dialog = await screen.findByRole("dialog", { name: "Licences" });
    await within(dialog).findByText(/- react 19\.3\.1: MIT/);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Licences" })).toBeNull();
  });

  it("says so when the licences cannot be read", async () => {
    const backend = new Backend().answer("licences_text", () => Promise.reject({ code: "io", detail: "LICENCES.txt is not beside the program" }));
    const { user } = await open(backend);
    await user.click(nav("Settings"));
    await user.click(within(parts()).getByRole("button", { name: "About" }));
    await user.click(screen.getByRole("button", { name: "Show the licences" }));
    expect(await screen.findByText("The licences could not be read")).toBeTruthy();
    expect(screen.queryByRole("dialog", { name: "Licences" })).toBeNull();
  });

  it("goes back from one part to the one before", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    await user.click(within(parts()).getByRole("button", { name: "Sources" }));
    await user.click(within(parts()).getByRole("button", { name: "About" }));
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await waitFor(() => expect(shownPart()).toBe("Sources"));
  });

  it("opens on the three themes, the five ready made, then following the system; the one chosen is shown at once", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    const looks = screen.getByRole("radiogroup", { name: "Look" });
    expect(
      within(looks)
        .getAllByRole("radio")
        .map((r) => r.textContent),
    ).toEqual(["Light theme", "Dark theme", "Terminal theme", "Light terminal theme", "Neon City", "The Grid", "Omarchy", "Grimoire", "Follow the system"]);
    // (the five bookcases of session 50 are no longer one-click looks)
    for (const bookcase of ["Light oak", "Cream paper", "Walnut", "Steel", "English green leather"]) expect(within(looks).queryByRole("radio", { name: bookcase })).toBeNull();
    await user.click(within(looks).getByRole("radio", { name: "Terminal theme" }));
    expect(within(looks).getByRole("radio", { name: "Terminal theme" }).getAttribute("aria-checked")).toBe("true");
    await waitFor(() => expect(localStorage.getItem("armarius.theme")).toBe("terminal"));
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    // one of the five: kept by its name, its colours and what its file adds on <html>
    await user.click(within(looks).getByRole("radio", { name: "Neon City" }));
    await waitFor(() => expect(localStorage.getItem("armarius.theme")).toBe("neon"));
    expect({ ...document.documentElement.dataset }).toMatchObject({
      skin: "neon",
      theme: "dark",
      furniture: "light",
      scene: "traces",
      glow: "on",
      drawn: "set",
      windowLayout: "bitten",
      columnEntries: "slabs",
      panelsFrame: "broken",
    });
    // its column, light or dark by the button at its foot: kept, and the page's own colours as they were
    const column = () => document.documentElement.style.getPropertyValue("--sidebar");
    const shade = screen.getByRole("button", { name: "Dark column" });
    const [loud, page] = [column(), document.documentElement.style.getPropertyValue("--bg")];
    expect(shade.getAttribute("aria-pressed")).toBe("false");
    await user.click(shade);
    expect(shade.getAttribute("aria-pressed")).toBe("true");
    expect(column()).not.toBe(loud);
    expect(document.documentElement.style.getPropertyValue("--bg")).toBe(page);
    expect(localStorage.getItem("armarius.darkColumn")).toBe("on");
    await user.click(shade);
    expect([column(), localStorage.getItem("armarius.darkColumn")]).toEqual([loud, null]);
    // the tiled desktop: its bar over the window, the day and the time in it, for as long as it is worn
    await user.click(within(looks).getByRole("radio", { name: "Omarchy" }));
    await waitFor(() => expect(localStorage.getItem("armarius.theme")).toBe("tiles"));
    expect({ ...document.documentElement.dataset }).toMatchObject({ skin: "tiles", theme: "dark", scene: "pixels", drawn: "set", windowBar: "bar", panelsTitle: "ruled" });
    expect(document.querySelector(".tile-bar time")?.textContent).toMatch(/\d:\d\d/);
    // and nothing of it left on the next
    await user.click(within(looks).getByRole("radio", { name: "Light theme" }));
    for (const name of ["skin", "furniture", "scene", "glow", "prompt", ...ATTRIBUTES]) expect(document.documentElement.dataset[name], name).toBeUndefined();
    expect(document.querySelector(".tile-bar")).toBeNull();
    await waitFor(() => expect(document.documentElement.getAttribute("data-theme")).toBe("light"));
    await user.click(within(looks).getByRole("radio", { name: "Follow the system" }));
    // ("follow the system" is kept as no theme at all)
    await waitFor(() => expect(localStorage.getItem("armarius.theme")).toBeNull());
    expect(within(looks).getByRole("radio", { name: "Follow the system" }).getAttribute("aria-checked")).toBe("true");
    // the terminal is no longer under "Advanced", which holds the rest
    expect(screen.getAllByRole("radio", { name: "Terminal theme" })).toHaveLength(1);
  });

  it("has light and dark, and the two terminals, one button away at the column's foot (session 68)", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    const looks = await screen.findByRole("radiogroup", { name: "Look" });
    const [chosen, kept] = [(name: string) => within(looks).getByRole("radio", { name }).getAttribute("aria-checked"), () => localStorage.getItem("armarius.theme")];
    // the button names the theme it goes to; Settings and what is kept follow
    for (const [from, to, id, back] of [
      ["Light theme", "Dark theme", "dark", "light"],
      ["Terminal theme", "Light terminal theme", "printout", "terminal"],
    ]) {
      await user.click(within(looks).getByRole("radio", { name: from }));
      await user.click(await screen.findByRole("button", { name: to }));
      expect([chosen(to), kept(), document.documentElement.getAttribute("data-theme")]).toEqual(["true", id, id === "dark" ? "dark" : "light"]);
      await user.click(screen.getByRole("button", { name: from }));
      expect([chosen(from), kept()]).toEqual(["true", back]);
    }
    // following the system (light here): to dark, which is then chosen
    await user.click(within(looks).getByRole("radio", { name: "Follow the system" }));
    await user.click(screen.getByRole("button", { name: "Dark theme" }));
    expect(kept()).toBe("dark");
    // a look that is one shade alone has no such button
    await user.click(within(looks).getByRole("radio", { name: "Grimoire" }));
    for (const name of ["Light theme", "Dark theme", "Terminal theme", "Light terminal theme", "Dark column"]) expect(screen.queryByRole("button", { name })).toBeNull();
  });
});

describe("composing one's bookcase", () => {
  it("is shown under the themes, not folded away: a material chosen is the bookcase shown, no theme chosen then", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    const heading = screen.getByRole("heading", { name: "Design your bookcase" });
    expect(heading.closest("details")).toBeNull();
    // under the themes
    const looks = screen.getByRole("radiogroup", { name: "Look" });
    expect(looks.compareDocumentPosition(heading) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await user.click(within(screen.getByRole("radiogroup", { name: "Column" })).getByRole("radio", { name: "Walnut" }));
    await waitFor(() => expect(localStorage.getItem("armarius.theme")).toBe("compose:walnut:same"));
    expect(within(looks).queryByRole("radio", { checked: true })).toBeNull();
    expect(
      within(screen.getByRole("radiogroup", { name: "Column" }))
        .getByRole("radio", { name: "Walnut" })
        .getAttribute("aria-checked"),
    ).toBe("true");
  });

  it.each([
    ["oak", "Light oak"],
    ["paper", "Cream paper"],
    ["walnut", "Walnut"],
    ["steel", "Steel"],
  ])("keeps the bookcase chosen before (%s): shown, its column chosen in the composer", async (theme, column) => {
    localStorage.setItem("armarius.theme", theme);
    const { user } = await open();
    expect(document.documentElement.getAttribute("data-skin")).toBeTruthy();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    expect(localStorage.getItem("armarius.theme")).toBe(theme);
    expect(within(screen.getByRole("radiogroup", { name: "Look" })).queryByRole("radio", { checked: true })).toBeNull();
    expect(
      within(screen.getByRole("radiogroup", { name: "Column" }))
        .getByRole("radio", { name: column })
        .getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("keeps the English green leather chosen before: its back chosen in the composer", async () => {
    localStorage.setItem("armarius.theme", "english");
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    expect(localStorage.getItem("armarius.theme")).toBe("english");
    expect(
      within(screen.getByRole("radiogroup", { name: "Back" }))
        .getByRole("radio", { name: "English green leather" })
        .getAttribute("aria-checked"),
    ).toBe("true");
  });
});

describe("the bookcase's composer, folded by part (lot G of docs/DESIGN-AUDIT.md)", () => {
  const composer = async (theme?: string) => {
    if (theme) localStorage.setItem("armarius.theme", theme);
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    const box = document.querySelector<HTMLElement>(".composer")!;
    const part = (name: string) => [...box.querySelectorAll("details")].find((d) => d.querySelector("summary")!.textContent === name)!;
    const unfolded = () => [...box.querySelectorAll("details")].filter((d) => d.open).map((d) => d.querySelector("summary")!.textContent);
    return { user, box, part, unfolded };
  };

  it("shows the part in use, the others folded", async () => {
    const { unfolded } = await composer();
    expect(unfolded()).toEqual(["Wood"]);
  });

  it("the back in use is unfolded with its column", async () => {
    const { unfolded } = await composer("compose:walnut:paint-olive");
    expect(unfolded()).toEqual(["Wood", "or a paint"]);
  });

  it("a part unfolded stays so when another material is chosen: nothing moves under the pointer", async () => {
    const { user, part, unfolded } = await composer();
    await user.click(part("Metal").querySelector("summary")!);
    expect(unfolded()).toEqual(["Wood", "Metal"]);
    await user.click(within(part("Metal")).getByRole("radio", { name: "Steel" }));
    expect(localStorage.getItem("armarius.theme")).toBe("compose:steel:same");
    expect(unfolded()).toEqual(["Wood", "Metal"]);
    // folded by hand, it stays folded
    await user.click(part("Wood").querySelector("summary")!);
    expect(unfolded()).toEqual(["Metal"]);
  });
});

describe("this computer's name, in My library", () => {
  const field = async (backend?: Backend) => {
    const opened = await open(backend);
    await opened.user.click(nav("Settings"));
    await opened.user.click(within(parts()).getByRole("button", { name: "My library" }));
    return { ...opened, name: await screen.findByRole<HTMLInputElement>("textbox", { name: "Name of this computer" }) };
  };

  it("is given with Enter, and is the system's again once left empty", async () => {
    const { backend, user, name } = await field();
    expect(name.value).toBe("Desk");
    await user.clear(name);
    await user.type(name, "Kitchen{Enter}");
    await waitFor(() => expect(backend.computer).toBe("Kitchen"));
    await user.clear(name);
    await user.tab();
    await waitFor(() => expect(name.value).toBe("Desk"));
    // left as it was, nothing is asked
    await user.click(name);
    await user.tab();
    expect(backend.asked("set_computer_name").map((asked) => asked.name)).toEqual(["Kitchen", ""]);
  });

  it("is put back when it cannot be kept, and why is said", async () => {
    const { user, name } = await field(new Backend().answer("set_computer_name", () => Promise.reject({ code: "io", detail: "the disk is full" })));
    await user.clear(name);
    await user.type(name, "Kitchen{Enter}");
    expect(await screen.findByText(/the disk is full/)).toBeTruthy();
    await waitFor(() => expect(name.value).toBe("Desk"));
  });
});

describe("a link from another page opens the right part of Settings", () => {
  it("the release watch's sign in: Sources", async () => {
    const { user } = await open();
    await user.click(nav("Missing books"));
    await user.click(await screen.findByRole("button", { name: "Sign in" }));
    expect(await screen.findByRole("button", { name: "Sign in to Hardcover" })).toBeTruthy();
    expect(shownPart()).toBe("Sources");
  });

  it("the readers' colours on the E-reader page: E-readers", async () => {
    const { user } = await open();
    await user.click(nav("E-reader"));
    await user.click(await screen.findByRole("button", { name: "Colour of each e-reader" }));
    expect(await screen.findByRole("radiogroup", { name: "Kobo Clara" })).toBeTruthy();
    expect(shownPart()).toBe("E-readers");
  });

  it("the palette: each part by its name, the shortcuts in About too", async () => {
    const { user } = await open();
    await user.keyboard("{Control>}k{/Control}");
    await user.click(await screen.findByRole("option", { name: /Settings › Sources/ }));
    expect(await screen.findByRole("radiogroup", { name: "Preferred store" })).toBeTruthy();
    await user.keyboard("{Control>}k{/Control}");
    await user.click(await screen.findByRole("option", { name: /Settings › About/ }));
    // (the same list as "?" shows)
    expect(await screen.findByRole("heading", { name: "Keyboard shortcuts" })).toBeTruthy();
    expect(shownPart()).toBe("About");
  });
});
