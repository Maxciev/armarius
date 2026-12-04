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
  it("offers French stores for a French book and searches by title and author", () => {
    const plan = buyPlan({ title: "Le Problème à trois corps", authors: ["Liu Cixin"], language: "fr", isbn: "9782330113553" });
    const ids = plan.links.map((l) => l.id);
    expect(ids).toContain("fnac");
    expect(ids).not.toContain("bookshop");
    const kobo = plan.links.find((l) => l.id === "kobo")!;
    expect(kobo.url).toBe("https://www.kobo.com/fr/fr/search?query=Le%20Probl%C3%A8me%20%C3%A0%20trois%20corps%20Liu%20Cixin");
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

  it("searches by title and author, the ISBN only at Leslibraires.fr", () => {
    const url = (language: string, id: string, isbn: string | null = "9780000000000") =>
      buyPlan({ title: "Der Herr der Ringe", authors: ["J.R.R. Tolkien"], language, isbn }).links.find((l) => l.id === id)!.url;
    // The ISBN we know is often a print edition's, which ebook stores do not find.
    expect(url("it", "ibs")).toBe("https://www.ibs.it/algolia-search?ts=as&query=Der%20Herr%20der%20Ringe%20J.R.R.%20Tolkien");
    expect(url("en", "ebooks")).toBe("https://www.ebooks.com/searchapp/searchresults.net?term=Der%20Herr%20der%20Ringe%20J.R.R.%20Tolkien");
    // "quicksearch=Der+Herr+der+Ringe+J.R.R.+Tolkien" in base64
    expect(url("de", "buecher")).toBe("https://www.buecher.de/ni/search/quick_search/q/cXVpY2tzZWFyY2g9RGVyK0hlcnIrZGVyK1JpbmdlK0ouUi5SLitUb2xraWVu/");
    // Leslibraires.fr opens the book's page from its ISBN; without one, it searches the title.
    expect(url("fr", "leslibraires")).toBe("https://www.leslibraires.fr/recherche/?q=9780000000000");
    expect(url("fr", "leslibraires", null)).toBe("https://www.leslibraires.fr/recherche/?q=Der%20Herr%20der%20Ringe%20J.R.R.%20Tolkien");
  });

  it("says Bookshop.org keeps a locked ebook in its app", () => {
    const plan = buyPlan({ title: "Anarch", authors: ["Dan Abnett"], language: "en", publisher: "Black Library" });
    expect(plan.links.find((l) => l.id === "bookshopUk")!.delivery).toBe("app");
  });

  it("gives plain links until a program has accepted Armarius", () => {
    const plan = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "fr" });
    expect(plan.links.filter((l) => l.affiliate).map((l) => l.id)).toEqual(["cultura"]);
    expect(affiliateUrl("fnac", "https://www.fnac.com/")).toBeNull();
    expect(affiliateUrl("kobo", "https://www.kobo.com/")).toBeNull();
  });

  it("sends the reader through Awin to the stores that have accepted, with the search kept", () => {
    const french = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "fr" });
    expect(french.links.find((l) => l.id === "cultura")!.url).toBe(
      "https://www.awin1.com/cread.php?awinmid=113876&awinaffid=3169978&ued=https%3A%2F%2Fwww.cultura.com%2Fsearch%2Fresults%3Fsearch_query%3DMort%2520Terry%2520Pratchett",
    );
    const english = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "en" });
    expect(english.links.filter((l) => l.affiliate).map((l) => l.id)).toEqual(["bookshopUk"]);
    expect(english.links.find((l) => l.id === "bookshopUk")!.url).toBe(
      "https://www.awin1.com/cread.php?awinmid=62675&awinaffid=3169978&ued=https%3A%2F%2Fuk.bookshop.org%2Fsearch%3Fkeywords%3DMort%2520Terry%2520Pratchett",
    );
  });

  it("gives plain links everywhere when affiliate links are turned off", () => {
    const plan = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "fr" }, { affiliate: false });
    expect(plan.links.every((l) => !l.affiliate)).toBe(true);
    expect(plan.links.find((l) => l.id === "cultura")!.url).toBe("https://www.cultura.com/search/results?search_query=Mort%20Terry%20Pratchett");
  });
});
