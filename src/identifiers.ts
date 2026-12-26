/**
 * Identifiers as their owners name them ("ISBN", "Goodreads"), not as the card keys them
 * ("isbn: 978…"). A kind not listed is shown with its first letter raised.
 */
const IDENTIFIER_NAMES: Record<string, string> = {
  isbn: "ISBN",
  isbn10: "ISBN-10",
  isbn13: "ISBN-13",
  issn: "ISSN",
  asin: "ASIN",
  mobi_asin: "ASIN",
  amazon: "Amazon",
  goodreads: "Goodreads",
  google: "Google Books",
  openlibrary: "Open Library",
  olid: "Open Library",
  oclc: "OCLC",
  lccn: "LCCN",
  doi: "DOI",
  bnf: "BnF",
  ark: "BnF (ARK)",
  isfdb: "ISFDB",
  babelio: "Babelio",
  noosfere: "nooSFere",
  wikidata: "Wikidata",
  uri: "URI",
  url: "URL",
};

/** An identifier's kind, named. */
export function identifierName(kind: string): string {
  const known = IDENTIFIER_NAMES[kind.toLowerCase()];
  return known ?? (kind ? kind[0].toUpperCase() + kind.slice(1) : kind);
}
