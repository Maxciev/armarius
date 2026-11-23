import { describe, expect, it } from "vitest";
import type { Book } from "./types";
import { shelfBooks } from "./library";

let next = 1;
function book(title: string, more: Partial<Book> & { cycle?: [string, number | null] } = {}): Book {
  const { cycle, ...rest } = more;
  return {
    id: next++,
    title,
    sort: title,
    authors: ["R.A. Salvatore"],
    authorSort: "Salvatore, R.A.",
    series: null,
    seriesIndex: 1,
    customSeries: cycle ? [{ label: "cycle", name: "Cycle", value: cycle[0], index: cycle[1] }] : [],
    tags: [],
    languages: ["eng"],
    formats: ["EPUB"],
    pubdate: null,
    added: null,
    rating: null,
    hasCover: true,
    hasComments: false,
    path: "",
    uuid: null,
    ...rest,
  };
}

describe("the books of an author or a cycle", () => {
  const books = [
    book("The Highwayman", { pubdate: "2004-01-01" }),
    book("Exile", { series: "Forgotten Realms", seriesIndex: 2, cycle: ["Dark Elf Trilogy", 2] }),
    book("Echoes of the Fourth Magic", { pubdate: "1990-01-01" }),
    book("Canticle", { series: "Forgotten Realms", seriesIndex: 9, cycle: ["Cleric Quintet", 1] }),
    book("Homeland", { series: "Forgotten Realms", seriesIndex: 1, cycle: ["Dark Elf Trilogy", 1] }),
    book("The Demon Awakens", { series: "Corona", seriesIndex: 1 }),
    book("Elminster", { authors: ["Ed Greenwood"], series: "Forgotten Realms", seriesIndex: 3 }),
    book("Stone of Tymora", { authors: ["R.A. Salvatore", "Geno Salvatore"], pubdate: "2008-01-01" }),
  ];

  it("lists an author's series in order, then the books on their own, oldest first", () => {
    expect(shelfBooks(books, "author", "R.A. Salvatore").map((b) => b.title)).toEqual([
      "The Demon Awakens",
      "Homeland",
      "Exile",
      "Canticle",
      "Echoes of the Fourth Magic",
      "The Highwayman",
      "Stone of Tymora",
    ]);
  });

  it("takes the author's name as it is written, co-authored books included", () => {
    expect(shelfBooks(books, "author", "Geno Salvatore").map((b) => b.title)).toEqual(["Stone of Tymora"]);
    expect(shelfBooks(books, "author", "Salvatore")).toEqual([]);
  });

  it("lists a cycle in its own order", () => {
    expect(shelfBooks(books, "cycle", "Dark Elf Trilogy").map((b) => b.title)).toEqual(["Homeland", "Exile"]);
  });
});
