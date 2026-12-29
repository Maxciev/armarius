// What reads aloud (session RD7 of the audit): the page shown cut into sentences, given one by one
// to the system's voice; the sentence said marked, the page turned as the voice goes, the next
// chapter taken up. Its strip is `Aloud.tsx`.
//
// - Paused, the voice is stopped and the sentence said again from its beginning: a pause of the
//   system's is not the same thing from one system to another, and a sentence cut in its middle is
//   heard badly.
// - A page turned by hand is read from: the voice goes on from what is shown.

import type { View } from "../vendor/foliate-js/view.js";
import { placeOf, rangeOf, sentencesOf, wordsOf, type Block, type Sentence } from "./sentences";

/** Said to have failed when the voice has not begun after this long. */
const SILENCE = 10_000;
/** A hand that turns pages has stopped turning them. */
const RESTED = 400;
/** The mark's name among what is drawn over the page. The engine's own name for what a click goes through (a place found by a search). */
const MARK = "foliate-search:aloud";

interface Overlayer {
  add: (key: string, range: Range, draw: (rects: Iterable<DOMRect>) => SVGElement) => void;
  remove: (key: string) => void;
}

function drawMark(rects: Iterable<DOMRect>): SVGElement {
  const svg = (name: string) => document.createElementNS("http://www.w3.org/2000/svg", name);
  const mark = svg("g");
  mark.style.fill = "var(--reading-said)";
  // (the ink keeps its strength: the colour goes under it, light or dark as the paper is)
  mark.style.mixBlendMode = "var(--reading-said-blend)";
  for (const { left, top, width, height } of rects) {
    const line = svg("rect");
    for (const [name, value] of Object.entries({ x: left - 1, y: top, width: width + 2, height, rx: 2 })) line.setAttribute(name, String(value));
    mark.append(line);
  }
  return mark;
}

const wait = (ms: number) => new Promise<void>((done) => window.setTimeout(done, ms));

export interface Listeners {
  /** It reads, or no longer does. */
  playing: (playing: boolean) => void;
  /** The next page (`Reader.turn`): it counts as a page read. */
  turn: () => void;
  /** The voice did not answer, or the next chapter could not be opened. */
  failed: (what: "voice" | "page", error: unknown) => void;
}

export class Speaker {
  private doc: Document | null = null;
  private sentences: Sentence[] = [];
  private at = -1;
  private playing = false;
  private voice: SpeechSynthesisVoice | null = null;
  private rate = 1;
  /** Changes with each thing asked: what was asked before no longer counts. */
  private run = 0;
  /** The page is being moved by the speaker itself: which of its moves, 0 for none. The engine may never say that one ended (a chapter left while it was read). */
  private moving = 0;
  private moves = 0;
  /** The reader turned the page: it is not turned back. */
  private strayed = false;
  private marked: Overlayer | null = null;
  private timers: { silence?: number; rest?: number } = {};
  /** (held: an engine forgets an utterance nobody holds, and does not say that it ended) */
  said: SpeechSynthesisUtterance | null = null;

  constructor(
    private readonly view: View,
    private readonly listeners: Listeners,
  ) {}

  open() {
    this.view.renderer.addEventListener("relocate", this.relocated);
  }

  close() {
    this.pause();
    this.view.renderer.removeEventListener("relocate", this.relocated);
    this.unmark();
  }

  /** The voice and how fast it goes; the sentence being said is said again with them. */
  choose(voice: SpeechSynthesisVoice | null, rate: number) {
    if (voice?.voiceURI === this.voice?.voiceURI && rate === this.rate) return;
    this.voice = voice;
    this.rate = rate;
    if (this.playing) this.go(this.at);
  }

  /** From the sentence it stopped at when it shows, else from the page shown. */
  play() {
    if (this.playing) return;
    this.playing = true;
    this.listeners.playing(true);
    this.go(this.here());
  }

  pause() {
    this.hush();
    if (!this.playing) return;
    this.playing = false;
    this.listeners.playing(false);
  }

  /** The sentence after, or the one before; said if it was reading, else only marked. */
  step(by: 1 | -1) {
    this.cut();
    // (the page was turned since, or nothing was said yet: its first sentence is the one after)
    const on = this.shows(this.at);
    const here = this.here();
    this.go(on || by < 0 ? here + by : here);
  }

  private hush() {
    this.run += 1;
    this.moving = 0;
    window.clearTimeout(this.timers.silence);
    window.clearTimeout(this.timers.rest);
    this.said = null;
    speechSynthesis.cancel();
  }

  /** The page laid out now, cut into sentences. */
  private cut() {
    const doc = this.view.renderer.getContents()[0]?.doc ?? null;
    if (doc === this.doc) return;
    this.doc = doc;
    this.at = -1;
    this.sentences = doc ? sentencesOf(doc, this.voice?.lang || doc.documentElement.lang || "en") : [];
  }

  private here(): number {
    this.cut();
    return this.shows(this.at) ? this.at : this.firstShown();
  }

  /** What shows of the page, as the engine last said it. */
  private shown(): Range | null {
    const range = this.view.lastLocation?.range;
    return range && range.startContainer.ownerDocument === this.doc ? range : null;
  }

  /** A place of the text is before what shows (-1), in it, or after it (1). */
  private side(block: Block, at: number): number {
    const shown = this.shown();
    if (!shown) return 0;
    const { node, offset } = placeOf(block, at);
    // (the end of what shows is the first letter of the next page)
    if (node === shown.endContainer && offset === shown.endOffset && !shown.collapsed) return 1;
    return shown.comparePoint(node, offset);
  }

