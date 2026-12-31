// A cover on a white page, in the application's own window: the step `cover-margins` of
// `window-run.mjs pages`. A made-up cover with empty margins is put in the place of a book's own in
// the run's copy, the choosing of its cover is opened, and what is offered there must be to take
// the margins away. The offer is looked at, not taken: the engine it may need is downloaded from
// the internet, which a run does not do. The book's own cover is put back after.

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";

/**
 * A cover of `cover` pixels in the middle of a white page of `page` pixels, a PNG: a frame, bands
 * and a sun, so that its four sides are straight lines (`src-tauri/src/folder/margins.rs`).
 */
export function coverOnAPage([width, height] = [900, 900], [w, h] = [400, 600]) {
  const [left, top] = [Math.floor((width - w) / 2), Math.floor((height - h) / 2)];
  const row = width * 3 + 1;
  const pixels = Buffer.alloc(row * height, 255);
  for (let y = 0; y < height; y++) pixels[y * row] = 0;
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const frame = x < 14 || y < 14 || x >= w - 14 || y >= h - 14;
      const sun = (x - w / 2) ** 2 + (y - h * 0.4) ** 2 < (w * 0.22) ** 2;
      const band = Math.floor((y / h) * 9) % 2;
      pixels.set(frame ? [34, 40, 58] : sun ? [214, 158, 62] : band ? [52, 92, 110] : [70, 116, 132], (top + y) * row + 1 + (left + x) * 3);
    }
  const chunk = (name, bytes) => {
    const body = Buffer.concat([Buffer.from(name, "latin1"), bytes]);
    const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    size.writeUInt32BE(bytes.length);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([size, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(pixels)), chunk("IEND", Buffer.alloc(0))]);
}

/** The step, in the run's own hands (`kit`: its page, its step, its presses, its pictures). */
export async function coverSteps({ W, page, step, press, until, picture, toLibrary, words, copy }) {
  await step("cover-margins", "a cover on a white page: what is offered where its cover is chosen is to take the empty margins away", async () => {
    await toLibrary();
    const [book] = await page.eval(`${W}.lines(${W}.wall().slice(3, 4))`);
    const file = join(copy.library, book.path, "cover.jpg");
    const own = readFileSync(file);
    try {
      writeFileSync(file, coverOnAPage());
      await page.clickOn(`[data-book="${book.id}"] .cover`);
      if (!(await until(`${W}.find(".book-page button", ${JSON.stringify(words.like("book.changeCover"))})`))) throw new Error("the book's page has no “Change the cover”");
      await press(".book-page button", "book.changeCover");
      const offer = `${W}.find(".book-enhance p", ${JSON.stringify(words.like("book.enhanceOfferMargins"))})`;
      if (!(await until(`!!(${offer})`))) throw new Error(`not offered: ${await page.eval(`document.querySelector(".book-enhance")?.textContent ?? "nothing said of the cover"`)}`);
      await page.eval(`(document.querySelector(".book-enhance").scrollIntoView({ block: "center" }), 0)`);
      await picture("cover-margins");
      return await page.eval(`document.querySelector(".book-enhance p").textContent`);
    } finally {
      writeFileSync(file, own);
      await page.key("Escape");
      await toLibrary();
    }
  });
}
