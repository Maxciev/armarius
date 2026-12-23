// One's own wallpapers: read from an image, hung, and kept on this device.
//
// wallpaperFit.ts finds where the motif repeats and cuts the tile; this file is its browser side:
// it reads the image, draws, and keeps the result. The images are kept in the webview's database
// (IndexedDB: they are too heavy for localStorage, which held a single small one before); what the
// theme needs at once — each wallpaper's average colour and size — is kept beside the other
// choices in localStorage, so the colours are right from the first paint and the image follows.

import { cutTile, drawnFit, edgesMeet, findDrawing, findFit, matchKind, matches, refineFit, smoothGray, soundFit, tileSize, type Fit, type Gray, type Pixels } from "./wallpaperFit";

/** A wallpaper the user hung, as kept on this device. */
export interface KeptWallpaper {
  id: string;
  /** The name of the image it came from (shown under its sample). */
  name: string;
  /** The width of one tile, in CSS pixels (nothing for an image hung once over the whole back). */
  width: number;
  /** Its average colour: what the text standing on it must read on. */
  average: string;
  /** Hung once over the whole back, not repeated. */
  cover?: boolean;
}

const LIST_KEY = "armarius.wallpapers";
/** The single wallpaper of the first versions: a small image in localStorage. */
const LEGACY_KEY = "armarius.wallpaper";
export const LEGACY_ID = "first";
const DATABASE = "armarius-wallpapers";
const STORE = "images";

/** Each kept wallpaper's image, as an address the page can draw. */
const urls = new Map<string, string>();

export const COLOUR = /^#[0-9a-f]{6}$/;
const ID = /^[a-z0-9]{1,24}$/;

function legacy(): { url: string; width: number; average: string } | null {
  try {
    const raw = JSON.parse(localStorage.getItem(LEGACY_KEY) ?? "null");
    return raw && typeof raw.url === "string" && raw.url.startsWith("data:image/") && typeof raw.width === "number" && COLOUR.test(raw.average) ? raw : null;
  } catch {
    return null;
  }
}

function savedList(): KeptWallpaper[] {
  try {
    const raw = JSON.parse(localStorage.getItem(LIST_KEY) ?? "[]");
    if (!Array.isArray(raw)) return [];
    return raw.flatMap((w) =>
      w && typeof w.id === "string" && ID.test(w.id) && typeof w.width === "number" && w.width >= 0 && typeof w.average === "string" && COLOUR.test(w.average)
        ? [{ id: w.id as string, name: typeof w.name === "string" ? w.name.slice(0, 80) : "", width: w.width as number, average: w.average as string, ...(w.cover === true ? { cover: true } : {}) }]
        : [],
    );
  } catch {
    return [];
  }
}

/** The wallpapers kept on this device, the first hung first. */
export function keptWallpapers(): KeptWallpaper[] {
  const list = savedList();
  // the wallpaper of an earlier version is the first of the gallery (and is moved there for good once the images are read)
  const old = legacy();
  if (old && !list.some((w) => w.id === LEGACY_ID)) {
    if (!urls.has(LEGACY_ID)) urls.set(LEGACY_ID, old.url);
    return [{ id: LEGACY_ID, name: "", width: old.width, average: old.average }, ...list];
  }
  return list;
}

/** The wallpaper a back stands for ("wall-own-<id>"; "wall-own" is the one of the first versions). */
export function wallpaperOfBack(back: string): (KeptWallpaper & { url: string }) | null {
  const found = /^wall-own(?:-([a-z0-9]+))?$/.exec(back);
  if (!found) return null;
  const id = found[1] ?? LEGACY_ID;
  const kept = keptWallpapers().find((w) => w.id === id);
  // (its image may not be read yet: the colours come first, see wallpapersReady)
  return kept ? { ...kept, url: urls.get(id) ?? "" } : null;
}

/** The image of a kept wallpaper, once read. */
export function wallpaperUrl(id: string): string | null {
  return urls.get(id) ?? null;
}

// ---------------------------------------------------------------- the images, in the webview's database

