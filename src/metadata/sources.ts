// Registry of metadata sources, by language. Detecting a book's language selects
// the national and community sources to ask first, then the universal ones.
//
// "status" records what we know today:
//   active   used by the current engine (the Python reference scripts)
//   planned  open access confirmed, not wired in yet
//   verify   exists, but access terms or API details still need checking
//   partner  needs an account with conditions (sales volume, contract)
//   closed   no usable public access; listed so nobody spends time on it

export type Field = "identity" | "series" | "date" | "summary" | "cover" | "tags" | "isbn";

export type Access = "open" | "key" | "partner" | "closed";

export type Status = "active" | "planned" | "verify" | "partner" | "closed";

export interface Source {
  id: string;
  name: string;
  url: string;
  /** ISO 639-1 codes the source is strong for; "*" for all languages. */
  languages: string[];
  provides: Field[];
  access: Access;
  status: Status;
  /** Genres where the source shines (science fiction, comics…), when narrower than everything. */
  genres?: string[];
  note?: string;
}

export const SOURCES: Source[] = [
  // ---- Universal ----
  {
    id: "wikidata",
    name: "Wikidata",
    url: "https://www.wikidata.org",
    languages: ["*"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "Series membership (P179) and position (P1545) in every language; free SPARQL endpoint.",
  },
  {
    id: "wikipedia",
    name: "Wikipedia",
    url: "https://www.wikipedia.org",
    languages: ["*"],
    provides: ["identity", "series", "date", "summary"],
    access: "open",
    status: "active",
    note: "Asked in the book's language edition first.",
  },
  {
    id: "google-books",
    name: "Google Books",
    url: "https://books.google.com",
    languages: ["*"],
    provides: ["identity", "date", "summary", "cover", "isbn", "tags"],
    access: "key",
    status: "active",
    note: "Works without a key within a small shared quota; a free personal key is recommended.",
  },
  {
    id: "open-library",
    name: "Open Library",
    url: "https://openlibrary.org",
    languages: ["*"],
    provides: ["identity", "date", "cover", "isbn"],
    access: "open",
    status: "active",
  },
  {
    id: "apple-books",
    name: "Apple Books",
    url: "https://books.apple.com",
    languages: ["*"],
    provides: ["identity", "summary", "cover", "isbn", "tags"],
    access: "open",
    status: "active",
    note: "Search API with one storefront per country (~20 requests per minute). No Apple Books store in mainland China.",
  },
  {
    id: "amazon",
    name: "Amazon",
    url: "https://www.amazon.com",
    languages: ["*"],
    provides: ["identity", "summary", "cover", "isbn"],
    access: "partner",
    status: "partner",
    note: "Only through the official Creators API (PA-API 5 was retired in May 2026): an Associates account with at least 10 qualifying sales in the last 30 days. Never scraped.",
  },
  {
    id: "hardcover",
    name: "Hardcover",
    url: "https://hardcover.app",
    languages: ["en"],
    provides: ["identity", "series", "date", "summary", "cover", "tags"],
    access: "key",
    status: "active",
    note: "Personal token; strong on English-language series.",
  },
  {
    id: "isfdb",
    name: "ISFDB",
    url: "https://www.isfdb.org",
    languages: ["*"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "active",
    genres: ["science fiction", "fantasy", "horror"],
    note: "Includes translations; a weekly database dump allows an offline index.",
  },
  {
    id: "mangaupdates",
    name: "MangaUpdates",
    url: "https://www.mangaupdates.com",
    languages: ["ja", "ko", "zh"],
    provides: ["identity", "series", "date", "tags"],
    access: "open",
    status: "verify",
    genres: ["manga", "manhwa", "manhua"],
  },
  {
    id: "anilist",
    name: "AniList",
    url: "https://anilist.co",
    languages: ["ja", "ko", "zh"],
    provides: ["identity", "series", "summary", "cover", "tags"],
    access: "open",
    status: "verify",
    genres: ["manga", "light novels"],
  },

  // ---- French ----
  {
    id: "bnf",
    name: "Bibliothèque nationale de France",
    url: "https://catalogue.bnf.fr",
    languages: ["fr"],
    provides: ["identity", "series", "date", "isbn", "summary"],
    access: "open",
    status: "active",
    note: "SRU API, free and without authentication. Asked for every book in French.",
  },
  {
    id: "babelio",
    name: "Babelio",
    url: "https://www.babelio.com",
    languages: ["fr"],
    provides: ["identity", "series", "summary", "tags"],
    access: "closed",
    status: "closed",
    note: "No public API.",
  },
  // ---- German ----
  {
    id: "dnb",
    name: "Deutsche Nationalbibliothek",
    url: "https://www.dnb.de",
    languages: ["de"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "verify",
    note: "SRU interface; access terms to confirm.",
  },
  // ---- Spanish ----
  {
    id: "bne",
    name: "Biblioteca Nacional de España",
    url: "https://datos.bne.es",
    languages: ["es"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "verify",
  },
  // ---- Italian ----
  {
    id: "sbn",
    name: "OPAC SBN (ICCU)",
    url: "https://opac.sbn.it",
    languages: ["it"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "verify",
  },
  // ---- Portuguese ----
  {
    id: "fbn",
    name: "Fundação Biblioteca Nacional (Brasil)",
    url: "https://www.bn.gov.br",
    languages: ["pt"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "verify",
  },
  // ---- Russian and Ukrainian ----
  {
    id: "fantlab",
    name: "FantLab",
    url: "https://fantlab.ru",
    languages: ["ru", "uk"],
    provides: ["identity", "series", "date", "summary", "cover"],
    access: "open",
    status: "verify",
    genres: ["science fiction", "fantasy"],
    note: "The Russian-language counterpart of ISFDB; an API exists but is not documented.",
  },
  {
    id: "rsl",
    name: "Russian State Library",
    url: "https://search.rsl.ru",
    languages: ["ru"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "verify",
  },
  // ---- Polish ----
  {
    id: "bn-pl",
    name: "Biblioteka Narodowa",
    url: "https://data.bn.org.pl",
    languages: ["pl"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "verify",
  },
  // ---- Dutch ----
  {
    id: "kb",
    name: "KB, Koninklijke Bibliotheek",
    url: "https://www.kb.nl",
    languages: ["nl"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "verify",
  },
  // ---- Turkish ----
  {
    id: "mk-tr",
    name: "Millî Kütüphane",
    url: "https://www.mkutup.gov.tr",
    languages: ["tr"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "verify",
  },
  // ---- Japanese ----
  {
    id: "ndl",
    name: "NDL Search (National Diet Library)",
    url: "https://ndlsearch.ndl.go.jp",
    languages: ["ja"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "SRU and OpenSearch; continuous or commercial use may need an application form.",
  },
  {
    id: "rakuten-books",
    name: "Rakuten Books",
    url: "https://books.rakuten.co.jp",
    languages: ["ja"],
    provides: ["identity", "summary", "cover", "isbn"],
    access: "key",
    status: "verify",
  },
  // ---- Korean ----
  {
    id: "nl-korea",
    name: "National Library of Korea",
    url: "https://www.nl.go.kr",
    languages: ["ko"],
    provides: ["identity", "date", "isbn"],
    access: "key",
    status: "verify",
  },
  {
    id: "aladin",
    name: "Aladin",
    url: "https://www.aladin.co.kr",
    languages: ["ko"],
    provides: ["identity", "summary", "cover", "isbn"],
    access: "key",
    status: "verify",
  },
  // ---- Chinese ----
  {
    id: "douban",
    name: "Douban",
    url: "https://book.douban.com",
    languages: ["zh"],
    provides: ["identity", "series", "summary", "cover", "tags"],
    access: "closed",
    status: "closed",
    note: "Public API closed to new users for years; only scraping remains, which we do not do.",
  },
  {
    id: "ncl-tw",
    name: "National Central Library (Taiwan)",
    url: "https://isbn.ncl.edu.tw",
    languages: ["zh"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "verify",
    note: "Traditional Chinese editions.",
  },
  // ---- Hebrew ----
  {
    id: "nli",
    name: "National Library of Israel",
    url: "https://www.nli.org.il",
    languages: ["he"],
    provides: ["identity", "date", "isbn"],
    access: "key",
    status: "verify",
  },
];

/** Apple Books storefront (country) to ask first for a book in this language. */
const APPLE_STOREFRONT: Record<string, string> = {
  en: "us",
  fr: "fr",
  de: "de",
  es: "es",
  it: "it",
  pt: "br",
  ru: "ru",
  uk: "ua",
  pl: "pl",
  nl: "nl",
  tr: "tr",
  ja: "jp",
  ko: "kr",
  zh: "tw",
  ar: "ae",
  he: "il",
};

/** Amazon marketplace to ask first for a book in this language. */
const AMAZON_MARKETPLACE: Record<string, string> = {
  en: "amazon.com",
  fr: "amazon.fr",
  de: "amazon.de",
  es: "amazon.es",
  it: "amazon.it",
  pt: "amazon.com.br",
  pl: "amazon.pl",
  nl: "amazon.nl",
  tr: "amazon.com.tr",
  ja: "amazon.co.jp",
  ar: "amazon.ae",
};

const STATUS_ORDER: Status[] = ["active", "planned", "verify", "partner", "closed"];

function byStatus(a: Source, b: Source) {
  return STATUS_ORDER.indexOf(a.status) - STATUS_ORDER.indexOf(b.status);
}

export interface SourcePlan {
  language: string | null;
  /** Sources specific to the language (national library, community database). */
  national: Source[];
  /** Sources that work for every language. */
  universal: Source[];
  appleStorefront: string;
  amazonMarketplace: string;
}

/** The sources to ask for a book in this language, most useful first. Closed sources are left out. */
export function sourcesFor(language: string | null): SourcePlan {
  const usable = SOURCES.filter((s) => s.status !== "closed");
  const national = language
    ? usable.filter((s) => !s.languages.includes("*") && s.languages.includes(language)).sort(byStatus)
    : [];
  const universal = usable.filter((s) => s.languages.includes("*")).sort(byStatus);
  return {
    language,
    national,
    universal,
    appleStorefront: (language && APPLE_STOREFRONT[language]) || "us",
    amazonMarketplace: (language && AMAZON_MARKETPLACE[language]) || "amazon.com",
  };
}
