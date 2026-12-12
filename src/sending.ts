// Books sent to an e-reader: from the reader's page, from the bar of the books chosen, the
// right-click menu, and books dropped on the reader in the menu's column. What the reader cannot
// open is converted first once the user said so; how far it is, and its Stop, are under "under
// way" on every page, and how it ended is said in the list of messages.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import i18n from "i18next";
import type { ConvertPlan, ReaderDevice, SendReport } from "./types";
import { confirmFirst } from "./dialogs";
import { fmtBytes } from "./library";
import { say, sayFailed } from "./messages";
import { doing, over, type Work } from "./underWay";

/** A count said in the user's language: `count` for the plural, `n` written as numbers are. */
function count(key: string, n: number, more?: Record<string, unknown>): string {
  return i18n.t(key, { count: n, n: new Intl.NumberFormat(i18n.language).format(n), ...more });
}

/**
 * What the user wants done with the books the reader cannot open, or opens poorly, and with those
 * that are only a PDF: asked once for all of them, before anything is sent.
 */
export async function conversionsAsked(plans: readonly ConvertPlan[]): Promise<{ convert: boolean; convertPages: boolean }> {
  // (a KEPUB for a Kobo, the same book in the Kobo's own format, is not asked about)
  const planned = plans.filter((p): p is ConvertPlan & { kind: "convert" } => p.kind === "convert");
  const toConvert = planned.filter((p) => p.why === "unreadable" || p.why === "poor");
  let convert = false;
  if (toConvert.length) {
    const formats = [...new Set(toConvert.map((p) => p.to))].join(", ");
    convert = await confirmFirst(count("reader.convertConfirm", toConvert.length, { formats }));
  }
  // books that are only a PDF: the PDF as it is, or a flowing copy, as the user chooses
  const pdfs = planned.filter((p) => p.why === "pages");
  let convertPages = false;
  if (pdfs.length) {
    const formats = [...new Set(pdfs.map((p) => p.to))].join(", ");
    // (a PDF of pictures of pages has no text to flow: on a reader that opens comics, it becomes a CBZ)
    const comics = pdfs.some((p) => p.instead) ? ` ${i18n.t("reader.pdfComics")}` : "";
    convertPages = await confirmFirst(count("reader.pdfConfirm", pdfs.length, { formats }) + comics, { yes: i18n.t("reader.pdfConvert", { formats }), no: i18n.t("reader.pdfKeep") });
  }
  return { convert, convertPages };
}

export interface Sending {
  device: Pick<ReaderDevice, "root">;
  /** The reader as the user knows it (its name, its owner's). */
  reader: string;
  /** The books sent; none for `refresh`. */
  ids: number[];
  /** The copies already on the reader brought up to date, in place of books sent. */
  refresh?: boolean;
  convert?: boolean;
  convertPages?: boolean;
}

/**
 * Sends books to the reader (or brings its copies up to date), shown under "under way" with its
 * Stop until it ends; what was sent, stopped or not sent is said then. What the reader answered,
 * or null when it failed (said too).
 */
export async function sendBooks({ device, reader, ids, refresh = false, convert = false, convertPages = false }: Sending): Promise<SendReport | null> {
  const t = i18n.t.bind(i18n);
  const stop = { run: () => invoke("cancel_device_send"), failed: "said.sendNotStopped" };
  let shown: Work & { kind: "sending" } = { kind: "sending", reader, refresh, done: 0, total: ids.length, title: "", converting: null, startedAt: Date.now() };
  const show = (next: Partial<typeof shown>) => {
    shown = { ...shown, ...next };
    doing(shown, stop);
  };
  show({});
  const unlisten = await listen<[number, number, string]>("device-send", (e) => show({ done: e.payload[0], total: e.payload[1], title: e.payload[2], converting: null }));
  const unlistenConvert = await listen<[string, string, number]>("device-convert", (e) => show({ converting: { title: e.payload[0], to: e.payload[1], percent: e.payload[2] } }));
  try {
    // "Update" lets the engine decide, book by book, what the reader needs (on a Kobo, mostly a word in its own database)
    const result = refresh ? await invoke<SendReport>("device_refresh", { root: device.root }) : await invoke<SendReport>("device_send", { root: device.root, books: ids, convert, convertPages });
    const nf = new Intl.NumberFormat(i18n.language);
    if (result.sent.length)
      say(refresh ? count("reader.refreshed", result.sent.length) : t("reader.sent", { count: result.sent.length, n: nf.format(result.sent.length), size: fmtBytes(result.bytes) }), { about: reader });
    if (result.cancelled) say(t("reader.cancelled"), { about: reader });
    const notSent = result.failed.length + result.noFormat.length;
    if (notSent) sayFailed(t("said.booksNotSent", { n: nf.format(notSent) }), undefined, { about: reader });
    return result;
  } catch (e) {
    sayFailed(t("said.sendFailed"), e, { about: reader });
    return null;
  } finally {
    unlisten();
    unlistenConvert();
    over("sending");
  }
}

/**
 * Sends books chosen in the library to a reader plugged in: what each needs is asked of the reader
 * first, then what to convert of the user, then they go. Null when nothing was sent.
 */
export async function sendChosen(device: ReaderDevice, reader: string, ids: number[]): Promise<SendReport | null> {
  if (!ids.length) return null;
  let plans: ConvertPlan[];
  try {
    plans = (await invoke<ConvertPlan[]>("convert_plans", { root: device.root, books: ids })).filter((p) => ids.includes(p.book));
  } catch (e) {
    sayFailed(i18n.t("said.sendFailed"), e, { about: reader });
    return null;
  }
  // (a book that cannot be sent at all is said by the sending, with the others not sent)
  const asked = await conversionsAsked(plans);
  return sendBooks({ device, reader, ids, ...asked });
}