function database(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, 1);
    request.onupgradeneeded = () => request.result.createObjectStore(STORE);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function inStore<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await database();
  try {
    return await new Promise<T>((resolve, reject) => {
      const transaction = db.transaction(STORE, mode);
      const request = run(transaction.objectStore(STORE));
      transaction.oncomplete = () => resolve(request.result);
      transaction.onerror = () => reject(transaction.error);
      transaction.onabort = () => reject(transaction.error);
    });
  } finally {
    db.close();
  }
}

export function blobOfDataUrl(url: string): Blob {
  const [head, body] = url.split(",", 2);
  const type = /^data:([^;,]+)/.exec(head)?.[1] ?? "image/jpeg";
  const bytes = atob(body);
  const out = new Uint8Array(bytes.length);
  for (let i = 0; i < bytes.length; i++) out[i] = bytes.charCodeAt(i);
  return new Blob([out], { type });
}

let reading: Promise<void> | null = null;

/** Resolves once every kept wallpaper's image is read and can be drawn (the theme then paints it). */
export function wallpapersReady(): Promise<void> {
  return (reading ??= (async () => {
    try {
      if (typeof indexedDB === "undefined") return;
      // the wallpaper of an earlier version moves in with the others
      const old = legacy();
      if (old && !savedList().some((w) => w.id === LEGACY_ID)) {
        await inStore("readwrite", (store) => store.put(blobOfDataUrl(old.url), LEGACY_ID));
        localStorage.setItem(LIST_KEY, JSON.stringify([{ id: LEGACY_ID, name: "", width: old.width, average: old.average }, ...savedList()]));
        localStorage.removeItem(LEGACY_KEY);
      }
      for (const w of savedList()) {
        if (urls.has(w.id) && !urls.get(w.id)!.startsWith("data:")) continue;
        const blob = await inStore<unknown>("readonly", (store) => store.get(w.id));
        if (blob instanceof Blob) urls.set(w.id, URL.createObjectURL(blob));
      }
    } catch {
      // no database here: the wallpapers kept are simply not drawn (their colour still is)
    }
  })());
}

/** The names given since the window opened: a wallpaper is in the list only once its image is kept. */
const given = new Set<string>();

/** A name no wallpaper has: the time, then a number (a setup brings several within one millisecond). */
function newId(): string {
  const now = Date.now().toString(36);
  const kept = savedList();
  let id: string;
  let n = 0;
  do id = `${now}${(n++).toString(36).padStart(2, "0")}`;
  while (given.has(id) || kept.some((w) => w.id === id));
  given.add(id);
  return id;
}

/** Keeps a wallpaper's image and what the theme needs of it. Null when this device would not keep it. */
export async function keepWallpaper(image: Blob, about: Omit<KeptWallpaper, "id">): Promise<KeptWallpaper | null> {
  const id = newId();
  const kept: KeptWallpaper = { ...about, id, name: about.name.slice(0, 80) };
  try {
    await wallpapersReady();
    await inStore("readwrite", (store) => store.put(image, id));
    localStorage.setItem(LIST_KEY, JSON.stringify([...savedList(), kept]));
  } catch {
    return null;
  }
  urls.set(id, URL.createObjectURL(image));
  return kept;
}

/** The image of a kept wallpaper as it is kept, for a setup saved as a file; nothing when it cannot be read. */
export async function wallpaperImage(id: string): Promise<Blob | null> {
  try {
    await wallpapersReady();
    const image = await inStore<unknown>("readonly", (store) => store.get(id));
    return image instanceof Blob ? image : null;
  } catch {
    return null;
  }
}

/** Forgets a kept wallpaper and its image. */
export async function removeWallpaper(id: string): Promise<void> {
  try {
    localStorage.setItem(LIST_KEY, JSON.stringify(savedList().filter((w) => w.id !== id)));
    if (id === LEGACY_ID) localStorage.removeItem(LEGACY_KEY);
  } catch {
    // forgotten until the window closes
  }
  const url = urls.get(id);
  if (url?.startsWith("blob:")) URL.revokeObjectURL(url);
  urls.delete(id);
  try {
    await inStore("readwrite", (store) => store.delete(id));
  } catch {
    // its image stays unseen in the database
  }
}