  /** Something of the sentence shows. */
  private shows(at: number): boolean {
    const sentence = this.sentences[at];
    return !!sentence && this.side(sentence.block, sentence.from) <= 0 && this.side(sentence.block, sentence.to - 1) >= 0;
  }

  /** The first sentence that begins in the page shown; the one that fills it when none does; the next one when it has no text. */
  private firstShown(): number {
    const next = this.sentences.findIndex(({ block, from }) => this.side(block, from) >= 0);
    if (next < 0) return this.shows(this.sentences.length - 1) ? this.sentences.length - 1 : this.sentences.length;
    return !this.shows(next) && this.shows(next - 1) ? next - 1 : next;
  }

  /** Goes to a sentence: marks it, shows it, says it. Past an end of the chapter, the one after or before. */
  private go(at: number) {
    this.hush();
    this.strayed = false;
    const sentence = this.sentences[at];
    if (!sentence) return void this.cross(at < 0 ? -1 : 1);
    this.at = at;
    this.mark(sentence);
    void this.follow(sentence.block, sentence.from, sentence);
    if (this.playing) this.say(sentence);
  }

  private say(sentence: Sentence) {
    const run = this.run;
    const mine = (then: () => void) => () => {
      if (run === this.run) then();
    };
    const failed = (error: unknown) => {
      this.pause();
      this.listeners.failed("voice", error);
    };
    const said = new SpeechSynthesisUtterance(wordsOf(sentence));
    said.voice = this.voice;
    if (this.voice) said.lang = this.voice.lang;
    said.rate = this.rate;
    said.onstart = mine(() => window.clearTimeout(this.timers.silence));
    said.onend = mine(() => this.go(this.at + 1));
    said.onboundary = (e) => mine(() => void this.follow(sentence.block, Math.min(sentence.from + e.charIndex, sentence.to - 1)))();
    // (stopped by something else than this: another window's voice, the system)
    said.onerror = (e) => mine(() => (e.error === "interrupted" || e.error === "canceled" ? this.pause() : failed(e.error)))();
    this.said = said;
    this.timers.silence = window.setTimeout(
      mine(() => failed("no answer")),
      SILENCE,
    );
    speechSynthesis.speak(said);
  }

  /** The chapter after, or the one before, and its first sentence or its last. A chapter with no text (a picture) is passed. */
  private async cross(by: 1 | -1) {
    const run = this.run;
    const { renderer, book } = this.view;
    for (let tries = 0; tries < 5;) {
      const index = renderer.getContents()[0]?.index ?? 0;
      const left = by > 0 ? book.sections.slice(index + 1) : book.sections.slice(0, index);
      if (!left.some(({ linear }) => linear !== "no")) break;
      const move = (this.moving = this.moves += 1);
      try {
        await Promise.race([by > 0 ? renderer.nextSection?.() : renderer.prevSection?.(), wait(SILENCE)]);
      } catch (e) {
        if (run !== this.run) return;
        this.pause();
        this.listeners.failed("page", e);
        return;
      } finally {
        if (this.moving === move) this.moving = 0;
      }
      if (run !== this.run) return;
      const before = this.doc;
      this.cut();
      if (this.sentences.length && this.doc !== before) return this.go(by > 0 ? 0 : this.sentences.length - 1);
      if (this.doc !== before) continue;
      // (a page is being turned: the engine hears nothing else for a moment)
      tries += 1;
      await wait(150);
      if (run !== this.run) return;
    }
    // the end of the book, or its beginning
    this.pause();
  }

  /** Has this place of the text show. `whole`: the sentence that begins there, which a chapter scrolled shows to its end. */
  private async follow(block: Block, at: number, whole?: Sentence) {
    if (this.moving || this.strayed || !this.shown()) return;
    const { renderer } = this.view;
    const side = this.side(block, at);
    if (side === 0 && !(whole && renderer.scrolled && this.side(block, whole.to - 1) > 0)) return;
    const move = (this.moving = this.moves += 1);
    try {
      if (side > 0 && !renderer.scrolled) {
        // (as the reader's hand would: a page turned counts as a page read)
        await new Promise<void>((turned) => {
          renderer.addEventListener("relocate", () => turned(), { once: true });
          window.setTimeout(turned, 600);
          this.listeners.turn();
        });
        if (this.moving !== move || this.side(block, at) === 0) return;
      }
      await renderer.scrollToAnchor?.(rangeOf(whole ?? { block, from: at, to: at + 1 }));
    } finally {
      if (this.moving === move) this.moving = 0;
    }
  }

  private readonly relocated = (event: Event) => {
    const { reason } = (event as CustomEvent<{ reason?: string | null }>).detail;
    const sentence = this.sentences[this.at];
    if (this.moving || !sentence) return;
    // the page was laid out again (another size of letters, another window): the sentence is found again
    if (reason === "anchor") {
      if (this.playing && !this.shows(this.at)) void this.follow(sentence.block, sentence.from, sentence);
      return;
    }
    window.clearTimeout(this.timers.rest);
    this.strayed = !this.shows(this.at);
    if (!this.strayed || !this.playing) return;
    this.timers.rest = window.setTimeout(() => this.go(this.here()), RESTED);
  };

  private mark(sentence: Sentence) {
    this.unmark();
    const overlayer = this.view.renderer.getContents()[0]?.overlayer as Overlayer | undefined;
    if (!overlayer) return;
    overlayer.add(MARK, rangeOf(sentence), drawMark);
    this.marked = overlayer;
  }

  private unmark() {
    this.marked?.remove(MARK);
    this.marked = null;
  }
}
