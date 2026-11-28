import { describe, expect, it } from "vitest";
import { normalizePublisher, publisherPolicy } from "./metadata/publishers";
import { affiliateUrl, appleLink, buyPlan, sortLinks } from "./stores";

describe("publisherPolicy", () => {
  it.each([
    ["Tor Books", "tor"],
    ["Tor Publishing Group", "tor"],
    ["Baen Books", "baen"],
    ["Le Bélial'", "belial"],
    ["Éditions Bragelonne", "bragelonne"],
    ["Angry Robot", "angry-robot"],
  ])("%s → %s", (name, id) => {
    expect(publisherPolicy(name)?.id).toBe(id);
  });

  it.each(["Torrid Romance", "Del Rey", "Black Library", "", null])("%s has no known DRM-free policy", (name) => {
    expect(publisherPolicy(name)).toBeNull();
  });

  it("normalizes names", () => {
    expect(normalizePublisher("Baen Publishing Enterprises, Inc.")).toBe("baen enterprises");
  });
});

describe("buyPlan", () => {
  it("offers French stores for a French book and searches by ISBN", () => {
    const plan = buyPlan({ title: "Le Problème à trois corps", authors: ["Liu Cixin"], language: "fr", isbn: "9782330113553" });
    const ids = plan.links.map((l) => l.id);
    expect(ids).toContain("fnac");
    expect(ids).not.toContain("bookshop");
    const kobo = plan.links.find((l) => l.id === "kobo")!;
    expect(kobo.url).toBe("https://www.kobo.com/fr/fr/search?query=9782330113553");
    expect(plan.links.find((l) => l.id === "amazon")!.url).toContain("amazon.fr");
  });

  it("marks a Tor book DRM-free and downloadable from Kindle", () => {
    const plan = buyPlan({ title: "Horneater", authors: ["Brandon Sanderson"], language: "en", publisher: "Tor Books" });
    expect(plan.policy?.id).toBe("tor");
    expect(plan.links.find((l) => l.id === "kobo")!.drm).toBe("free");
    expect(plan.links.find((l) => l.id === "amazon")!.delivery).toBe("file");
    expect(appleLink("https://books.apple.com/us/book/id1", plan.policy).delivery).toBe("app");
  });

  it("does not guess when the publisher is unknown", () => {
    const plan = buyPlan({ title: "Anarch", authors: ["Dan Abnett"], language: "en", publisher: "Black Library" });
    expect(plan.policy).toBeNull();
    expect(plan.links.every((l) => l.drm === "unknown")).toBe(true);
    expect(plan.links.find((l) => l.id === "amazon")!.delivery).toBe("app");
  });

  it("lists the preferred store first, then stores that deliver a file", () => {
    const plan = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "en" }, { preferred: "amazon" });
    expect(plan.links[0].id).toBe("amazon");
    expect(plan.links[1].delivery).toBe("file");
    const withApple = sortLinks([...plan.links, appleLink("https://books.apple.com/x", null)], "apple");
    expect(withApple[0].id).toBe("apple");
  });

  it.each([
    ["fr", ["kobo", "fnac", "cultura", "leslibraires", "google", "amazon"]],
    ["de", ["kobo", "thalia", "buecher", "google", "amazon"]],
    ["es", ["kobo", "casadellibro", "google", "amazon"]],
    ["it", ["kobo", "ibs", "feltrinelli", "google", "amazon"]],
    ["en", ["kobo", "google", "bookshop", "bookshopUk", "ebooks", "amazon"]],
  ])("offers the bookshops of the book's language (%s)", (language, ids) => {
    const plan = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language, isbn: "9780552131063" });
    expect(plan.links.map((l) => l.id).sort()).toEqual([...ids].sort());
  });

  it("builds each store's search from the ISBN", () => {
    const url = (language: string, id: string) =>
      buyPlan({ title: "x", authors: [], language, isbn: "9782330113553" }).links.find((l) => l.id === id)!.url;
    expect(url("fr", "leslibraires")).toBe("https://www.leslibraires.fr/recherche/?q=9782330113553");
    expect(url("it", "ibs")).toBe("https://www.ibs.it/algolia-search?ts=as&query=9782330113553");
    // "quicksearch=9782330113553" in base64
    expect(url("de", "buecher")).toBe("https://www.buecher.de/ni/search/quick_search/q/cXVpY2tzZWFyY2g9OTc4MjMzMDExMzU1Mw==/");
  });

  it("says Bookshop.org keeps a locked ebook in its app", () => {
    const plan = buyPlan({ title: "Anarch", authors: ["Dan Abnett"], language: "en", publisher: "Black Library" });
    expect(plan.links.find((l) => l.id === "bookshopUk")!.delivery).toBe("app");
  });

  it("gives plain links until a program has accepted Armarius", () => {
    const plan = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "fr" });
    expect(plan.links.every((l) => !l.affiliate)).toBe(true);
    expect(affiliateUrl("fnac", "https://www.fnac.com/")).toBeNull();
    expect(affiliateUrl("kobo", "https://www.kobo.com/")).toBeNull();
  });
});
