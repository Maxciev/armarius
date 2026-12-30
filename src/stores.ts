// Where to buy a missing book: the stores that matter for the book's language, how
// the book is delivered (a file for the library, or locked in the store's app) and
// what is known about DRM. Purchases happen in the store; Armarius sells nothing.

import { publisherPolicy, type PublisherPolicy } from "./metadata/publishers";
import { sourcesFor } from "./metadata/sources";

export type StoreId =
  "kobo" | "apple" | "amazon" | "google" | "fnac" | "cultura" | "leslibraires" | "thalia" | "buecher" | "casadellibro" | "ibs" | "feltrinelli" | "bookshop" | "bookshopUk" | "ebooks";

export const STORE_NAMES: Record<StoreId, string> = {
  kobo: "Kobo",
  apple: "Apple Books",
  amazon: "Amazon Kindle",
  google: "Google Play Books",
  fnac: "Fnac",
  cultura: "Cultura",
  leslibraires: "Leslibraires.fr",
  thalia: "Thalia",
  buecher: "bücher.de",
  casadellibro: "Casa del Libro",
  ibs: "IBS",
  feltrinelli: "laFeltrinelli",
  bookshop: "Bookshop.org (US)",
  bookshopUk: "Bookshop.org (UK)",
  ebooks: "eBooks.com",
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
  /** The link pays Armarius a commission; the panel must say so. */
  affiliate: boolean;
  /** Its price, as the store writes it: Apple Books alone gives one. */
  price?: string | null;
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
 * Affiliate programs. Until a store accepts Armarius, its link is a plain link.
 * Every paid link is labelled in the panel ("affiliate" on StoreLink), and the
 * panel says above the list why: the reader chooses the store, and an affiliate
 * link costs nothing more. There is deliberately no switch to turn them off.
 *
 * Awin: one publisher id for Armarius (Awin dashboard, top right), and per store
 * the advertiser id below. A store goes into AWIN_ACCEPTED once it has accepted.
 * IBS and Feltrinelli are on Awin too: add their advertiser ids from the dashboard.
 */
export const AWIN_PUBLISHER_ID = "3169978";
export const AWIN_ADVERTISERS: Partial<Record<StoreId, number>> = {
  fnac: 12665,
  cultura: 113876,
  thalia: 14158,
  buecher: 14584,
  casadellibro: 21491,
  bookshopUk: 62675,
};
export const AWIN_ACCEPTED: StoreId[] = ["cultura", "bookshopUk"];

/** Rakuten Advertising, for Kobo: publisher id and Kobo's advertiser id (mid), once accepted. */
export const RAKUTEN_KOBO = { id: "", mid: "" };

/** The paid version of a store link, or null when Armarius has no accepted program for that store. */
export function affiliateUrl(id: StoreId, url: string): string | null {
  const awin = AWIN_ADVERTISERS[id];
  if (AWIN_PUBLISHER_ID && awin && AWIN_ACCEPTED.includes(id)) {
    return `https://www.awin1.com/cread.php?awinmid=${awin}&awinaffid=${AWIN_PUBLISHER_ID}&ued=${encodeURIComponent(url)}`;
  }
  if (id === "kobo" && RAKUTEN_KOBO.id && RAKUTEN_KOBO.mid) {
    return `https://click.linksynergy.com/deeplink?id=${RAKUTEN_KOBO.id}&mid=${RAKUTEN_KOBO.mid}&murl=${encodeURIComponent(url)}`;
  }
  return null;
}

/** bücher.de puts its query in the path, as base64 of "quicksearch=<words>". */
function buecherSearch(query: string): string {
  const bytes = new TextEncoder().encode(`quicksearch=${query.replace(/\s+/g, "+")}`);
  const base64 = btoa(String.fromCharCode(...bytes));
  // Keep "=" as the site writes it; "/" and "+" would break the path.
  return `https://www.buecher.de/ni/search/quick_search/q/${base64.replace(/\//g, "%2F").replace(/\+/g, "%2B")}/`;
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
  appleStorefronts: string[];
}

export interface BuyOptions {
  /** The store chosen in Settings, listed first. */
  preferred?: string | null;
  /** False for plain links everywhere (tests). */
  affiliate?: boolean;
  /** The language of Armarius's own window ("fr", "pt-BR"…), which says who the reader is. */
  interfaceLanguage?: string | null;
}

/** The French stores, which sell in euros to readers in France. */
const FRENCH_STORES: StoreId[] = ["fnac", "cultura", "leslibraires"];

/**
 * A reader a French store serves: Armarius's window in French, or a French store
 * chosen in Settings. Nothing else is known of the reader (no account, no
 * location), and both are the reader's own choices. A reader of English with an
 * English window and no French store chosen is not shown a store in euros.
 */
export function servedByFrenchStores(options: BuyOptions): boolean {
  const ui = options.interfaceLanguage?.split("-")[0];
  return ui === "fr" || FRENCH_STORES.includes(options.preferred as StoreId);
}

export function buyPlan(book: BookToBuy, options: BuyOptions = {}): BuyPlan {
  const language = book.language;
  const plan = sourcesFor(language);
  const policy = publisherPolicy(book.publisher);
  const author = book.authors[0] ?? "";
  // Title and author, not the ISBN: the ISBN we know is often a print edition's,
  // which ebook stores do not find. Leslibraires.fr is the exception: its search
  // opens the book's own page from the ISBN.
  const query = `${book.title} ${author}`.trim();
  const q = encodeURIComponent(query);
  const isbnOrQuery = encodeURIComponent(book.isbn || query);
  const drm: Drm = policy?.drm ?? "unknown";
  const links: StoreLink[] = [];
  const add = (id: StoreId, url: string, delivery: Delivery, linkDrm: Drm = drm) => {
    const paid = options.affiliate === false ? null : affiliateUrl(id, url);
    links.push({ id, name: STORE_NAMES[id], url: paid ?? url, delivery, drm: linkDrm, affiliate: paid !== null });
  };
  // Bookshop.org reads its ebooks in its own app; only DRM-free titles download as a file.
  const bookshopDelivery: Delivery = policy ? "file" : "app";
  const english = !language || language === "en";

  add("kobo", `https://www.kobo.com/${(language && KOBO_PATH[language]) || "us/en"}/search?query=${q}`, "file");
  // Fnac and Cultura sell ebooks in English too, in euros: offered for an English
  // book to the readers they serve. Leslibraires.fr stays with French books.
  if (language === "fr" || (language === "en" && servedByFrenchStores(options))) {
    // For an English book, Fnac's "Livres en VO" section: the books not in French, so not their French translation.
    const fnacSection = language === "en" ? "SCat=Livres+en+VO!1&" : "";
    add("fnac", `https://www.fnac.com/SearchResult/ResultList.aspx?${fnacSection}Search=${q}`, "file");
    // Cultura's search mixes print and ebooks; its "Ebook" category keeps the ebooks.
    add("cultura", `https://www.cultura.com/search/results.html?search_query=${q}&category_id=17076&category_id_label=Ebook`, "file");
  }
  if (language === "fr") add("leslibraires", `https://www.leslibraires.fr/recherche/?q=${isbnOrQuery}`, "file");
  if (language === "de") {
    add("thalia", `https://www.thalia.de/suche?sq=${q}`, "file");
    add("buecher", buecherSearch(query), "file");
  }
  if (language === "es") add("casadellibro", `https://www.casadellibro.com/?query=${q}`, "file");
  if (language === "it") {
    add("ibs", `https://www.ibs.it/algolia-search?ts=as&query=${q}`, "file");
    add("feltrinelli", `https://www.lafeltrinelli.it/algolia-search?ts=as&query=${q}`, "file");
  }
  add("google", `https://play.google.com/store/search?q=${q}&c=books${language ? `&hl=${language}` : ""}`, "file");
  // Since 2026, Kindle lets DRM-free titles be downloaded as EPUB; the others stay in the Kindle app.
  add("amazon", `https://www.${plan.amazonMarketplace}/s?k=${q}&i=digital-text`, policy ? "file" : "app");
  if (english) {
    add("bookshop", `https://bookshop.org/search?keywords=${q}`, bookshopDelivery);
    add("bookshopUk", `https://uk.bookshop.org/search?keywords=${q}`, bookshopDelivery);
    add("ebooks", `https://www.ebooks.com/searchapp/searchresults.net?term=${q}`, "file");
  }
  // Apple Books has no web search: its link comes from its search API (appleLink), with the price.

  return { links: sortLinks(links, options.preferred), policy, appleStorefronts: plan.appleStorefronts };
}

/** Preferred store first (the user's own choice), then the links that pay Armarius, then the stores that deliver a file. */
export function sortLinks(links: StoreLink[], preferred?: string | null): StoreLink[] {
  const rank = (l: StoreLink) => (l.id === preferred ? 0 : 4) + (l.affiliate ? 0 : 2) + (l.delivery === "file" ? 0 : 1);
  return [...links].sort((a, b) => rank(a) - rank(b));
}

/** The Apple Books entry, built from the offer its search API returned. Apple never hands out the file. */
export function appleLink(offer: { url: string; formattedPrice?: string | null }, storefront: string, plan: Pick<BuyPlan, "policy" | "appleStorefronts">): StoreLink {
  // The country is said where two stores are asked: an Apple account buys in its own alone.
  const name = plan.appleStorefronts.length > 1 ? `${STORE_NAMES.apple} (${storefront.toUpperCase()})` : STORE_NAMES.apple;
  return { id: "apple", name, url: offer.url, delivery: "app", drm: plan.policy?.drm ?? "unknown", affiliate: false, price: offer.formattedPrice };
}
