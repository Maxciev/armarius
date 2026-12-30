import { describe, expect, it } from "vitest";
import { normalizePublisher, publisherPolicy } from "./metadata/publishers";
import { affiliateUrl, appleLink, buyPlan, servedByFrenchStores, sortLinks } from "./stores";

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
    // Fnac's whole search for a French book: its "Livres en VO" section is for English ones.
    expect(plan.links.find((l) => l.id === "fnac")!.url).toBe("https://www.fnac.com/SearchResult/ResultList.aspx?Search=Le%20Probl%C3%A8me%20%C3%A0%20trois%20corps%20Liu%20Cixin");
    expect(plan.links.find((l) => l.id === "amazon")!.url).toContain("amazon.fr");
  });

  it("marks a Tor book DRM-free and downloadable from Kindle", () => {
    const plan = buyPlan({ title: "Horneater", authors: ["Brandon Sanderson"], language: "en", publisher: "Tor Books" });
    expect(plan.policy?.id).toBe("tor");
    expect(plan.links.find((l) => l.id === "kobo")!.drm).toBe("free");
    expect(plan.links.find((l) => l.id === "amazon")!.delivery).toBe("file");
    expect(appleLink({ url: "https://books.apple.com/us/book/id1" }, "us", plan).delivery).toBe("app");
  });

  it("does not guess when the publisher is unknown", () => {
    const plan = buyPlan({ title: "Anarch", authors: ["Dan Abnett"], language: "en", publisher: "Black Library" });
    expect(plan.policy).toBeNull();
    expect(plan.links.every((l) => l.drm === "unknown")).toBe(true);
    expect(plan.links.find((l) => l.id === "amazon")!.delivery).toBe("app");
  });

  it("lists the preferred store first, then the links that pay Armarius, then the stores that deliver a file", () => {
    const mort = { title: "Mort", authors: ["Terry Pratchett"] };
    const order = (language: string, preferred?: string) => buyPlan({ ...mort, language }, { preferred }).links.map((l) => l.id);
    expect(order("fr")).toEqual(["cultura", "kobo", "fnac", "leslibraires", "google", "amazon"]);
    expect(order("fr", "leslibraires")).toEqual(["leslibraires", "cultura", "kobo", "fnac", "google", "amazon"]);
    // (Bookshop.org UK pays, and keeps its books in its app: before the files all the same)
    expect(order("en")).toEqual(["bookshopUk", "kobo", "google", "ebooks", "amazon", "bookshop"]);
    expect(order("en", "amazon")).toEqual(["amazon", "bookshopUk", "kobo", "google", "ebooks", "bookshop"]);
    // (no program there: as before)
    expect(order("de")).toEqual(["kobo", "thalia", "buecher", "google", "amazon"]);
    const plan = buyPlan({ ...mort, language: "en" }, { preferred: "amazon" });
    const withApple = sortLinks([...plan.links, appleLink({ url: "https://books.apple.com/x" }, "us", plan)], "apple");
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
      "https://www.awin1.com/cread.php?awinmid=113876&awinaffid=3169978&ued=https%3A%2F%2Fwww.cultura.com%2Fsearch%2Fresults.html%3Fsearch_query%3DMort%2520Terry%2520Pratchett%26category_id%3D17076%26category_id_label%3DEbook",
    );
    const english = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "en" });
    expect(english.links.filter((l) => l.affiliate).map((l) => l.id)).toEqual(["bookshopUk"]);
    expect(english.links.find((l) => l.id === "bookshopUk")!.url).toBe(
      "https://www.awin1.com/cread.php?awinmid=62675&awinaffid=3169978&ued=https%3A%2F%2Fuk.bookshop.org%2Fsearch%3Fkeywords%3DMort%2520Terry%2520Pratchett",
    );
  });

  it("offers Fnac and Cultura for an English book to a reader with a French window", () => {
    const plan = buyPlan({ title: "Project Hail Mary", authors: ["Andy Weir"], language: "en" }, { interfaceLanguage: "fr" });
    const ids = plan.links.map((l) => l.id);
    expect(ids).toEqual(expect.arrayContaining(["fnac", "cultura", "bookshop", "bookshopUk", "ebooks"]));
    // Leslibraires.fr stays with French books.
    expect(ids).not.toContain("leslibraires");
    expect(plan.links.find((l) => l.id === "fnac")).toMatchObject({
      url: "https://www.fnac.com/SearchResult/ResultList.aspx?SCat=Livres+en+VO!1&Search=Project%20Hail%20Mary%20Andy%20Weir",
      affiliate: false,
    });
    // Cultura stays a paid link, marked as such.
    expect(plan.links.find((l) => l.id === "cultura")).toMatchObject({
      url: "https://www.awin1.com/cread.php?awinmid=113876&awinaffid=3169978&ued=https%3A%2F%2Fwww.cultura.com%2Fsearch%2Fresults.html%3Fsearch_query%3DProject%2520Hail%2520Mary%2520Andy%2520Weir%26category_id%3D17076%26category_id_label%3DEbook",
      affiliate: true,
    });
  });

  it("offers them to a reader who chose a French store, whatever the window's language", () => {
    const plan = buyPlan({ title: "Project Hail Mary", authors: ["Andy Weir"], language: "en" }, { interfaceLanguage: "en", preferred: "fnac" });
    expect(plan.links[0].id).toBe("fnac");
    expect(plan.links.map((l) => l.id)).toContain("cultura");
  });

  it.each([
    ["en", null],
    ["en", "kobo"],
    ["de", null],
    [null, null],
  ])("does not offer them for an English book with a window in %s and %s chosen", (interfaceLanguage, preferred) => {
    const plan = buyPlan({ title: "Project Hail Mary", authors: ["Andy Weir"], language: "en" }, { interfaceLanguage, preferred });
    const ids = plan.links.map((l) => l.id);
    expect(ids).not.toContain("cultura");
    expect(ids).not.toContain("fnac");
  });

  it("changes nothing for the other languages when the window is in French", () => {
    for (const language of ["fr", "de", "es", "it", "ja", null]) {
      const book = { title: "Mort", authors: ["Terry Pratchett"], language, isbn: "9780552131063" };
      expect(buyPlan(book, { interfaceLanguage: "fr" }).links).toEqual(buyPlan(book).links);
    }
  });

  it("reads the window's language without its region", () => {
    expect(servedByFrenchStores({ interfaceLanguage: "fr-CA" })).toBe(true);
    expect(servedByFrenchStores({ interfaceLanguage: "pt-BR" })).toBe(false);
    expect(servedByFrenchStores({ preferred: "leslibraires" })).toBe(true);
    expect(servedByFrenchStores({})).toBe(false);
  });

  it("gives plain links everywhere when affiliate links are turned off", () => {
    const plan = buyPlan({ title: "Mort", authors: ["Terry Pratchett"], language: "fr" }, { affiliate: false });
    expect(plan.links.every((l) => !l.affiliate)).toBe(true);
    expect(plan.links.find((l) => l.id === "cultura")!.url).toBe("https://www.cultura.com/search/results.html?search_query=Mort%20Terry%20Pratchett&category_id=17076&category_id_label=Ebook");
  });
});
