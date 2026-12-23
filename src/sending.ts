// Books sent to an e-reader: from the reader's page, from the bar of the books chosen, the
// right-click menu, and books dropped on the reader in the menu's column. What the reader cannot
// open is converted first once the user said so; how far it is, and its Stop, are under "under
// way" on every page, and how it ended is said in the list of messages.
//
// By the cable (`sendBooks`), or by mail (`sendByMail`, docs/MAIL.md) to a reader that has an
// address: the same gesture, "Send to…", lists both.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import i18n from "i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { ConvertPlan, ReaderDevice, SendProblem, SendReport } from "./types";
import { confirmFirst } from "./dialogs";
import { errorMessage, fmtBytes } from "./library";
import { say, sayFailed } from "./messages";
import { sourcesFor } from "./metadata/sources";
import { readerLabel, type KnownReader } from "./readers";
import { doing, over, underWay, type Work } from "./underWay";
import { drawnSaid } from "./useConvert";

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
    const comics = pdfs.some((p) => p.instead) ? ` ${i18n.t("reader.pdfComics")} ${i18n.t("convert.cbzWarning")}` : "";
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
    const drawn = drawnSaid(result.drawnPages);
    if (result.sent.length) {
      const sent = refresh ? count("reader.refreshed", result.sent.length) : t("reader.sent", { count: result.sent.length, n: nf.format(result.sent.length), size: fmtBytes(result.bytes) });
      say([sent, drawn].filter(Boolean).join(" "), { about: reader });
    } else if (drawn) say(drawn, { about: reader });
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

// ---- Where books can be sent

/** A reader plugged in, or one that has an address and is not plugged in. */
export type SendTarget = { by: "cable"; device: ReaderDevice } | { by: "mail"; reader: KnownReader };

/** What "Send to…" lists: the readers plugged in, then those that have an address and are not. */
export function sendTargets(plugged: readonly ReaderDevice[], known: readonly KnownReader[]): SendTarget[] {
  return [
    ...plugged.map((device): SendTarget => ({ by: "cable", device })),
    ...known.filter((reader) => reader.address && !plugged.some((device) => device.key === reader.key)).map((reader): SendTarget => ({ by: "mail", reader })),
  ];
}

/** What tells one from another in a list. */
export function targetKey(to: SendTarget): string {
  return to.by === "cable" ? to.device.root : to.reader.key;
}

/** The reader as the user knows it: one written to by mail with its owner, whose address it is. */
export function targetName(to: SendTarget): string {
  return to.by === "cable" ? to.device.name || i18n.t("reader.title") : readerLabel(to.reader, i18n.t("reader.title"));
}

/** "Send to Kobo Libra 2", "Send by mail to Léa's Kindle". */
export function sendLabel(to: SendTarget): string {
  return i18n.t(to.by === "cable" ? "menu.sendTo" : "menu.mailTo", { name: targetName(to) });
}

/** The entries of the menu a "Send to…" button opens when there are several. */
export function sendItems(targets: readonly SendTarget[], run: (to: SendTarget) => void) {
  return targets.map((to) => ({ key: targetKey(to), label: targetName(to), note: to.by === "mail" ? i18n.t("mail.title") : undefined, onSelect: () => run(to) }));
}

// ---- By mail

/**
 * Opens, at Amazon, the settings where the addresses a Kindle takes mail from are approved: the
 * shop of the language shown, by the link Amazon's own help page on that list gives.
 */
export async function openApproved(): Promise<void> {
  await openUrl(`https://www.${sourcesFor(i18n.language.split("-")[0]).amazonMarketplace}/mn/dcw/myx.html#/home/settings/payment`);
}

/** Kept on this device once the user was told where the addresses a Kindle takes are approved. */
const TOLD = "armarius.mailApproval";

/** Whether to say it now: after the first sending to a Kindle, once. */
function toTellApproval(reader: KnownReader): boolean {
  if (reader.profile !== "kindle") return false;
  try {
    if (localStorage.getItem(TOLD)) return false;
    localStorage.setItem(TOLD, "1");
  } catch {
    // (nothing can be kept here: said again next time)
  }
  return true;
}

/** How many books not sent are named one by one; the others are counted. */
const NAMED = 10;

/**
 * Why books were not sent: the reason alone when it is the same for all that were asked, else the
 * books by their reason (a fault of the server or of the account leaves all those after it with it).
 */
function whyNotSent(problems: readonly SendProblem[], asked: number): unknown {
  if (problems.length === asked && new Set(problems.map(errorMessage)).size === 1) return problems[0];
  const byReason = new Map<string, string[]>();
  for (const p of problems.slice(0, NAMED)) byReason.set(errorMessage(p), [...(byReason.get(errorMessage(p)) ?? []), `“${p.title}”`]);
  const named = [...byReason].map(([reason, titles]) => `${titles.join(", ")} (${reason})`);
  return { code: "booksFailed", detail: named.join("; ") + (problems.length > NAMED ? ` … (+${problems.length - NAMED})` : "") };
}

