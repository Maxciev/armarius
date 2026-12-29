// The system's voices for the tests (`speechSynthesis`), which jsdom has not: it notes what it is
// given to say, and says it when the test tells it to (`speech.word`, `speech.end`).

export const voice = (name: string, lang: string, more: Partial<SpeechSynthesisVoice> = {}): SpeechSynthesisVoice => ({ name, lang, voiceURI: name, localService: true, default: false, ...more });

class Utterance {
  voice: SpeechSynthesisVoice | null = null;
  lang = "";
  rate = 1;
  onstart?: () => void;
  onend?: () => void;
  onboundary?: (e: { charIndex: number }) => void;
  onerror?: (e: { error: string }) => void;
  constructor(readonly text: string) {}
}

export const speech = {
  /** Everything given to say, in order. */
  said: [] as string[],
  /** What is being said. */
  now: null as Utterance | null,
  start: () => speech.now?.onstart?.(),
  /** The voice comes to that word of the sentence. */
  word: (word: string) => speech.now?.onboundary?.({ charIndex: speech.now.text.indexOf(word) }),
  /** The sentence is said to its end. */
  end() {
    const { now } = speech;
    speech.now = null;
    now?.onend?.();
  },
  fail(error: string) {
    const { now } = speech;
    speech.now = null;
    now?.onerror?.({ error });
  },
};

/** Gives the window a speech, with these voices; answers what takes it away, and what changes the voices. */
export function installSpeech(voices: SpeechSynthesisVoice[]) {
  let known = voices;
  const synthesis = Object.assign(new EventTarget(), {
    getVoices: () => known,
    speak(utterance: Utterance) {
      speech.said.push(utterance.text);
      speech.now = utterance;
    },
    // (as the web views do: what was being said ends by an error)
    cancel: () => speech.fail("interrupted"),
  });
  Object.assign(speech, { said: [], now: null });
  Object.assign(globalThis, { speechSynthesis: synthesis, SpeechSynthesisUtterance: Utterance });
  return {
    change(voices: SpeechSynthesisVoice[]) {
      known = voices;
      synthesis.dispatchEvent(new Event("voiceschanged"));
    },
    remove() {
      for (const name of ["speechSynthesis", "SpeechSynthesisUtterance"]) Reflect.deleteProperty(globalThis, name);
    },
  };
}
