// @vitest-environment jsdom
// The window's settings under one description (session C13 of docs/AUDIT.md): what 0.9.3 left on a
// device is read as it was, and written letter for letter as 0.9.3 wrote it; what is not
// understood falls back to the usual, one setting at a time; a value given for the layout is
// refused with its bounds. (The description was also held against 0.9.3's own modules, once, on
// 20,000 devices made at random: docs/JOURNAL.md.)
import { afterEach, describe, expect, it, vi } from "vitest";
import { ORDERS } from "./questions";
import {
  LAYOUT_NAMES,
  LIBRARY_ORDERS,
  SETTINGS,
  SETTING_NAMES,
  keepSettings,
  layoutGiven,
  layoutSchema,
  layoutValues,
  schemaOf,
  understood,
  watchWindowSettings,
  windowSettings,
  type WindowSettings,
} from "./windowSettings";

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

/** A device as 0.9.3 leaves it, everything chosen: each key's own text. */
const LEFT_BY_093: Record<string, string> = {
  "armarius.theme": "compose:walnut:paint-#9aab8f",
  "armarius.darkColumn": "on",
  "armarius.design": '{"density":"large","accent":"teal","evening":{"mode":"scheduled","from":"20:30","to":"06:15"},"shelves":true,"size":115,"highContrast":true}',
  "armarius.library.view": "table",
  "armarius.library.order": '{"order":"published","descending":true}',
  "armarius.library.group": "author",
  "armarius.table.columns": '["title","series","added","rating"]',
  "armarius.table.widths": '{"title":412.5,"series":180,"rating":64}',
  "armarius.readerTable.columns": '["title","size","library"]',
  "armarius.readerTable.widths": '{"title":300}',
  "armarius.series.order": "name",
  "armarius.authors.order": "size",
  "armarius.tags.order": "name",
  "armarius.opening": "library",
};
const AS_CHOSEN: WindowSettings = {
  theme: "compose:walnut:paint-#9aab8f",
  darkColumn: true,
  density: "large",
  accent: "teal",
  evening: "scheduled",
  eveningFrom: "20:30",
  eveningTo: "06:15",
  shelves: true,
  size: 115,
  highContrast: true,
  view: "table",
  order: "published",
  descending: true,
  group: "author",
  columns: ["title", "series", "added", "rating"],
  widths: { title: 412.5, series: 180, rating: 64 },
  readerColumns: ["title", "size", "library"],
  readerWidths: { title: 300 },
  seriesOrder: "name",
  authorsOrder: "size",
  tagsOrder: "name",
  opening: "library",
  // (session RL2: an earlier version kept none)
  askRating: true,
};
const USUAL = Object.fromEntries(SETTING_NAMES.map((name) => [name, SETTINGS[name].usual]));

const leave = (kept: Record<string, string>) => {
  localStorage.clear();
  for (const [key, text] of Object.entries(kept)) localStorage.setItem(key, text);
};
const kept = () => ({ ...localStorage }) as Record<string, string>;

describe("what an earlier version kept", () => {
  it("is read as it was", () => {
    leave(LEFT_BY_093);
    expect(windowSettings()).toEqual(AS_CHOSEN);
    // (reading writes nothing)
    expect(kept()).toEqual(LEFT_BY_093);
  });

  it("is written as it was, letter for letter", () => {
    keepSettings(AS_CHOSEN);
    expect(kept()).toEqual(LEFT_BY_093);
  });

  it("is the usual where nothing was chosen, which keeps no key for the theme, the group, the widths and the opening page", () => {
    expect(windowSettings()).toEqual(USUAL);
    keepSettings(windowSettings());
    expect(Object.keys(kept()).sort()).toEqual([
      "armarius.authors.order",
      "armarius.design",
      "armarius.library.order",
      "armarius.library.view",
      "armarius.readerTable.columns",
      "armarius.series.order",
      "armarius.table.columns",
      "armarius.tags.order",
    ]);
    expect(windowSettings()).toEqual(USUAL);
  });

  it("takes the wall's own order from before session 35, as long as no other was chosen", () => {
    const order = () => [windowSettings().order, windowSettings().descending];
    leave({ "armarius.library.sort": "pubdate" });
    expect(order()).toEqual(["published", false]);
    leave({ "armarius.library.sort": "title", "armarius.library.order": '{"order":"nothing known","descending":true}' });
    expect(order()).toEqual(["title", false]);
    leave({ "armarius.library.sort": "title", "armarius.library.order": '{"order":"rating","descending":true}' });
    expect(order()).toEqual(["rating", true]);
  });
});

