// @vitest-environment jsdom
// The languages of the interface: English is in the window's first file, each other language is
// read when it is shown. (Every file's words are checked in `locales/locales.test.ts`.)
import { describe, expect, it } from "vitest";
import i18n, { languageReady } from "./i18n";

describe("the languages of the interface", () => {
  it("has English at once, and no other language before it is shown", async () => {
    // (the test's window speaks English)
    expect(i18n.t("nav.library")).toBe("Library");
    await languageReady;
    expect(i18n.hasResourceBundle("en", "translation")).toBe(true);
    for (const code of ["fr", "de", "ar", "zh-Hans"]) expect(i18n.hasResourceBundle(code, "translation")).toBe(false);
  });

  it("changes language once its words are there: English meanwhile, never a key", async () => {
    const changing = i18n.changeLanguage("fr");
    // the file is being read: the window still speaks English
    expect(i18n.language).toBe("en");
    expect(i18n.t("nav.library")).toBe("Library");
    await changing;
    expect(i18n.language).toBe("fr");
    expect(i18n.t("nav.library")).toBe("Bibliothèque");
    expect(document.documentElement.lang).toBe("fr");
    // only the language chosen was read
    expect(i18n.hasResourceBundle("de", "translation")).toBe(false);
  });

  it("reads a language written from right to left, and turns the page", async () => {
    await i18n.changeLanguage("ar");
    expect(i18n.t("nav.library")).not.toBe("nav.library");
    expect(i18n.t("nav.library")).not.toBe("Library");
    expect(document.documentElement.dir).toBe("rtl");
    await i18n.changeLanguage("en");
    expect(document.documentElement.dir).toBe("ltr");
  });
});