// ---------------------------------------------------------------- reading an image and hanging it

/**
 * How an image is hung: at its repeat, at the repeat of its drawing alone (its colours never come
 * back), with every other strip turned over, as it is, or once over the whole back.
 */
export type HangMode = "match" | "drawn" | "mirror" | "plain" | "cover";

/** A part of an image, as shares of its sides: left, top, right, bottom (0 to 1). */
export type Zone = [number, number, number, number];

/** An image read as a wallpaper: the picture, and where its motif repeats. */
export interface WallpaperReading {
  name: string;
  /** The picture (the part of the image that was kept), at most WORK pixels a side. */
  picture: HTMLCanvasElement;
  /** The size of that part in the image itself. */
  natural: [number, number];
  /** Where the motif repeats, on `picture`. */
  fit: Fit;
  /**
   * Where the paper is cut when its drawing repeats along a side and its colours do not (scales
   * drawn in gold, each filled with its own watercolour), and how wide one motif of the drawing is.
   */
  drawn: { fit: Fit; motif: number } | null;
  /**
   * What was found: a straight match, a half-drop, a tile made to repeat, a drawing that repeats
   * without its colours, a repeat along one side only, none — or none, but edges that seem to
   * meet ("maybe": perhaps a tile made to repeat).
   */
  found: "straight" | "drop" | "ready" | "drawing" | "across" | "down" | "maybe" | "none";
  /** Whether the image is large enough to be hung once over the whole back. */
  covers: boolean;
}

/** A wallpaper hung for the preview: its tile, and how many of the picture's pixels one of the tile's stands for. */
export interface HungWallpaper {
  mode: HangMode;
  tile: HTMLCanvasElement;
  url: string;
  /** Tile pixels per pixel of the picture (below 1 when the tile had to be made smaller). */
  scale: number;
}

/** The picture is worked on at this size at most (its longest side, in pixels). */
const WORK = 2000;
/** The repeat is first looked for on the picture made this small (its longest side, in pixels). */
const SEARCH = 256;
/** No tile is larger than this a side: beyond, it is cut from a smaller picture. */
const TILE = 2048;
/** An image hung once over the whole back must be at least this large, or it shows its pixels. */
export const COVER_MIN = 1600;

function canvasOf(width: number, height: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(width));
  canvas.height = Math.max(1, Math.round(height));
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("no canvas");
  context.imageSmoothingEnabled = true;
  context.imageSmoothingQuality = "high";
  return [canvas, context];
}

/** The picture made smaller, by halves so that nothing shimmers. */
function smaller(from: HTMLCanvasElement | HTMLImageElement, width: number, height: number): HTMLCanvasElement {
  let source: HTMLCanvasElement | HTMLImageElement = from;
  let w = "naturalWidth" in from ? from.naturalWidth : from.width;
  let h = "naturalHeight" in from ? from.naturalHeight : from.height;
  while (w / 2 > width && h / 2 > height) {
    w = Math.ceil(w / 2);
    h = Math.ceil(h / 2);
    const [half, context] = canvasOf(w, h);
    context.drawImage(source, 0, 0, w, h);
    source = half;
  }
  const [out, context] = canvasOf(width, height);
  context.drawImage(source, 0, 0, out.width, out.height);
  return out;
}

function pixelsOf(canvas: HTMLCanvasElement): Pixels {
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("no canvas");
  const data = context.getImageData(0, 0, canvas.width, canvas.height);
  return { data: data.data, width: canvas.width, height: canvas.height };
}

function grayOf(canvas: HTMLCanvasElement): Gray {
  const { data, width, height } = pixelsOf(canvas);
  const out = new Float32Array(width * height);
  for (let i = 0; i < out.length; i++) out[i] = 0.299 * data[i * 4] + 0.587 * data[i * 4 + 1] + 0.114 * data[i * 4 + 2];
  return { data: out, width, height };
}

