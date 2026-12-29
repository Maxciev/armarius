// A made-up dictionary, for the interface's tests and the browser preview: what the Rust side says
// of a word (`dictionary.rs`), on made-up meanings. It asks nobody.

import type { Definition } from "./reader/wordAsked";

export class DictionaryStandIn {
  on = false;
  /** What was asked, once it was on: "lamp (en)". */
  asked: string[] = [];

  define(word: string, language: string): Definition[] {
    if (!this.on) throw { code: "dictionaryOff", detail: "" };
    this.asked.push(`${word} (${language})`);
    const [main] = language.toLowerCase().split(/[-_]/);
    const named = word.toLowerCase();
    if (named === "zzz") throw { code: "dictionaryNothing", detail: "" };
    const page = (kind: string, meanings: string[]): Definition => ({
      word: named,
      language: main,
      saidIn: main,
      kind,
      meanings,
      source: `https://${main}.wiktionary.org/wiki/${encodeURIComponent(named.replace(/ /g, "_"))}`,
    });
    return [
      page("Noun", [
        "(household) A made-up thing that gives light to a room, by burning oil or otherwise.",
        "By extension, whatever is kept lit for someone who is late.",
        "(figuratively) A person who sees clearly.",
      ]),
      page("Verb", ["To hang such a thing at a window.", "(rare) To look for something at night."]),
    ];
  }
}
