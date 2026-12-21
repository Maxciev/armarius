// @vitest-environment jsdom
// The pictures a theme is dressed with are kept only while the window wears them: each was kept
// for good, and a session that looked at every theme and material held some 200 MB more
// (session 68; docs/JOURNAL.md, "Version 0.9.1, built here").
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { drawTexture, drawWallpaper, releaseTextures, woodGrainReady } from "./textures";

let drawn = 0;
const given: string[] = [];
const back: string[] = [];

beforeEach(() => {
  drawn = 0;
  given.length = back.length = 0;
  const pixels = (width: number, height: number) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
    () =>
      ({
        createImageData: pixels,
        getImageData: (_x: number, _y: number, width: number, height: number) => pixels(width, height),
        putImageData: () => {},
        drawImage: () => {},
      }) as never,
  );
  vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockImplementation(() => `data:image/png;base64,${++drawn}`);
  URL.createObjectURL = () => {
    given.push(`blob:${given.length + 1}`);
    return given[given.length - 1];
  };
  URL.revokeObjectURL = (address) => void back.push(address);
  vi.stubGlobal(
    "Image",
    class {
      onload?: () => void;
      set src(_: string) {
        queueMicrotask(() => this.onload?.());
      }
    },
  );
});
afterEach(() => {
  releaseTextures([]);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("the textures kept", () => {
  it("lets go of the theme before, and keeps the one shown", () => {
    const before = drawTexture("paper", "#ffffff", "#000000", 0.1);
    const shown = drawTexture("paper", "#eeeeee", "#000000", 0.1);
    releaseTextures([shown]);
    expect(drawTexture("paper", "#eeeeee", "#000000", 0.1)).toBe(shown);
    expect(drawn).toBe(2);
    expect(drawTexture("paper", "#ffffff", "#000000", 0.1)).not.toBe(before);
    expect(drawn).toBe(3);
  });

  it("gives a wood's pictures back to the system, but not one the window still wears", async () => {
    await woodGrainReady("oak");
    const left = drawTexture("wood", "#a07040", "#503010", 0.5, { wood: "oak" });
    const shown = drawTexture("wood", "#c09060", "#503010", 0.5, { wood: "oak" });
    expect(given).toEqual(["blob:1", "blob:2"]);
    expect(left).toContain("blob:1");
    // (the bookcase's uprights wear the column's picture by its address alone)
    releaseTextures(['url("blob:2")', "none"]);
    expect(back).toEqual(["blob:1"]);
    expect(drawTexture("wood", "#c09060", "#503010", 0.5, { wood: "oak" })).toBe(shown);
  });

  it("keeps the small samples of Settings", () => {
    const sample = drawTexture("paper", "#ffffff", "#000000", 0.1, { scale: 0.2 });
    releaseTextures([]);
    expect(drawTexture("paper", "#ffffff", "#000000", 0.1, { scale: 0.2 })).toBe(sample);
  });
});

// (Safari on a virtual Mac, 2026-12-21: "InvalidStateError: The object is in an invalid state", and Settings did not open)
describe("a canvas whose pixels the system refuses", () => {
  beforeEach(() => {
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(() => {
      const drawing: Record<string, unknown> = {
        createImageData: (width: number, height: number) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) }),
        getImageData: () => {
          throw new DOMException("The object is in an invalid state.", "InvalidStateError");
        },
      };
      return new Proxy(drawing, { get: (own, name) => own[name as string] ?? (() => {}) }) as never;
    });
  });

  it("leaves a wallpaper without its grain, and the page standing", () => {
    for (const kind of ["stripes", "floral", "leopard"] as const) expect(drawWallpaper(kind, { scale: 0.5 })).toContain("url(");
  });

  it("draws a wood without its file", async () => {
    await woodGrainReady("oak");
    expect(drawTexture("wood", "#a07040", "#503010", 0.5, { wood: "oak", scale: 0.25 })).toContain("data:image/png");
  });
});