const within = (width: number, height: number, limit: number): [number, number] => {
  const share = Math.min(1, limit / Math.max(width, height));
  return [Math.max(1, Math.round(width * share)), Math.max(1, Math.round(height * share))];
};

const blobOf = (canvas: HTMLCanvasElement, type: string, quality?: number) =>
  new Promise<Blob>((resolve, reject) => canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("no image"))), type, quality));

/** An address for a picture the page can draw at once: it is decoded before being handed over, so the preview never shows empty. */
async function addressOf(canvas: HTMLCanvasElement, type: string, quality?: number): Promise<string> {
  const url = URL.createObjectURL(await blobOf(canvas, type, quality));
  const image = new Image();
  image.src = url;
  // (a picture that cannot be decoded ahead is drawn as it comes)
  await image.decode().catch(() => undefined);
  return url;
}

/** Lets the page draw (a "looking…" line) before a long computation. */
const breathe = () => new Promise<void>((resolve) => window.setTimeout(resolve, 0));

/**
 * Reads an image as a wallpaper and looks for its repeat: on a small copy first (every move of
 * the picture along itself is tried), then followed to the pixel on larger ones. With a `zone`,
 * only that part of the image is read: a photograph of a room is cut down to the paper alone,
 * clear of the furniture standing in front of it. Null when it is not an image the webview can read.
 */
export async function readWallpaper(file: File, zone?: Zone): Promise<WallpaperReading | null> {
  const address = URL.createObjectURL(file);
  try {
    const image = new Image();
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = () => reject(new Error("not an image"));
      image.src = address;
    });
    let source: HTMLImageElement | HTMLCanvasElement = image;
    let natural: [number, number] = [image.naturalWidth, image.naturalHeight];
    if (zone) {
      const left = Math.round(Math.max(0, Math.min(1, zone[0])) * natural[0]);
      const top = Math.round(Math.max(0, Math.min(1, zone[1])) * natural[1]);
      const wide = Math.round(Math.max(0, Math.min(1, zone[2])) * natural[0]) - left;
      const high = Math.round(Math.max(0, Math.min(1, zone[3])) * natural[1]) - top;
      if (wide >= 8 && high >= 8) {
        const [part, context] = canvasOf(wide, high);
        context.drawImage(image, left, top, wide, high, 0, 0, wide, high);
        source = part;
        natural = [wide, high];
      }
    }
    if (natural[0] < 8 || natural[1] < 8) return null;
    const picture = smaller(source, ...within(...natural, WORK));
    await breathe();
    const small = smaller(picture, ...within(picture.width, picture.height, SEARCH));
    const middle = smaller(picture, ...within(picture.width, picture.height, 512));
    const large = grayOf(picture);
    let fit = findFit(grayOf(small));
    await breathe();
    // (judged on the middle picture, softened: at full size a line one pixel wide that comes back half a pixel off would not meet itself)
    const soft = smoothGray(grayOf(middle));
    fit = soundFit(soft, refineFit(soft, fit, middle.width / small.width));
    fit = refineFit(large, fit, picture.width / middle.width);
    const kind = matchKind(fit);
    const has = (axis: Fit["x"]) => axis.kind !== "none";
    // a side with no repeat: the drawing alone may have one, under colours that never come back
    let drawn: WallpaperReading["drawn"] = null;
    if (kind === "none") {
      await breathe();
      const drawing = findDrawing(large);
      const hung = drawnFit(fit, drawing, picture.width, picture.height);
      if (hung) drawn = { fit: hung, motif: drawing.x.kind === "period" ? drawing.x.period : picture.width };
    }
    const found = kind !== "none" ? kind : drawn ? "drawing" : has(fit.x) ? "across" : has(fit.y) ? "down" : edgesMeet(large) ? "maybe" : "none";
    const name = file.name
      .replace(/\.[a-z0-9]{1,5}$/i, "")
      .replace(/[_-]+/g, " ")
      .trim();
    return { name, picture, natural, fit, drawn, found, covers: Math.max(...natural) >= COVER_MIN };
  } catch {
    return null;
  } finally {
    URL.revokeObjectURL(address);
  }
}

