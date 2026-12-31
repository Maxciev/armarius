// The cover on a white page that `window-run.mjs pages` puts in the place of a book's own: what the
// application calls empty margins (`src-tauri/src/folder/margins.rs`) must be there to be found.
import { describe, expect, it } from "vitest";
import { inflateSync } from "node:zlib";
import { coverOnAPage } from "./cover-steps.mjs";

/** The size of a PNG and its pixels, one row after the other, three bytes a pixel. */
function read(png) {
  const [width, height] = [png.readUInt32BE(16), png.readUInt32BE(20)];
  const size = png.readUInt32BE(33);
  const rows = inflateSync(png.subarray(41, 41 + size));
  const at = (x, y) => [...rows.subarray(y * (width * 3 + 1) + 1 + x * 3, y * (width * 3 + 1) + 4 + x * 3)];
  return { width, height, at };
}
const WHITE = [255, 255, 255];

describe("the cover on a page", () => {
  it("is white around the cover, on its four sides, and nowhere at the cover's own edge", () => {
    const { width, height, at } = read(coverOnAPage([90, 90], [40, 60]));
    expect([width, height]).toEqual([90, 90]);
    // (the cover begins at 25, 15 and ends before 65, 75)
    for (const [x, y] of [
      [0, 0],
      [89, 89],
      [24, 45],
      [65, 45],
      [45, 14],
      [45, 75],
    ])
      expect(at(x, y)).toEqual(WHITE);
    for (let y = 15; y < 75; y++) for (const x of [25, 64]) expect(at(x, y)).not.toEqual(WHITE);
    for (let x = 25; x < 65; x++) for (const y of [15, 74]) expect(at(x, y)).not.toEqual(WHITE);
  });
});
