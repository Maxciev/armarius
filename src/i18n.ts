import i18n, { type BackendModule, type ResourceKey } from "i18next";
import { initReactI18next } from "react-i18next";
import { SUPPORTED, matchLanguage } from "./languages";
import { macWords, onMac } from "./mac";
import { binWords } from "./systemWords";
// English is in the window's own file: the words of every language that lacks one, and the
// first language of most windows
import en from "./locales/en.json";

export { LANGUAGES } from "./languages";

// The sixteen other languages, each a file of its own, read when it is shown: the one chosen at
// the start (before the window is drawn, see `main.tsx`), any other when it is chosen. A language
// changes once its words are there: nothing shows a key in their place meanwhile.
const others = import.meta.glob<{ default: ResourceKey }>(["./locales/*.json", "!./locales/en.json"]);

/** The words of a language as this system says them: ⌘ and not Ctrl on a Mac, and its bin's name (`systemWords.ts`). */
const wordsHere = <T>(words: T, language: string): T => binWords(onMac() ? macWords(words) : words, en, language);

const languageFiles: BackendModule = {
  type: "backend",
  init() {},
  read(language, _namespace, done) {
    const file = others[`./locales/${language}.json`];
    // (a language with no file of its own has its words from English)
    if (!file) return done(null, {});
    file().then(
      (words) => done(null, wordsHere(words.default, language)),
      (error: unknown) => done(error instanceof Error ? error.message : String(error), null),
    );
  },
};

const STORAGE_KEY = "armarius.language";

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

/** Done once the words of the language shown are there (at once in English). */
export const languageReady = i18n
  .use(languageFiles)
  .use(initReactI18next)
  .init({
    resources: { en: { translation: wordsHere(en, "en") } },
    // English is given above, the others are read by `languageFiles`
    partialBundledLanguages: true,
    // ("pt-BR" is one file: there is no "pt" to read)
    load: "currentOnly",
    lng: initialLanguage(),
    fallbackLng: "en",
    interpolation: { escapeValue: false },
  })
  .then(
    () => undefined,
    // (a language that could not be read: its words come from English)
    () => undefined,
  );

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
