// @vitest-environment jsdom
// An AVIF picture Armarius cannot read: the window decodes it and hands back a JPEG (avif.ts).
import { afterEach, describe, expect, it, vi } from "vitest";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { decodeAvif, decodeAvifWhenAsked } from "./avif";

/** What the Rust side was asked, and with what. */
function backend(answers: Record<string, (payload: unknown) => unknown>) {
  const asked: { cmd: string; payload: unknown }[] = [];
  mockIPC(
    (cmd, payload) => {
      asked.push({ cmd, payload });
      return answers[cmd]?.(payload);
    },
    { shouldMockEvents: true },
  );
  return asked;
}

/** A window that decodes pictures: jsdom has neither `createImageBitmap` nor a canvas to draw on. */
function decodingWindow(jpeg: Uint8Array) {
  const drawn: string[] = [];
  const bitmap = { width: 600, height: 900, close: vi.fn() };
  vi.stubGlobal("createImageBitmap", vi.fn().mockResolvedValue(bitmap));
  const pen = { fillStyle: "", fillRect: () => drawn.push(`white ${pen.fillStyle}`), drawImage: () => drawn.push("picture") };
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(pen as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (this: HTMLCanvasElement, done, type, quality) {
    drawn.push(`${type} ${quality} ${this.width}x${this.height}`);
    done({ arrayBuffer: async () => jpeg.buffer } as Blob);
  });
  return { drawn, bitmap };
}

const tauri = () => (window as unknown as { __TAURI_INTERNALS__: { invoke: (...asked: unknown[]) => Promise<unknown> } }).__TAURI_INTERNALS__;

afterEach(() => {
  clearMocks();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("an AVIF picture Armarius asks the window to decode", () => {
  it("is taken, decoded and handed back as a JPEG, on white", async () => {
    const jpeg = new Uint8Array([0xff, 0xd8, 0xff, 0xe0]);
    const { drawn, bitmap } = decodingWindow(jpeg);
    const asked = backend({ avif_picture: () => new Uint8Array([1, 2, 3]).buffer });
    await decodeAvif(7);
    expect(asked.map((a) => a.cmd)).toEqual(["avif_picture", "avif_decoded"]);
    expect(asked[0].payload).toEqual({ id: 7 });
    expect(asked[1].payload).toEqual(jpeg);
    expect(drawn).toEqual(["white #fff", "picture", "image/jpeg 0.92 600x900"]);
    expect(bitmap.close).toHaveBeenCalled();
  });

  it("is named beside the JPEG", async () => {
    decodingWindow(new Uint8Array([0xff, 0xd8]));
    backend({ avif_picture: () => new ArrayBuffer(8) });
    const invoke = vi.spyOn(tauri(), "invoke");
    await decodeAvif(42);
    expect(invoke).toHaveBeenLastCalledWith("avif_decoded", expect.any(Uint8Array), { headers: { picture: "42" } });
  });

  it("is answered with nothing when the window cannot decode it", async () => {
    // (jsdom decodes nothing, like a web view without AVIF)
    const asked = backend({ avif_picture: () => new ArrayBuffer(8) });
    await decodeAvif(7);
    expect(asked[1]).toEqual({ cmd: "avif_decoded", payload: new Uint8Array() });
  });

  it("is answered with nothing when it no longer waits", async () => {
    decodingWindow(new Uint8Array([0xff, 0xd8]));
    const asked = backend({ avif_picture: () => Promise.reject({ code: "internal", detail: "no picture waits under this number" }) });
    await decodeAvif(7);
    expect(asked[1]).toEqual({ cmd: "avif_decoded", payload: new Uint8Array() });
  });

  it("is decoded when Armarius says its number, until the window stops listening", async () => {
    const jpeg = new Uint8Array([0xff, 0xd8]);
    decodingWindow(jpeg);
    const asked = backend({ avif_picture: () => new ArrayBuffer(8) });
    const decoded = () => asked.filter((a) => a.cmd === "avif_decoded");
    const stop = await decodeAvifWhenAsked();
    await emit("avif-decode", 3);
    await vi.waitFor(() => expect(decoded()).toHaveLength(1));
    expect(asked.find((a) => a.cmd === "avif_picture")?.payload).toEqual({ id: 3 });
    stop();
    await emit("avif-decode", 4);
    await new Promise((settled) => setTimeout(settled, 0));
    expect(decoded()).toHaveLength(1);
  });
});
