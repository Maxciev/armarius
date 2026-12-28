// @vitest-environment jsdom
// The desktop's own theme (`host.ts`): on Omarchy, which the program names before the page's
// scripts, the window wears Omarchy's theme until the user chooses another; that choice is then
// kept as any other, "follow the system" among them. Anywhere else nothing changes.
import { afterEach, describe, expect, it } from "vitest";
import { desktopTheme } from "./host";
import { SETTINGS, keepSettings, schemaOf, windowSettings } from "./windowSettings";

const on = (desktop: unknown) => {
  if (desktop === undefined) delete (globalThis as { __ARMARIUS_DESKTOP__?: unknown }).__ARMARIUS_DESKTOP__;
  else (globalThis as { __ARMARIUS_DESKTOP__?: unknown }).__ARMARIUS_DESKTOP__ = desktop;
};
const kept = () => localStorage.getItem("armarius.theme");

afterEach(() => {
  on(undefined);
  localStorage.clear();
});

describe("the theme of the desktop the window is on", () => {
  it("is Omarchy's on Omarchy, and none anywhere else", () => {
    expect(desktopTheme()).toBeNull();
    on("omarchy");
    expect(desktopTheme()).toBe("tiles");
    // (a name this version does not know, or something that is not a name: as nothing said)
    for (const said of ["gnome", "constructor", "", 3, null, { name: "omarchy" }]) {
      on(said);
      expect([said, desktopTheme()]).toEqual([said, null]);
    }
  });

  it("is what the window wears on Omarchy the first time, nothing chosen and nothing kept", () => {
    expect(windowSettings().theme).toBe("system");
    on("omarchy");
    expect(windowSettings().theme).toBe("tiles");
    expect(SETTINGS.theme.usual).toBe("tiles");
    expect(schemaOf("theme").default).toBe("tiles");
    expect(kept()).toBeNull();
    // (the same computer started on another desktop: the system's again)
    on(undefined);
    expect(windowSettings().theme).toBe("system");
  });

  it("gives way to the user's choice, which is kept: another theme, or the system's light and dark", () => {
    on("omarchy");
    keepSettings({ theme: "terminal" });
    expect([windowSettings().theme, kept()]).toEqual(["terminal", "terminal"]);
    // "follow the system" is a choice there, and is written as one
    keepSettings({ theme: "system" });
    expect([windowSettings().theme, kept()]).toEqual(["system", "system"]);
    // Omarchy's theme chosen again: the usual one, of which nothing is kept
    keepSettings({ theme: "tiles" });
    expect([windowSettings().theme, kept()]).toEqual(["tiles", null]);
  });

  it("changes nothing of what was chosen before, on Omarchy or elsewhere", () => {
    localStorage.setItem("armarius.theme", "dark");
    on("omarchy");
    expect(windowSettings().theme).toBe("dark");
    on(undefined);
    localStorage.setItem("armarius.theme", "tiles");
    expect(windowSettings().theme).toBe("tiles");
    // (elsewhere "follow the system" still keeps nothing, as every version wrote it)
    keepSettings({ theme: "system" });
    expect(kept()).toBeNull();
  });
});
