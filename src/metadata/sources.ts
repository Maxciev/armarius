// Registry of metadata sources, by language. Detecting a book's language selects
// the national and community sources to ask first, then the universal ones.
//
// "status" records what we know today:
//   active   used by the current engine
//   planned  open access confirmed, not wired in yet
//   verify   its door answers or is documented, but its terms or its answers still need checking
//   partner  needs an account with conditions (sales volume, contract)
//   closed   no door for programs, or a key Armarius has no place for; listed so nobody spends time on it
//
// Each national source was tried on 2026-12-30: docs/CATALOGUES.md says how, and what it answered.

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
    provides: ["identity", "date", "tags"],
    access: "open",
    status: "planned",
    genres: ["manga", "manhwa", "manhua"],
    note: "JSON API without a key, about two searches a second, with a link and a contact. Whole works, not their volumes.",
  },
  {
    id: "anilist",
    name: "AniList",
    url: "https://anilist.co",
    languages: ["ja", "ko", "zh"],
    provides: ["identity", "summary", "cover", "tags"],
    access: "open",
    status: "verify",
    genres: ["manga", "light novels"],
    note: "GraphQL without a key, 30 requests a minute; whole works, not their volumes. Its terms allow non-commercial use: to ask, Armarius earning on some store links.",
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
    status: "active",
    note: "SRU (services.dnb.de/sru/dnb, MARC 21), without an account, CC0. Asked for every book in German.",
  },
  {
    id: "swisscovery",
    name: "swisscovery (SLSP)",
    url: "https://swisscovery.slsp.ch",
    languages: ["de"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "SRU of the Swiss libraries, no account, free use. Knows series the DNB leaves out.",
  },
  // ---- Spanish ----
  {
    id: "bne",
    name: "Biblioteca Nacional de España",
    url: "https://catalogo.bne.es",
    languages: ["es"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "active",
    note: "SRU of the catalogue (MARC 21), no account, one question every ten seconds. Gives the series, the number and the original title, not on every edition. Its pages refuse programs.",
  },
  // ---- Italian ----
  {
    id: "sbn",
    name: "OPAC SBN (ICCU)",
    url: "https://opac.sbn.it",
    languages: ["it"],
    provides: ["identity", "series", "date", "isbn", "summary"],
    access: "open",
    status: "active",
    note: "Z39.50 (opac.sbn.it:3950), without an account; not encrypted, the protocol having no other way. Asked for every book in Italian. Its newer REST API needs an account for each program.",
  },
  // ---- Portuguese ----
  {
    id: "fbn",
    name: "Fundação Biblioteca Nacional (Brasil)",
    url: "https://www.bn.gov.br",
    languages: ["pt"],
    provides: ["identity", "date", "isbn"],
    access: "closed",
    status: "closed",
    note: "No door for programs found. BrasilAPI answers by ISBN, without series nor original title, and its terms refuse going through many books.",
  },
  {
    id: "porbase",
    name: "PORBASE (Biblioteca Nacional de Portugal)",
    url: "https://www.porbase.org",
    languages: ["pt"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "One record by ISBN (urn.porbase.org, UNIMARC), no account, CC0; up to 8 s. The original title is in a note, the series rarely.",
  },
  // ---- Russian and Ukrainian ----
  {
    id: "fantlab",
    name: "FantLab",
    url: "https://fantlab.ru",
    languages: ["ru", "uk"],
    provides: ["identity", "series", "date", "summary", "cover"],
    access: "open",
    status: "planned",
    genres: ["science fiction", "fantasy"],
    note: "JSON API without a key (api.fantlab.ru, documented on GitHub). Series and original title, no number; its rules want a link to the site.",
  },
  {
    id: "rsl",
    name: "Russian State Library",
    url: "https://search.rsl.ru",
    languages: ["ru"],
    provides: ["identity", "date", "isbn"],
    access: "closed",
    status: "closed",
    note: "No door for programs, and its robots.txt closes the search to them.",
  },
  // ---- Polish ----
  {
    id: "bn-pl",
    name: "Biblioteka Narodowa",
    url: "https://data.bn.org.pl",
    languages: ["pl"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "REST API (data.bn.org.pl/api, JSON or MARC), no account, CC0. Gives the series, the number and the original title.",
  },
  // ---- Dutch ----
  {
    id: "kb",
    name: "KB, Koninklijke Bibliotheek",
    url: "https://data.bibliotheken.nl",
    languages: ["nl"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "SPARQL (data.bibliotheken.nl/sparql), no account, CC0. Gives the original title and the series, not the number.",
  },
  // ---- Turkish ----
  {
    id: "mk-tr",
    name: "Millî Kütüphane",
    url: "https://www.mkutup.gov.tr",
    languages: ["tr"],
    provides: ["identity", "date", "isbn"],
    access: "closed",
    status: "closed",
    note: "No door for programs found, and the site did not answer.",
  },
  // ---- Japanese ----
  {
    id: "ndl",
    name: "NDL Search (National Diet Library)",
    url: "https://ndlsearch.ndl.go.jp",
    languages: ["ja"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "verify",
    note: "SRU and OpenSearch, documented; answered 503 to every request of 2026-12-30. An application is wanted when a program earns money or asks all the time.",
  },
  {
    id: "openbd",
    name: "openBD",
    url: "https://openbd.jp",
    languages: ["ja"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "JSON by ISBN, without a key. Its series is the publisher's imprint: the volume is in the title.",
  },
  {
    id: "madb",
    name: "Media Arts Database",
    url: "https://mediaarts-db.artmuseums.go.jp",
    languages: ["ja"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    genres: ["manga"],
    note: "No live door: a file of volumes each month on GitHub, with the series and the number, free to use again.",
  },
  {
    id: "ranobedb",
    name: "RanobeDB",
    url: "https://ranobedb.org",
    languages: ["ja"],
    provides: ["identity", "series", "date", "summary", "cover", "isbn"],
    access: "open",
    status: "verify",
    genres: ["light novels"],
    note: "JSON API without a key, 60 requests a minute; series in order and original title. Its terms allow non-commercial use: to ask.",
  },
  {
    id: "rakuten-books",
    name: "Rakuten Books",
    url: "https://books.rakuten.co.jp",
    languages: ["ja"],
    provides: ["identity", "summary", "cover", "isbn"],
    access: "key",
    status: "closed",
    note: "Needs a key of its own, which Armarius has no place for.",
  },
  // ---- Korean ----
  {
    id: "nl-korea",
    name: "National Library of Korea",
    url: "https://lod.nl.go.kr",
    languages: ["ko"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "SPARQL (lod.nl.go.kr/sparql) without a key; the original title, the volume beside the ISBN. No licence is shown there. Its ISBN API needs a key.",
  },
  {
    id: "aladin",
    name: "Aladin",
    url: "https://www.aladin.co.kr",
    languages: ["ko"],
    provides: ["identity", "summary", "cover", "isbn"],
    access: "key",
    status: "closed",
    note: "Needs a key of its own, which Armarius has no place for.",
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
    url: "https://data.gov.tw/dataset/7502",
    languages: ["zh"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "No live door: lists of new books as files, open data. Traditional Chinese editions, recent ones; its series are mostly publishers' collections.",
  },
  {
    id: "bangumi",
    name: "Bangumi",
    url: "https://bgm.tv",
    languages: ["zh", "ja"],
    provides: ["identity", "series", "date", "summary", "cover", "isbn"],
    access: "open",
    status: "verify",
    genres: ["novels", "light novels", "manga"],
    note: "JSON API without a key (api.bgm.tv); series without a number, original title. The licence of its data is not said.",
  },
  // ---- Hebrew ----
  {
    id: "nli",
    name: "National Library of Israel",
    url: "https://www.nli.org.il",
    languages: ["he"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "verify",
    note: "SRU (nli.alma.exlibrisgroup.com) answers without a key, with the series, the number and the original title; no page of theirs offers it: to ask first.",
  },
  // ---- Arabic ----
  {
    id: "sudoc",
    name: "Sudoc (ABES)",
    url: "https://www.sudoc.abes.fr",
    languages: ["ar"],
    provides: ["identity", "date", "isbn"],
    access: "open",
    status: "verify",
    note: "SRU (UNIMARC), no account; titles in Arabic script. No series nor original title seen, its licence to confirm.",
  },
  // ---- English ----
  {
    id: "loc",
    name: "Library of Congress",
    url: "https://catalog.loc.gov",
    languages: ["en"],
    provides: ["identity", "series", "date", "isbn"],
    access: "open",
    status: "planned",
    note: "SRU (lx2.loc.gov:210), no account, not encrypted; 30 requests a minute at most, then three days shut out.",
  },
];

/**
 * Apple Books storefront (country) to ask first for a book in this language. Those of Russia,
 * Ukraine, Turkey, Korea, Taiwan, the Emirates and Israel have next to nothing in it
 * (docs/CATALOGUES.md): the American one is asked after it, always.
 */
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
  /** The store of the language, then the American one, where it is another. */
  appleStorefronts: string[];
  amazonMarketplace: string;
}

/** The sources to ask for a book in this language, most useful first. Closed sources are left out. */
export function sourcesFor(language: string | null): SourcePlan {
  const usable = SOURCES.filter((s) => s.status !== "closed");
  const national = language ? usable.filter((s) => !s.languages.includes("*") && s.languages.includes(language)).sort(byStatus) : [];
  const universal = usable.filter((s) => s.languages.includes("*")).sort(byStatus);
  return {
    language,
    national,
    universal,
    appleStorefronts: [...new Set([(language && APPLE_STOREFRONT[language]) || "us", "us"])],
    amazonMarketplace: (language && AMAZON_MARKETPLACE[language]) || "amazon.com",
  };
}
