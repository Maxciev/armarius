// Questions asked before something that cannot be taken back lightly.

import { ask } from "@tauri-apps/plugin-dialog";

/**
 * Asks a question answered by Yes or No, and waits for the answer: nothing is done before it.
 *
 * `window.confirm` must not be used for this. Inside the application it does not wait: it
 * answers at once with a promise, which counts as "yes", while its box is still on screen. Books
 * were removed that way before the user had answered.
 */
export async function confirmFirst(message: string, labels?: { yes: string; no: string }): Promise<boolean> {
  try {
    return await ask(message, { title: "Armarius", kind: "warning", okLabel: labels?.yes, cancelLabel: labels?.no });
  } catch {
    // no answer could be had: nothing is done
    return false;
  }
}
