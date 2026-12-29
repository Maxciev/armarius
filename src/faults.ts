// The journal of faults (`src-tauri/src/faults.rs`): what went wrong, kept on this computer in
// the data folder and never sent anywhere. The list of messages offers to copy it, for the user
// to send to whom they choose, and to show it in its folder.

import { invoke } from "@tauri-apps/api/core";
import type { TFunction } from "i18next";
import { say, sayFailed, type Next } from "./messages";
import { onPhone } from "./phone";

/** Copies the journal of faults, and says that it did (or that there is nothing in it). */
async function copyFaults(t: TFunction): Promise<void> {
  try {
    const journal = await invoke<string>("faults_text");
    if (!journal.trim()) {
      say(t("said.faultsEmpty"));
      return;
    }
    await navigator.clipboard.writeText(journal);
    say(t("said.faultsCopied"));
  } catch (e) {
    sayFailed(t("said.faultsNotCopied"), e);
  }
}

/** What the list of messages offers under it: the journal of faults copied, or shown in its folder. */
export function faultActions(t: TFunction): Next[] {
  return [
    { label: t("said.copyFaults"), run: () => void copyFaults(t) },
    ...(onPhone() ? [] : [{ label: t("said.openFaults"), run: () => void invoke("open_faults_folder").catch((e) => sayFailed(t("said.faultsNotOpened"), e)) }]),
  ];
}
