// Book language detection. The language of a book decides which metadata
// sources are asked first (a French novel → BnF, a Japanese one → NDL…).

/** ISO 639-2 (bibliographic and terminology) and 639-3 codes, as calibre stores them → ISO 639-1. */
const ISO_639_2: Record<string, string> = {
  eng: "en",
  fra: "fr",
  fre: "fr",
  deu: "de",
  ger: "de",
  spa: "es",
  ita: "it",
  por: "pt",
  rus: "ru",
  ukr: "uk",
  pol: "pl",
  nld: "nl",
  dut: "nl",
  tur: "tr",
  zho: "zh",
  chi: "zh",
  cmn: "zh",
  jpn: "ja",
  kor: "ko",
  ara: "ar",
  heb: "he",
  ell: "el",
  gre: "el",
  ces: "cs",
  cze: "cs",
  swe: "sv",
  dan: "da",
  nor: "no",
  nob: "no",
  fin: "fi",
  hun: "hu",
  ron: "ro",
  rum: "ro",
  cat: "ca",
  fas: "fa",
  per: "fa",
  hin: "hi",
  vie: "vi",
  ind: "id",
  tha: "th",
  bul: "bg",
  srp: "sr",
  hrv: "hr",
  lat: "la",
};

/** Normalizes a language code from calibre, a file or a source to ISO 639-1 ("fre" → "fr"). */
export function normalizeLanguage(code: string | null | undefined): string | null {
  if (!code) return null;
  const lower = code.trim().toLowerCase().replace("_", "-");
  if (!lower || lower === "und" || lower === "mul" || lower === "zxx") return null;
  const base = lower.split("-")[0];
  if (base.length === 2) return base === "iw" ? "he" : base;
  return ISO_639_2[base] ?? null;
}

export type DetectionSource = "calibre" | "script" | "unknown";

export interface LanguageGuess {
  /** ISO 639-1 code, or null when nothing reliable was found. */
  language: string | null;
  source: DetectionSource;
  /** "high" when the language is stated, "medium" when inferred from the writing system. */
  confidence: "high" | "medium" | "none";
}

/**
 * Infers a language from the writing system of a text (a title, for instance).
 * Latin-script languages cannot be told apart this way: the engine will use
 * the book's own text for those.
 */
export function languageFromScript(text: string): string | null {
  if (/[\p{Script=Hiragana}\p{Script=Katakana}]/u.test(text)) return "ja";
  if (/\p{Script=Hangul}/u.test(text)) return "ko";
  if (/\p{Script=Han}/u.test(text)) return "zh";
  if (/\p{Script=Hebrew}/u.test(text)) return "he";
  if (/\p{Script=Arabic}/u.test(text)) return "ar";
  if (/\p{Script=Greek}/u.test(text)) return "el";
  if (/\p{Script=Thai}/u.test(text)) return "th";
  if (/\p{Script=Cyrillic}/u.test(text)) return /[іїєґІЇЄҐ]/.test(text) ? "uk" : "ru";
  return null;
}

export function detectBookLanguage(book: { languages: string[]; title: string }): LanguageGuess {
  for (const code of book.languages) {
    const language = normalizeLanguage(code);
    if (language) return { language, source: "calibre", confidence: "high" };
  }
  const fromScript = languageFromScript(book.title);
  if (fromScript) return { language: fromScript, source: "script", confidence: "medium" };
  return { language: null, source: "unknown", confidence: "none" };
}