/** The ways an image can be hung, the best first. */
export function hangModes(reading: WallpaperReading): HangMode[] {
  if (matches(reading.fit)) return ["match", "plain", "cover"];
  if (reading.drawn) return ["drawn", "mirror", "plain", "cover"];
  return reading.found === "maybe" ? ["plain", "mirror", "cover"] : ["mirror", "plain", "cover"];
}

/**
 * Hangs the picture for the preview: the tile that will repeat on the back (for "cover", the
 * picture itself). The caller gives the address back with URL.revokeObjectURL when done with it.
 */
export async function hangWallpaper(reading: WallpaperReading, mode: HangMode): Promise<HungWallpaper> {
  await breathe();
  if (mode === "cover") {
    return { mode, tile: reading.picture, url: await addressOf(reading.picture, "image/jpeg", 0.9), scale: 1 };
  }
  const none: Fit = { x: { kind: "none" }, y: { kind: "none" } };
  // (a side where not even the drawing repeats is turned over, as when nothing was found)
  const hanging = mode === "mirror" || mode === "drawn" ? "mirror" : "match";
  let fit = mode === "plain" ? none : mode === "drawn" && reading.drawn ? reading.drawn.fit : reading.fit;
  let picture = reading.picture;
  let scale = 1;
  // a tile that would be too large is cut from a smaller picture, its repeat followed there
  const [wide, high] = tileSize(picture.width, picture.height, fit, hanging);
  if (Math.max(wide, high) > TILE) {
    scale = TILE / Math.max(wide, high);
    picture = smaller(picture, picture.width * scale, picture.height * scale);
    scale = picture.width / reading.picture.width;
    fit = refineFit(grayOf(picture), fit, scale);
  }
  const cut = cutTile(pixelsOf(picture), fit, hanging);
  const [tile, context] = canvasOf(cut.width, cut.height);
  context.putImageData(new ImageData(cut.data as Uint8ClampedArray<ArrayBuffer>, cut.width, cut.height), 0, 0);
  return { mode, tile, url: await addressOf(tile, "image/png"), scale };
}

/** A tile made smaller without losing its join: it is drawn repeating, so its edges are smoothed with what follows them. */
function smallerTile(tile: HTMLCanvasElement, width: number): HTMLCanvasElement {
  let current = tile;
  for (;;) {
    const w = Math.max(width, Math.ceil(current.width / 2));
    const h = Math.max(1, Math.round((current.height * w) / current.width));
    const [out, context] = canvasOf(w, h);
    const pattern = context.createPattern(current, "repeat");
    if (!pattern) return current;
    pattern.setTransform(new DOMMatrix().scale(w / current.width, h / current.height));
    context.fillStyle = pattern;
    context.fillRect(0, 0, w, h);
    current = out;
    if (w <= width) return current;
  }
}

/** The average colour of a picture: the whole of it drawn into one pixel. */
function averageOf(canvas: HTMLCanvasElement): string {
  const tiny = smaller(canvas, 1, 1);
  const [r, g, b] = Array.from(pixelsOf(tiny).data);
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

/**
 * Keeps a hung wallpaper: its tile at twice the width it is shown at (sharp on a dense screen,
 * no heavier than needed), or the whole picture when it covers the back.
 */
export async function keepHung(reading: WallpaperReading, hung: HungWallpaper, width: number): Promise<KeptWallpaper | null> {
  try {
    if (hung.mode === "cover") {
      return await keepWallpaper(await blobOf(reading.picture, "image/jpeg", 0.9), { name: reading.name, width: 0, average: averageOf(reading.picture), cover: true });
    }
    const shown = Math.max(8, Math.round(width));
    const tile = hung.tile.width > shown * 2.4 ? smallerTile(hung.tile, shown * 2) : hung.tile;
    // a small tile is kept exactly; a large one as a JPEG too fine to show at the join
    const image = tile.width * tile.height <= 512 * 512 ? await blobOf(tile, "image/png") : await blobOf(tile, "image/jpeg", 0.93);
    return await keepWallpaper(image, { name: reading.name, width: shown, average: averageOf(tile) });
  } catch {
    return null;
  }
}
