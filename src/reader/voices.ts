// The voices of the computer, for the reading aloud: those that speak on the computer itself, in
// the language of the book. One that sends the text to a server (Edge has some) is not offered:
// what is read stays here.

import { bookLanguageKeys, NO_LANGUAGE } from "../library";
import type { Book } from "../types";

/** What the tool "Read aloud" keeps in `Reader.kept`: the voices, once they were asked. */
export const VOICES = "voices";
/** Its strip is open. */
export const ALOUD = "aloud";

/** The two or three letters of a language: "fr" for "fr-FR" and "fr_FR". Norwegian is one, however it is written. */
const main = (lang: string) => {
  const code = lang.toLowerCase().split(/[-_]/)[0];
  return code === "nb" || code === "nn" ? "no" : code;
};

/** The system's voices that speak here. None where the web view has no speech. */
function voices(): SpeechSynthesisVoice[] {
  if (typeof speechSynthesis === "undefined" || typeof SpeechSynthesisUtterance === "undefined") return [];
  return speechSynthesis.getVoices().filter((voice) => voice.localService);
}

/** Tells the voices each time they are known to have changed: a system names them a moment after it is asked. */
export function hearVoices(tell: (voices: SpeechSynthesisVoice[]) => void): () => void {
  let told: string | null = null;
  const look = () => {
    const found = voices();
    const names = found.map((voice) => voice.voiceURI).join("\n");
    if (names !== told) tell(found);
    told = names;
  };
  // (an engine may not say that they came: asked again, twice)
  const timers = [0, 500, 3000].map((after) => window.setTimeout(look, after));
  const synthesis: Partial<EventTarget> | undefined = typeof speechSynthesis === "undefined" ? undefined : speechSynthesis;
  synthesis?.addEventListener?.("voiceschanged", look);
  return () => {
    timers.forEach((timer) => window.clearTimeout(timer));
    synthesis?.removeEventListener?.("voiceschanged", look);
  };
}

/** The voices that speak a language of the book; every voice when its card says none. */
export function voicesFor(book: Book, all: unknown): SpeechSynthesisVoice[] {
  if (!Array.isArray(all)) return [];
  const spoken = all as SpeechSynthesisVoice[];
  const languages = bookLanguageKeys(book).filter((key) => key !== NO_LANGUAGE);
  return languages.length ? spoken.filter((voice) => languages.some((language) => main(language) === main(voice.lang))) : spoken;
}

/** The name a voice is kept under: the last chosen for its language. */
export const languageOf = (voice: SpeechSynthesisVoice) => main(voice.lang);

/** The voice to read with: the one chosen for the language, the system's own, or the first. */
export function voiceAmong(offered: SpeechSynthesisVoice[], chosen: Record<string, string> = {}): SpeechSynthesisVoice | null {
  return offered.find((voice) => chosen[languageOf(voice)] === voice.voiceURI) ?? offered.find((voice) => voice.default) ?? offered[0] ?? null;
}

/** "Microsoft Hortense - French (France)" is "Hortense"; its country follows when the voices offered are of several. */
export function voiceName(voice: SpeechSynthesisVoice, offered: SpeechSynthesisVoice[], shown: string): string {
  const name = voice.name.replace(/^Microsoft /, "").replace(/ - .*$/, "");
  const region = voice.lang.split(/[-_]/)[1];
  if (!region || new Set(offered.map(({ lang }) => lang)).size < 2) return name;
  try {
    return `${name} (${new Intl.DisplayNames(shown, { type: "region" }).of(region.toUpperCase())})`;
  } catch {
    return `${name} (${voice.lang})`;
  }
}
