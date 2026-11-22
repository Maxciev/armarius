import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en.json";
import fr from "./locales/fr.json";
import es from "./locales/es.json";
import de from "./locales/de.json";
import it from "./locales/it.json";
import ru from "./locales/ru.json";
import zhHans from "./locales/zh-Hans.json";

/** Interface languages, each shown in its own name. English is the reference. */
export const LANGUAGES = [
  { code: "en", name: "English" },
  { code: "zh-Hans", name: "简体中文" },
  { code: "es", name: "Español" },
  { code: "fr", name: "Français" },
  { code: "de", name: "Deutsch" },
  { code: "it", name: "Italiano" },
  { code: "ru", name: "Русский" },
] as const;

const STORAGE_KEY = "librarian.language";
const SUPPORTED: readonly string[] = LANGUAGES.map((l) => l.code);

/** Maps a system language tag (zh-CN, fr-BE…) to a supported interface language. */
function match(tag: string): string | null {
  const lower = tag.toLowerCase();
  if (lower.startsWith("zh")) return "zh-Hans";
  const base = lower.split("-")[0];
  return SUPPORTED.includes(base) ? base : null;
}

function initialLanguage(): string {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved && SUPPORTED.includes(saved)) return saved;
  } catch {
    // Storage unavailable: fall back to the system language.
  }
  for (const tag of navigator.languages ?? [navigator.language]) {
    const found = match(tag);
    if (found) return found;
  }
  return "en";
}

i18n.use(initReactI18next).init({
  resources: {
    en: { translation: en },
    fr: { translation: fr },
    es: { translation: es },
    de: { translation: de },
    it: { translation: it },
    ru: { translation: ru },
    "zh-Hans": { translation: zhHans },
  },
  lng: initialLanguage(),
  fallbackLng: "en",
  interpolation: { escapeValue: false },
});

document.documentElement.lang = i18n.language;

i18n.on("languageChanged", (lng) => {
  document.documentElement.lang = lng;
  try {
    localStorage.setItem(STORAGE_KEY, lng);
  } catch {
    // Not critical: the choice simply won't be remembered.
  }
});

export default i18n;
