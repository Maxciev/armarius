// The mail providers Armarius knows (docs/MAIL.md, "The mail providers"): the server books leave
// from, read on each one's own help page on 2026-12-22. One not in the list is "another", its
// server typed by hand. No mail leaves from here: the Rust side signs in and sends.

import type { MailAccount, MailSignIn } from "./types";

/** The server messages leave from, and the name the provider signs an account in with. */
export interface MailServer {
  host: string;
  port: number;
  security: MailAccount["security"];
  /** The part before the @ alone; else the whole address. */
  user?: "before";
}

export interface MailProvider {
  id: string;
  /** As it writes itself. */
  name: string;
  /** Its addresses: "gmail.com", or "yahoo.*" for those of every country. */
  domains: string[];
  /** None: it takes no password from an application any more. */
  server?: MailServer;
  /** It asks for a password made for one application: the page where one is made. */
  appPassword?: string;
  /** It refuses every application, the password right, until POP3/IMAP is turned on in the mailbox:
   *  its page that says how (read on 2026-12-28). */
  switchedOn?: string;
  /** Where its accounts can be signed in to, in a build that can (`mailSignIns`). */
  signIn?: MailSignIn;
}

/** The two one can sign in at, as they write themselves. */
export const SIGN_IN_NAMES: Record<MailSignIn, string> = { google: "Google", microsoft: "Microsoft" };

/** The choice of a provider that is not in the list. */
export const OTHER = "other";

export const PROVIDERS: MailProvider[] = [
  { id: "aol", name: "AOL", domains: ["aol.*"], server: { host: "smtp.aol.com", port: 465, security: "tls" }, appPassword: "https://login.aol.com/myaccount/security" },
  { id: "fastmail", name: "Fastmail", domains: ["fastmail.com"], server: { host: "smtp.fastmail.com", port: 465, security: "tls" }, appPassword: "https://app.fastmail.com/settings/security" },
  { id: "free", name: "Free", domains: ["free.fr"], server: { host: "smtp.free.fr", port: 587, security: "starttls" } },
  {
    id: "gmail",
    name: "Gmail",
    domains: ["gmail.com", "googlemail.com"],
    server: { host: "smtp.gmail.com", port: 465, security: "tls" },
    appPassword: "https://myaccount.google.com/apppasswords",
    signIn: "google",
  },
  // (two houses under one name: each address has its own server)
  {
    id: "gmx-com",
    name: "GMX (gmx.com, gmx.fr)",
    domains: ["gmx.com", "gmx.fr"],
    server: { host: "mail.gmx.com", port: 587, security: "starttls" },
    switchedOn: "https://support.gmx.com/pop-imap/toggle.html",
  },
  {
    id: "gmx-net",
    name: "GMX (gmx.net, gmx.de)",
    domains: ["gmx.net", "gmx.de"],
    server: { host: "mail.gmx.net", port: 587, security: "starttls" },
    switchedOn: "https://hilfe.gmx.net/pop-imap/einschalten.html",
  },
  {
    id: "icloud",
    name: "iCloud Mail",
    domains: ["icloud.com", "me.com", "mac.com"],
    server: { host: "smtp.mail.me.com", port: 587, security: "starttls" },
    appPassword: "https://account.apple.com",
  },
  { id: "laposte", name: "La Poste", domains: ["laposte.net"], server: { host: "smtp.laposte.net", port: 587, security: "starttls", user: "before" } },
  { id: "libero", name: "Libero", domains: ["libero.it", "iol.it", "blu.it", "inwind.it"], server: { host: "smtp.libero.it", port: 465, security: "tls" } },
  {
    id: "orange",
    name: "Orange",
    domains: ["orange.fr", "wanadoo.fr"],
    server: { host: "smtp.orange.fr", port: 465, security: "tls" },
    appPassword: "https://espace-client.orange.fr/compte/securite#logiciels",
  },
  // (no sign-in by password since September 2024)
  { id: "outlook", name: "Outlook.com (Hotmail)", domains: ["outlook.*", "hotmail.*", "live.*", "msn.com"], signIn: "microsoft" },
  {
    id: "t-online",
    name: "T-Online",
    domains: ["t-online.de", "magenta.de"],
    server: { host: "securesmtp.t-online.de", port: 465, security: "tls" },
    appPassword: "https://www.telekom.de/hilfe/apps-dienste/e-mail/programm-passwort-verwalten",
  },
  { id: "webde", name: "WEB.DE", domains: ["web.de"], server: { host: "smtp.web.de", port: 587, security: "starttls" }, switchedOn: "https://hilfe.web.de/pop-imap/einschalten.html" },
  {
    id: "yahoo",
    name: "Yahoo Mail",
    domains: ["yahoo.*", "myyahoo.com"],
    server: { host: "smtp.mail.yahoo.com", port: 465, security: "tls" },
    appPassword: "https://login.yahoo.com/account/security",
  },
];

/** Addresses of another house under the same name (Yahoo! Japan has servers of its own). */
const NOT_THEIRS = ["yahoo.co.jp"];

/** Whether a text can be an address: something, an @, a name with a dot in it, no space. */
export function isAddress(text: string): boolean {
  return /^[^\s@<>,;]+@[^\s@<>,;.]+(\.[^\s@<>,;.]+)+$/.test(text);
}

/** The provider an address is of, null when none of the list's. */
export function providerAt(address: string): MailProvider | null {
  if (!isAddress(address)) return null;
  const domain = address.slice(address.indexOf("@") + 1).toLowerCase();
  if (NOT_THEIRS.includes(domain)) return null;
  // ("yahoo.*": yahoo.fr, yahoo.co.uk, not yahoo.example.com)
  const theirs = (d: string) => (d.endsWith(".*") ? domain.startsWith(d.slice(0, -1)) && /^[a-z]{2,3}(\.[a-z]{2})?$/.test(domain.slice(d.length - 1)) : domain === d);
  return PROVIDERS.find((p) => p.domains.some(theirs)) ?? null;
}

/** The provider of an account saved, by where it was signed in to or by its server: `OTHER` when it was typed by hand. */
export function providerOf(account: MailAccount): { id: string } {
  if (account.signIn) return PROVIDERS.find((p) => p.signIn === account.signIn) ?? { id: OTHER };
  return PROVIDERS.find((p) => p.server?.host === account.host && p.server.port === account.port) ?? { id: OTHER };
}

/** Whether an account signed in to at Microsoft has its address at another house. A Microsoft
 *  account can have any address (one of Gmail's, say): its messages then leave from Microsoft's
 *  servers under an address they are not allowed to send for, and are taken for junk
 *  (docs/MAIL.md, "A Microsoft account whose address is elsewhere"). */
export function sentThroughMicrosoft(account: MailAccount): boolean {
  return account.signIn === "microsoft" && providerAt(account.address)?.signIn !== "microsoft";
}

/** The account of an address at a provider of the list, by its password. */
export function accountAt(server: MailServer, address: string): MailAccount {
  const { host, port, security, user } = server;
  return { address, host, port, security, username: user === "before" ? address.slice(0, address.indexOf("@")) : address, signIn: null };
}
