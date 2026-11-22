import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { SUPPORTED, matchLanguage } from "./languages";

export { LANGUAGES } from "./languages";

const files = import.meta.glob<{ default: Record<string, unknown> }>("./locales/*.json", { eager: true });
const resources = Object.fromEntries(
  Object.entries(files).map(([path, mod]) => [path.replace(/^.*\/(.+)\.json$/, "$1"), { translation: mod.default }]),
);

const STORAGE_KEY = "librarian.language";

function initialLanguage(): string {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved && SUPPORTED.includes(saved)) return saved;
  } catch {
    // Storage unavailable: fall back to the system language.
  }
  for (const tag of navigator.languages ?? [navigator.language]) {
    const found = matchLanguage(tag);
    if (found) return found;
  }
  return "en";
}

function applyDocumentLanguage(lng: string) {
  document.documentElement.lang = lng;
  document.documentElement.dir = i18n.dir(lng);
}

i18n.use(initReactI18next).init({
  resources,
  lng: initialLanguage(),
  fallbackLng: "en",
  interpolation: { escapeValue: false },
});

applyDocumentLanguage(i18n.language);

i18n.on("languageChanged", (lng) => {
  applyDocumentLanguage(lng);
  try {
    localStorage.setItem(STORAGE_KEY, lng);
  } catch {
    // Not critical: the choice simply won't be remembered.
  }
});

export default i18n;
