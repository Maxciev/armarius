// The application's menu, at the top of a Mac's screen: About, Settings… (⌘,) and Quit under
// Armarius's name, Edit (without which no field can be copied from nor pasted into by its keys), the
// whole screen, the window. Every entry but Settings… is the system's own; their words are those
// Apple gives them in each language. Read on a Mac only (see `App.tsx`): Windows and Linux have none.
//
// Until it is there, and should it fail, the menu is the one Tauri puts by itself, in English and
// without Settings.

import type { TFunction } from "i18next";
import { getVersion } from "@tauri-apps/api/app";
import { Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";

type System = Parameters<typeof PredefinedMenuItem.new>[0] & object;
type Entry = System | { settings: true; text: string };

const LINE: Entry = { item: "Separator" };

/** The menus and what each holds, in the words of `t`. */
export function macMenus(t: TFunction, version: string): { name: string; window?: boolean; entries: Entry[] }[] {
  return [
    {
      name: "Armarius",
      entries: [
        { item: { About: { name: "Armarius", version } }, text: t("macMenu.about") },
        LINE,
        { settings: true, text: t("macMenu.settings") },
        LINE,
        { item: "Services", text: t("macMenu.services") },
        LINE,
        { item: "Hide", text: t("macMenu.hide") },
        { item: "HideOthers", text: t("macMenu.hideOthers") },
        { item: "ShowAll", text: t("macMenu.showAll") },
        LINE,
        { item: "Quit", text: t("macMenu.quit") },
      ],
    },
    {
      name: t("macMenu.edit"),
      entries: [
        { item: "Undo", text: t("macMenu.undo") },
        { item: "Redo", text: t("macMenu.redo") },
        LINE,
        { item: "Cut", text: t("macMenu.cut") },
        { item: "Copy", text: t("macMenu.copy") },
        { item: "Paste", text: t("macMenu.paste") },
        { item: "SelectAll", text: t("macMenu.selectAll") },
      ],
    },
    { name: t("macMenu.view"), entries: [{ item: "Fullscreen", text: t("macMenu.fullScreen") }] },
    {
      name: t("macMenu.window"),
      window: true,
      entries: [{ item: "Minimize", text: t("macMenu.minimize") }, { item: "Maximize", text: t("macMenu.zoom") }, LINE, { item: "CloseWindow", text: t("macMenu.close") }],
    },
  ];
}

let asked = 0;

/** Puts the menu in the words of `t`, in the place of the one there. `settings`: what Settings… opens. */
export async function putMacMenu(t: TFunction, settings: () => void): Promise<void> {
  const mine = ++asked;
  const version = await getVersion();
  const menus = await Promise.all(
    macMenus(t, version).map(async ({ name, window, entries }) => {
      const items = await Promise.all(
        entries.map((entry) => ("settings" in entry ? MenuItem.new({ id: "settings", text: entry.text, accelerator: "Cmd+,", action: settings }) : PredefinedMenuItem.new(entry))),
      );
      return { window, menu: await Submenu.new({ text: name, items }) };
    }),
  );
  const menu = await Menu.new({ items: menus.map((one) => one.menu) });
  // (another language was chosen meanwhile: its menu comes, or is there)
  if (mine !== asked) return;
  await menu.setAsAppMenu();
  // (the system adds to it what every application's has: the windows, their places on the screen)
  await menus.find((one) => one.window)?.menu.setAsWindowsMenuForNSApp();
}
