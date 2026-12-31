// The colour of one point of a PNG, for a run to know what a picture shows (`webkit-run.mjs page`:
// is the screen's picture the window as it is now?). What a browser's driver gives: 8 bits, with or
// without transparency, not interlaced. Nothing of Node reads a picture, and no package is added.

import { inflateSync } from "node:zlib";

const SIGNATURE = "89504e470d0a1a0a";

/** The colour at (x, y), as [red, green, blue]. */
export function colourAt(png, x, y) {
  if (png.subarray(0, 8).toString("hex") !== SIGNATURE) throw new Error("not a PNG");
  let head = null;
  const data = [];
  for (let at = 8; at < png.length;) {
    const length = png.readUInt32BE(at);
    const kind = png.toString("latin1", at + 4, at + 8);
    const piece = png.subarray(at + 8, at + 8 + length);
    if (kind === "IHDR") head = { width: piece.readUInt32BE(0), height: piece.readUInt32BE(4), bits: piece[8], colours: piece[9], interlaced: piece[12] };
    if (kind === "IDAT") data.push(piece);
    at += length + 12;
  }
  const each = { 2: 3, 6: 4 }[head?.colours];
  if (!each || head.bits !== 8 || head.interlaced) throw new Error(`a PNG of a kind not read here: ${JSON.stringify(head)}`);
  if (x < 0 || y < 0 || x >= head.width || y >= head.height) throw new Error(`(${x}, ${y}) is outside a picture of ${head.width} by ${head.height}`);
  const bytes = inflateSync(Buffer.concat(data));
  const row = head.width * each;
  let above = Buffer.alloc(row);
  // (each row is written as what changes from the one above and the point before: read from the first)
  for (let line = 0; ; line++) {
    const from = line * (row + 1);
    const filter = bytes[from];
    const now = Buffer.from(bytes.subarray(from + 1, from + 1 + row));
    for (let i = 0; i < row; i++) {
      const left = i < each ? 0 : now[i - each];
      const up = above[i];
      const corner = i < each ? 0 : above[i - each];
      now[i] += [0, left, up, (left + up) >> 1, filter === 4 ? paeth(left, up, corner) : 0][filter];
    }
    if (line === y) return [...now.subarray(x * each, x * each + 3)];
    above = now;
  }
}

/** Of the three, the nearest to left + up - corner (the PNG's own rule). */
function paeth(left, up, corner) {
  const guess = left + up - corner;
  const [a, b, c] = [left, up, corner].map((one) => Math.abs(guess - one));
  return a <= b && a <= c ? left : b <= c ? up : corner;
}
