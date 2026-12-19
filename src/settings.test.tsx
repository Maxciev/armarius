// @vitest-environment jsdom
// Settings, one part at a time (session 50 of the audit): every setting there was before is found
// in its part, and nowhere else; the links of other pages open the part they are about; Look
// opens on the looks ready made, and one chosen is shown at once.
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
    { name: "the looks ready made", find: () => screen.queryByRole("radiogroup", { name: "Look" }) },
    { name: "composing one's bookcase", find: () => screen.queryByText("Compose your bookcase") },
    { name: "its column", find: () => screen.queryByRole("radiogroup", { name: "Column" }) },
    { name: "its back", find: () => screen.queryByRole("radiogroup", { name: "Back" }) },
    { name: "Advanced", find: () => screen.queryByRole("radiogroup", { name: "Advanced" }) },
    { name: "the terminal", find: () => screen.queryByRole("radio", { name: /^Terminal/ }) },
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
    { name: "every folder renamed", find: () => screen.queryByRole("button", { name: "Rename every folder…" }) },
    { name: "another library chosen", find: () => screen.queryByRole("heading", { name: "My library" }) },
  ],
  "E-readers": [
    { name: "a reader's colour", find: () => screen.queryByRole("radiogroup", { name: "Kobo Clara" }) },
    { name: "whose reader it is", find: () => screen.queryByRole("textbox", { name: "Whose?" }) },
  ],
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
  About: [
    { name: "the updates", find: () => screen.queryByRole("heading", { name: "Updates" }) },
    { name: "a message", find: () => screen.queryByRole("button", { name: "Write a message" }) },
    { name: "the address copied", find: () => screen.queryByRole("button", { name: "Copy the address" }) },
    { name: "the journal of faults", find: () => screen.queryByRole("button", { name: "Copy the journal of faults" }) },
    { name: "its folder", find: () => screen.queryByRole("button", { name: "Open its folder" }) },
    { name: "the shortcuts", find: () => screen.queryByRole("heading", { name: "Keyboard shortcuts" }) },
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

  it("goes back from one part to the one before", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    await user.click(within(parts()).getByRole("button", { name: "Sources" }));
    await user.click(within(parts()).getByRole("button", { name: "About" }));
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await waitFor(() => expect(shownPart()).toBe("Sources"));
  });

  it("opens on eight looks ready made, and shows the one chosen at once", async () => {
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    const looks = screen.getByRole("radiogroup", { name: "Look" });
    expect(
      within(looks)
        .getAllByRole("radio")
        .map((r) => r.textContent),
    ).toEqual(["Light theme", "Dark theme", "Follow the system", "Light oak", "Cream paper", "Walnut", "Steel", "English green leather"]);
    await user.click(within(looks).getByRole("radio", { name: "Walnut" }));
    expect(within(looks).getByRole("radio", { name: "Walnut" }).getAttribute("aria-checked")).toBe("true");
    await waitFor(() => expect(localStorage.getItem("armarius.theme")).toBe("walnut"));
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    await user.click(within(looks).getByRole("radio", { name: "Light theme" }));
    await waitFor(() => expect(document.documentElement.getAttribute("data-theme")).toBe("light"));
    // a bookcase composed as one ready made is that one, and what composes it stays open
    const composer = screen.getByText("Compose your bookcase").closest("details")!;
    await user.click(screen.getByText("Compose your bookcase"));
    expect(composer.open).toBe(true);
    await user.click(within(screen.getByRole("radiogroup", { name: "Column" })).getByRole("radio", { name: "Steel" }));
    expect(within(looks).getByRole("radio", { name: "Steel" }).getAttribute("aria-checked")).toBe("true");
    expect(composer.open).toBe(true);
  });
});

describe("composing one's bookcase", () => {
  it("is open when the bookcase shown was composed there, and stays open when it becomes one ready made", async () => {
    localStorage.setItem("armarius.theme", "compose:birch:navy");
    const { user } = await open();
    await user.click(nav("Settings"));
    await screen.findByRole("navigation", { name: "Settings" });
    const composer = screen.getByText("Compose your bookcase").closest("details")!;
    expect(composer.open).toBe(true);
    expect(within(screen.getByRole("radiogroup", { name: "Look" })).queryByRole("radio", { checked: true })).toBeNull();
    await user.click(within(screen.getByRole("radiogroup", { name: "Column" })).getByRole("radio", { name: "Walnut" }));
    await user.click(within(screen.getByRole("radiogroup", { name: "Back" })).getByRole("radio", { name: "The same wood" }));
    expect(
      within(screen.getByRole("radiogroup", { name: "Look" }))
        .getByRole("radio", { name: "Walnut" })
        .getAttribute("aria-checked"),
    ).toBe("true");
    expect(composer.open).toBe(true);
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
    await user.click(await screen.findByRole("button", { name: "Each reader’s colour" }));
    expect(await screen.findByRole("radiogroup", { name: "Kobo Clara" })).toBeTruthy();
    expect(shownPart()).toBe("E-readers");
  });

  it("the palette: each part by its name, the shortcuts in About", async () => {
    const { user } = await open();
    await user.keyboard("{Control>}k{/Control}");
    await user.click(await screen.findByRole("option", { name: /Settings › Sources/ }));
    expect(await screen.findByRole("radiogroup", { name: "Preferred store" })).toBeTruthy();
    await user.keyboard("{Control>}k{/Control}");
    await user.click(await screen.findByRole("option", { name: /Keyboard shortcuts/ }));
    expect(await screen.findByRole("heading", { name: "Keyboard shortcuts" })).toBeTruthy();
    expect(shownPart()).toBe("About");
  });
});
