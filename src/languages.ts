/** Interface languages, each shown in its own name. English is the reference. */
export const LANGUAGES = [
  { code: "en", name: "English" },
  { code: "zh-Hans", name: "简体中文" },
  { code: "zh-Hant", name: "繁體中文" },
  { code: "es", name: "Español" },
  { code: "fr", name: "Français" },
  { code: "de", name: "Deutsch" },
  { code: "it", name: "Italiano" },
  { code: "pt-BR", name: "Português (Brasil)" },
  { code: "ru", name: "Русский" },
  { code: "uk", name: "Українська" },
  { code: "pl", name: "Polski" },
  { code: "nl", name: "Nederlands" },
  { code: "tr", name: "Türkçe" },
  { code: "ja", name: "日本語" },
  { code: "ko", name: "한국어" },
  { code: "ar", name: "العربية" },
  { code: "he", name: "עברית" },
] as const;

export type LanguageCode = (typeof LANGUAGES)[number]["code"];

export const SUPPORTED: readonly string[] = LANGUAGES.map((l) => l.code);

/** Maps a system language tag (zh-TW, pt-PT, fr-BE…) to a supported interface language. */
export function matchLanguage(tag: string): string | null {
  const lower = tag.toLowerCase();
  if (lower.startsWith("zh")) {
    return /-(hant|tw|hk|mo)\b/.test(lower) ? "zh-Hant" : "zh-Hans";
  }
  const base = lower.split("-")[0];
  if (base === "pt") return "pt-BR";
  if (base === "iw") return "he"; // former code for Hebrew
  return SUPPORTED.includes(base) ? base : null;
}
