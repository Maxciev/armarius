// @vitest-environment jsdom
// The sentence beside the progress bar while a folder is taken as the library.
import "../testing/window";
import { describe, expect, it } from "vitest";
import i18n from "../i18n";
import { adoptionLabel } from "./LibraryChooser";

describe("the progress of taking a folder", () => {
  it("says the cards are read into the index, not that covers are made (they come once the library is open)", async () => {
    await i18n.changeLanguage("en");
    const t = i18n.t.bind(i18n);
    expect(adoptionLabel(t, "en", { step: "read", done: 0, total: 0 })).toBe(t("welcome.stepRead"));
    expect(adoptionLabel(t, "en", { step: "cards", done: 10, total: 1811 })).toBe(t("welcome.stepCards", { done: "10", total: "1,811" }));
    expect(adoptionLabel(t, "en", { step: "index", done: 1200, total: 1811 })).toBe("Reading the books’ details: 1,200 of 1,811");
  });

  it("says each step of the reading into the index, its writing counted, as the first opening after an update does", async () => {
    await i18n.changeLanguage("en");
    const t = i18n.t.bind(i18n);
    expect(adoptionLabel(t, "en", { step: "opening", done: 0, total: 0 })).toBe("Opening the library’s index…");
    expect(adoptionLabel(t, "en", { step: "folders", done: 640, total: 1200 })).toBe("Looking through the authors’ folders: 640 of 1,200");
    expect(adoptionLabel(t, "en", { step: "writing", done: 1500, total: 1811 })).toBe("Writing the index: 1,500 of 1,811");
    expect(adoptionLabel(t, "en", { step: "order", done: 0, total: 0 })).toBe("Putting the index in order: titles, authors, series…");
    // an empty folder has no authors' folders to count
    expect(adoptionLabel(t, "en", { step: "folders", done: 0, total: 0 })).toBe(t("welcome.stepRead"));
  });
});
