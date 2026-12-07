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
    expect(adoptionLabel(t, "en", { step: "index", done: 1200, total: 1811 })).toBe("Reading the books’ cards: 1,200 of 1,811");
  });
});
