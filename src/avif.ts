// Covers in AVIF, the format Amazon serves its pictures in.
//
// Armarius's Rust side reads JPEG, PNG and WebP, and has no AV1 decoder: the ones in Rust are a
// large library built with an assembler, for one kind of file. The web view that draws this
// window has one. So when the Rust side meets an AVIF image where it expects a cover (in a book
// added, fetched from a source, picked by hand), it tells the window the picture's number
// ("avif-decode", see avif.rs): the window takes the file, decodes it, draws it, and hands back a
// JPEG, which the Rust side checks like any picture read from a file.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** A picture the window can decode → the same picture as a JPEG file, on white where it lets the page show through. */
export async function toJpeg(picture: ArrayBuffer, type: string): Promise<Uint8Array<ArrayBuffer>> {
  const bitmap = await createImageBitmap(new Blob([picture], { type }));
  try {
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const pen = canvas.getContext("2d");
    if (!pen) throw new Error("nothing to draw on");
    pen.fillStyle = "#fff";
    pen.fillRect(0, 0, canvas.width, canvas.height);
    pen.drawImage(bitmap, 0, 0);
    const jpeg = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/jpeg", 0.92));
    if (!jpeg) throw new Error("the picture could not be drawn");
    return new Uint8Array(await jpeg.arrayBuffer());
  } finally {
    bitmap.close();
  }
}

/** Decodes the AVIF picture that waits under this number, and hands Armarius the JPEG; nothing, when it cannot be decoded. */
export async function decodeAvif(id: number): Promise<void> {
  // (a web view that reads no AVIF, or a file that is not the picture it says: an empty answer)
  const jpeg = await invoke<ArrayBuffer>("avif_picture", { id })
    .then((avif) => toJpeg(avif, "image/avif"))
    .catch(() => new Uint8Array());
  // the picture goes as bytes, not as a list of numbers: its number is named beside it
  await invoke("avif_decoded", jpeg, { headers: { picture: String(id) } });
}

/** Decodes the AVIF pictures Armarius asks for, as long as the window is open. */
export function decodeAvifWhenAsked(): Promise<UnlistenFn> {
  return listen<number>("avif-decode", (asked) => void decodeAvif(asked.payload).catch(() => {}));
}