describe("what is not understood", () => {
  it("falls back to the usual, one setting at a time", () => {
    leave({
      ...LEFT_BY_093,
      "armarius.design": '{"density":"huge","accent":"teal","evening":{"mode":"always","from":"24:10","to":"06:15"},"shelves":"yes","size":100}',
      "armarius.table.columns": '["rating","gone","title",3]',
      "armarius.table.widths": '{"title":-1,"series":"wide","rating":64,"gone":5}',
      "armarius.library.view": "mosaic",
      "armarius.readerTable.columns": "{not json",
      "armarius.theme": "compose:plastic:same",
    });
    expect(windowSettings()).toEqual({
      ...AS_CHOSEN,
      density: "medium",
      evening: "always",
      eveningFrom: "21:00",
      shelves: false,
      size: 100,
      highContrast: false,
      // (the columns always come in the table's order)
      columns: ["title", "rating"],
      widths: { rating: 64 },
      view: "wall",
      readerColumns: SETTINGS.readerColumns.usual,
      theme: "system",
    });
  });

  it("a theme imported is worn only while it is kept", () => {
    const colors = {
      bg: "#ffffff",
      surface: "#ffffff",
      surface2: "#ffffff",
      sidebar: "#ffffff",
      sidebarInk: "#000000",
      ink: "#000000",
      muted: "#333333",
      line: "#dddddd",
      lineStrong: "#bbbbbb",
      accent: "#003366",
      accentInk: "#ffffff",
    };
    leave({ "armarius.theme": "custom:mine", "armarius.customThemes": JSON.stringify([{ id: "mine", file: { armariusTheme: 1, name: "Mine", colors } }]) });
    expect(windowSettings().theme).toBe("custom:mine");
    localStorage.removeItem("armarius.customThemes");
    expect(windowSettings().theme).toBe("system");
  });
});

describe("keeping", () => {
  it("changes what is given alone, tells who watches, and gives the same object until something changes", () => {
    leave(LEFT_BY_093);
    const before = windowSettings();
    expect(windowSettings()).toBe(before);
    let told = 0;
    const leaveOff = watchWindowSettings(() => told++);
    keepSettings({ eveningTo: "07:30", group: "none" });
    leaveOff();
    keepSettings({ view: "wall" });
    expect(told).toBe(1);
    expect(windowSettings()).toEqual({ ...AS_CHOSEN, eveningTo: "07:30", group: "none", view: "wall" });
    // (a list that did not change is the same list: nothing is drawn again for it)
    expect(windowSettings().columns).toBe(before.columns);
    expect(localStorage.getItem("armarius.library.group")).toBeNull();
  });

  it("holds until the window closes where the device keeps nothing", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("no room");
    });
    keepSettings({ density: "small" });
    expect(windowSettings().density).toBe("small");
    vi.restoreAllMocks();
    keepSettings({ density: "medium" });
    expect(JSON.parse(localStorage.getItem("armarius.design")!).density).toBe("medium");
  });
});

describe("the description", () => {
  it("has a usual value within its own bounds, and a line that says what each is", () => {
    for (const name of SETTING_NAMES) {
      expect([name, understood(name, SETTINGS[name].usual)]).toEqual([name, SETTINGS[name].usual]);
      expect(SETTINGS[name].says).toMatch(/^[A-Z].{10,130}\.$/);
    }
    expect([...LIBRARY_ORDERS, "reading"].sort()).toEqual([...ORDERS].sort());
  });

  it("is said as JSON Schema, the theme left to the themes", () => {
    const schema = layoutSchema() as { properties: Record<string, unknown>; additionalProperties: boolean };
    expect(Object.keys(schema.properties)).toEqual(SETTING_NAMES.filter((name) => name !== "theme" && name !== "darkColumn"));
    expect(schema.additionalProperties).toBe(false);
    expect(schema.properties.density).toEqual({ enum: ["xsmall", "small", "medium", "large", "xlarge"], description: SETTINGS.density.says, default: "medium" });
    expect(schema.properties.eveningFrom).toMatchObject({ type: "string", pattern: "^([01]\\d|2[0-3]):[0-5]\\d$" });
    expect(schema.properties.columns).toMatchObject({ type: "array", minItems: 1, uniqueItems: true });
  });

  it("takes for the layout what it gives, and refuses the rest with its bounds", () => {
    leave(LEFT_BY_093);
    expect(Object.keys(layoutValues())).toEqual(LAYOUT_NAMES);
    expect(layoutGiven(layoutValues())).toEqual({ values: layoutValues(), problems: [] });
    expect(layoutGiven({ density: "small", columns: ["authors", "title"], size: 110, eveningFrom: "9:00", widths: { title: 0 }, readerColumns: ["title", "gone"], theme: "dark", colour: 1 })).toEqual({
      values: { density: "small", columns: ["title", "authors"] },
      problems: [
        { key: "size", wanted: schemaOf("size"), got: 110 },
        { key: "eveningFrom", wanted: schemaOf("eveningFrom"), got: "9:00" },
        { key: "widths", wanted: schemaOf("widths"), got: { title: 0 } },
        { key: "readerColumns", wanted: schemaOf("readerColumns"), got: ["title", "gone"] },
        { key: "theme", got: "dark" },
        { key: "colour", got: 1 },
      ],
    });
    expect(layoutGiven("large").problems).toEqual([{ key: "", got: "large" }]);
    // (nothing given is changed by the asking)
    expect(kept()).toEqual(LEFT_BY_093);
  });
});
