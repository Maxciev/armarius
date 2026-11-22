// Where to buy a missing book: the stores that matter for the book's language, how
// the book is delivered (a file for the library, or locked in the store's app) and
// what is known about DRM. Purchases happen in the store; Librarian sells nothing.

import { publisherPolicy, type PublisherPolicy } from "./metadata/publishers";
import { sourcesFor } from "./metadata/sources";

export type StoreId = "kobo" | "apple" | "amazon" | "google" | "fnac" | "bookshop";

export const STORE_NAMES: Record<StoreId, string> = {
  kobo: "Kobo",
  apple: "Apple Books",
  amazon: "Amazon Kindle",
  google: "Google Play Books",
  fnac: "Fnac",
  bookshop: "Bookshop.org",
};

export const STORE_IDS = Object.keys(STORE_NAMES) as StoreId[];

/** "file": an EPUB that can go into the library; "app": the book stays in the store's app. */
export type Delivery = "file" | "app";

export type Drm = "free" | "watermark" | "unknown";

export interface StoreLink {
  id: StoreId;
  name: string;
  url: string;
  delivery: Delivery;
  drm: Drm;
}

/** Kobo store paths (country/language) by book language. */
const KOBO_PATH: Record<string, string> = {
  en: "us/en",
  fr: "fr/fr",
  de: "de/de",
  es: "es/es",
  it: "it/it",
  pt: "br/pt",
  nl: "nl/nl",
  ja: "jp/ja",
  zh: "tw/zh",
  tr: "tr/tr",
  pl: "pl/pl",
};

/**
 * Affiliate identifiers, by store. Empty until Librarian joins the programs; links
 * are plain search links meanwhile. When filled, each link must be disclosed as an
 * affiliate link and the user must be able to turn them off.
 */
export const AFFILIATE_TAGS: Partial<Record<StoreId, { param: string; value: string }>> = {};

function withAffiliate(id: StoreId, url: string, affiliate: boolean): string {
  const tag = AFFILIATE_TAGS[id];
  if (!affiliate || !tag) return url;
  const u = new URL(url);
  u.searchParams.set(tag.param, tag.value);
  return u.toString();
}

export interface BookToBuy {
  title: string;
  authors: string[];
  language: string | null;
  publisher?: string | null;
  isbn?: string | null;
}

export interface BuyPlan {
  links: StoreLink[];
  policy: PublisherPolicy | null;
  appleStorefront: string;
}

export function buyPlan(book: BookToBuy, options: { preferred?: string | null; affiliate?: boolean } = {}): BuyPlan {
  const language = book.language;
  const plan = sourcesFor(language);
  const policy = publisherPolicy(book.publisher);
  const author = book.authors[0] ?? "";
  const query = book.isbn || `${book.title} ${author}`.trim();
  const q = encodeURIComponent(query);
  const drm: Drm = policy?.drm ?? "unknown";
  const links: StoreLink[] = [];
  const add = (id: StoreId, url: string, delivery: Delivery, linkDrm: Drm = drm) =>
    links.push({ id, name: STORE_NAMES[id], url: withAffiliate(id, url, options.affiliate ?? true), delivery, drm: linkDrm });

  add("kobo", `https://www.kobo.com/${(language && KOBO_PATH[language]) || "us/en"}/search?query=${q}`, "file");
  if (language === "fr") add("fnac", `https://www.fnac.com/SearchResult/ResultList.aspx?Search=${q}`, "file");
  add("google", `https://play.google.com/store/search?q=${q}&c=books${language ? `&hl=${language}` : ""}`, "file");
  // Since 2026, Kindle lets DRM-free titles be downloaded as EPUB; the others stay in the Kindle app.
  add("amazon", `https://www.${plan.amazonMarketplace}/s?k=${q}&i=digital-text`, policy ? "file" : "app");
  if (!language || language === "en") add("bookshop", `https://bookshop.org/search?keywords=${q}`, "file");
  // Apple Books has no web search: its link comes from its search API (appleLink), with the price.

  return { links: sortLinks(links, options.preferred), policy, appleStorefront: plan.appleStorefront };
}

/** Preferred store first, then the stores that deliver a file. */
export function sortLinks(links: StoreLink[], preferred?: string | null): StoreLink[] {
  const rank = (l: StoreLink) => (l.id === preferred ? 0 : 2) + (l.delivery === "file" ? 0 : 1);
  return [...links].sort((a, b) => rank(a) - rank(b));
}

/** The Apple Books entry, built from the offer its search API returned. Apple never hands out the file. */
export function appleLink(url: string, policy: PublisherPolicy | null): StoreLink {
  return { id: "apple", name: STORE_NAMES.apple, url, delivery: "app", drm: policy?.drm ?? "unknown" };
}
