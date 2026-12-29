// @vitest-environment jsdom
// Which files of a comic are its pages, by the engine's own reader of comics (foliate-js,
// `comic-book.js`): what Armarius changed in it.
import { describe, expect, it } from "vitest";
// @ts-expect-error -- the engine's own file, which has no types
import { makeComicBook } from "./vendor/foliate-js/comic-book.js";

/** The pages of a comic that holds these files, in the order they are read. */
const pages = (...names: string[]) => {
  const zip = { entries: names.map((filename) => ({ filename })), loadBlob: async () => new Blob(), getSize: () => 1 };
  return (makeComicBook(zip, { name: "comic.cbz" }) as { sections: { id: string }[] }).sections.map(({ id }) => id);
};

describe("the pages of a comic", () => {
  it("are its pictures, whether their names end in small letters or in capitals", () => {
    expect(pages("10.JPG", "2.JPG", "1.JPG")).toEqual(["1.JPG", "2.JPG", "10.JPG"]);
    expect(pages("03.Png", "01.jpg", "02.JPEG", "04.WEBP")).toEqual(["01.jpg", "02.JPEG", "03.Png", "04.WEBP"]);
  });

  it("are its pictures alone", () => {
    expect(pages("ComicInfo.xml", "1.JPG", "READ ME.TXT", "Thumbs.db")).toEqual(["1.JPG"]);
    expect(() => pages("ComicInfo.xml", "READ ME.TXT")).toThrow("No supported image files");
  });
});
