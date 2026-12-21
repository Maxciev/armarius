// Questions asked before something that cannot be taken back lightly: a dialog of the application's
// own (`components/Confirming.tsx`), in its colours and its words, whichever theme is worn.

import { ask } from "@tauri-apps/plugin-dialog";

/** A question on screen, or waiting for the one before it. */
export interface Question {
  message: string;
  /** The words of the two buttons; else Yes and No. */
  yes?: string;
  no?: string;
  /** What it asks takes something away: the button that does nothing has the focus, and a theme may show it in red. */
  danger?: boolean;
  answer: (yes: boolean) => void;
}

let waiting: Question[] = [];
const watchers = new Set<() => void>();
const changed = () => watchers.forEach((watch) => watch());

/** The question to show, for the component that draws it. */
export const questionNow = () => waiting[0] ?? null;
/** Mounted: from now on the questions are drawn there. */
export function watchQuestions(watch: () => void): () => void {
  watchers.add(watch);
  return () => {
    watchers.delete(watch);
    // nobody left to draw them: no answer can come, nothing is done
    if (!watchers.size) for (const question of waiting.splice(0)) question.answer(false);
  };
}

/**
 * Asks a question answered by yes or no, and waits for the answer: nothing is done before it.
 *
 * `window.confirm` must not be used for this. Inside the application it does not wait: it
 * answers at once with a promise, which counts as "yes", while its box is still on screen. Books
 * were removed that way before the user had answered.
 */
export async function confirmFirst(message: string, { yes, no, danger }: Omit<Question, "message" | "answer"> = {}): Promise<boolean> {
  // (the window's own dialog cannot be drawn, on the page of an error: the system's asks)
  if (!watchers.size) {
    try {
      return await ask(message, { title: "Armarius", kind: "warning", okLabel: yes, cancelLabel: no });
    } catch {
      // no answer could be had: nothing is done
      return false;
    }
  }
  return new Promise((resolve) => {
    const question: Question = {
      message,
      yes,
      no,
      danger,
      answer: (said) => {
        waiting = waiting.filter((other) => other !== question);
        resolve(said);
        changed();
      },
    };
    waiting = [...waiting, question];
    changed();
  });
}

const MARKS = /["«»“”„‟「」『』‹›״]/g;

/**
 * A question's first sentence, which is its title, and what is said after it. (The mark of a
 * question may stand in a book's title too, between quotation marks: a sentence ends outside them.)
 * With nothing after the question, all of it is the title.
 */
export function titleOf(message: string): [title: string, rest: string] {
  for (const mark of message.matchAll(/[?？؟]/g)) {
    const end = mark.index + 1;
    if (((message.slice(0, end).match(MARKS) ?? []).length & 1) === 0) return [message.slice(0, end), message.slice(end).trim()];
  }
  return [message, ""];
}