/** The errors the user puts right where the mail account is set up. */
const OF_THE_ACCOUNT = ["mailNoAccount", "mailNoPassword", "mailSignInLost", "mailSignInUnavailable", "mailUnreachable", "mailNotSecure", "mailRefused", "mailSenderRefused"];

/** The mail account, as a sending needs it. */
export interface MailAccountWays {
  /** Leads to where it is set up. */
  open: () => void;
  /** The provider no longer takes the leave given by signing in. */
  lost: () => void;
}

export const codeOf = (error: unknown) => (error as { code?: string } | null)?.code ?? "";

/**
 * Sends books by mail to the address of a reader, one message each: what each needs is asked
 * first, then what to convert of the user, then they go, under "under way" with their Stop.
 * `format` names the one file chosen by hand, for one book; else Armarius chooses. What is said
 * is that the messages left: whether they arrived cannot be known. Null when nothing was sent.
 */
export async function sendByMail(reader: KnownReader, ids: number[], account: MailAccountWays, format: string | null = null): Promise<SendReport | null> {
  if (!ids.length) return null;
  const t = i18n.t.bind(i18n);
  const about = readerLabel(reader, t("reader.title"));
  // (`causes`: the errors behind the one said, any of which may be the account's)
  const failed = (text: string, error: unknown, causes: readonly unknown[] = [error]) => {
    if (causes.some((cause) => codeOf(cause) === "mailSignInLost")) account.lost();
    sayFailed(text, error, {
      about,
      next: causes.some((cause) => OF_THE_ACCOUNT.includes(codeOf(cause))) ? { label: `${t("settings.title")} › ${t("settings.parts.readers")}`, run: account.open } : undefined,
    });
  };
  // (the line of the sending under way must not be taken by this one, which the Rust side refuses)
  const free = () => {
    if (!underWay("mailing")) return true;
    failed(t("mail.failed"), { code: "alreadyRunning", detail: "" });
    return false;
  };
  if (!free()) return null;
  let plans: ConvertPlan[];
  try {
    plans = (await invoke<ConvertPlan[]>("mail_plans", { reader: reader.key, books: ids, format })).filter((p) => ids.includes(p.book));
  } catch (e) {
    failed(t("mail.failed"), e);
    return null;
  }
  const asked = await conversionsAsked(plans);
  if (!free()) return null;
  const stop = { run: () => invoke("cancel_mail_send"), failed: "mail.notStopped" };
  let shown: Work & { kind: "mailing" } = { kind: "mailing", reader: about, done: 0, total: ids.length, title: "", converting: null, startedAt: Date.now() };
  const show = (next: Partial<typeof shown>) => {
    shown = { ...shown, ...next };
    doing(shown, stop);
  };
  show({});
  const unlisten = await listen<[number, number, string]>("mail-send", (e) => show({ done: e.payload[0], total: e.payload[1], title: e.payload[2], converting: null }));
  const unlistenConvert = await listen<[string, string, number]>("mail-convert", (e) => show({ converting: { title: e.payload[0], to: e.payload[1], percent: e.payload[2] } }));
  try {
    const report = await invoke<SendReport>("mail_send", { reader: reader.key, books: ids, ...asked, format });
    const drawn = drawnSaid(report.drawnPages);
    if (report.sent.length) {
      const left = [count("mail.sent", report.sent.length, { size: fmtBytes(report.bytes) }), drawn].filter(Boolean).join(" ");
      if (toTellApproval(reader)) say(`${left} ${t("mail.approval")}`, { about, next: { label: t("mail.approved"), run: () => void openApproved() } });
      else say(left, { about });
    } else if (drawn) say(drawn, { about });
    if (report.cancelled) say(t("mail.cancelled"), { about });
    // (one the server was given whole without a word after may have left: it is not among those not
    // sent, and it is said last, the message left on the page, for it is not to be sent again at once)
    const unsure = report.failed.filter((p) => p.code === "mailUnsure");
    const notSent = [...report.failed.filter((p) => p.code !== "mailUnsure"), ...report.noFormat];
    if (notSent.length) failed(t("mail.notSent", { n: new Intl.NumberFormat(i18n.language).format(notSent.length) }), whyNotSent(notSent, ids.length), notSent);
    for (const p of unsure) failed(t("mail.unsure", { title: p.title }), p);
    return report;
  } catch (e) {
    failed(t("mail.failed"), e);
    return null;
  } finally {
    unlisten();
    unlistenConvert();
    over("mailing");
  }
}
