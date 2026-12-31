import { deflateSync } from "node:zlib";
import { describe, expect, it } from "vitest";
import { colourAt } from "./png.mjs";

/** A PNG of these rows of bytes, each written by one of the format's five ways (`filters`). */
function written(rows, each, filters) {
  const piece = (kind, bytes) => {
    const size = Buffer.alloc(4);
    size.writeUInt32BE(bytes.length);
    return Buffer.concat([size, Buffer.from(kind, "latin1"), bytes, Buffer.alloc(4)]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(rows[0].length / each, 0);
  head.writeUInt32BE(rows.length, 4);
  head.set([8, each === 4 ? 6 : 2, 0, 0, 0], 8);
  const lines = rows.map((row, y) => {
    const filter = filters[y];
    const changes = row.map((value, i) => {
      const left = i < each ? 0 : row[i - each];
      const up = y ? rows[y - 1][i] : 0;
      const corner = y && i >= each ? rows[y - 1][i - each] : 0;
      const guess = left + up - corner;
      const nearest = [left, up, corner].reduce((best, one) => (Math.abs(guess - one) < Math.abs(guess - best) ? one : best));
      return (value - [0, left, up, Math.floor((left + up) / 2), nearest][filter]) & 255;
    });
    return Buffer.from([filter, ...changes]);
  });
  const data = deflateSync(Buffer.concat(lines));
  return Buffer.concat([Buffer.from("89504e470d0a1a0a", "hex"), piece("IHDR", head), piece("IDAT", data.subarray(0, 9)), piece("IDAT", data.subarray(9)), piece("IEND", Buffer.alloc(0))]);
}

describe("the colour of a point of a PNG", () => {
  for (const each of [3, 4])
    it(`is read whatever way its row was written, ${each} bytes a point`, () => {
      // five rows of six points, no two alike, one row for each way
      const rows = [0, 1, 2, 3, 4].map((y) => Array.from({ length: 6 * each }, (_, i) => (y * 71 + i * 37 + ((i * y) % 5) * 19) & 255));
      const png = written(rows, each, [0, 1, 2, 3, 4]);
      for (let y = 0; y < 5; y++) for (let x = 0; x < 6; x++) expect(colourAt(png, x, y)).toEqual(rows[y].slice(x * each, x * each + 3));
    });

  it("is refused outside the picture, and of what is no PNG", () => {
    expect(() => colourAt(written([[1, 2, 3]], 3, [0]), 1, 0)).toThrow("outside");
    expect(() => colourAt(Buffer.from("not a picture"), 0, 0)).toThrow("not a PNG");
  });
});
