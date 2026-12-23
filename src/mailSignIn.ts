// Signing in to the mail account at Google or at Microsoft (docs/MAIL.md, "Signing in without a
// password"): the browser opens on the provider's own page, the user says yes there and comes back.
// The Rust side does it all; here is what the window shows while it waits.
//
// Like `underWay.ts`, plain functions and not the state of a page: the user is in their browser,
// ten minutes at most, and Settings can be left and opened again meanwhile.

import { useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import i18n from "i18next";
import type { MailSignIn, Settings } from "./types";
import { SIGN_IN_NAMES } from "./mailProviders";
import { sayFailed } from "./messages";

/** A sign-in the user has not come back from yet. */
export interface SigningIn {
  provider: MailSignIn;
  /** The address of the provider's page, for a browser that did not open; null until it is known. */
  url: string | null;
  /** Stop was asked and it has not ended yet. */
  stopping: boolean;
}

let now: SigningIn | null = null;
let leaving = false;
const watchers = new Set<() => void>();

const tellAll = () => watchers.forEach((tell) => tell());

function set(next: SigningIn | null) {
  now = next;
  tellAll();
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** The sign-in under way, or null. */
export function useSigningIn(): SigningIn | null {
  return useSyncExternalStore(watch, () => now);
}

/** Whether a sign-out is under way. */
export function useSigningOut(): boolean {
  return useSyncExternalStore(watch, () => leaving);
}

/**
 * Signs in at a provider: whether the account is now that one. Not when the user stopped it
 * (nothing is said, nothing changed), nor when it failed (said).
 */
export async function signInAt(provider: MailSignIn, onChange: (settings: Settings) => void): Promise<boolean> {
  if (now) return false;
  set({ provider, url: null, stopping: false });
  let unlisten: (() => void) | undefined;
  try {
    unlisten = await listen<string>("mail-sign-in", (e) => {
      if (now) set({ ...now, url: e.payload });
    });
    const settings = await invoke<Settings | null>("mail_sign_in", { provider, done: i18n.t("settings.signInDone"), failed: i18n.t("settings.signInFailed") });
    if (!settings) return false;
    onChange(settings);
    return true;
  } catch (e) {
    const name = SIGN_IN_NAMES[provider];
    sayFailed(i18n.t("mail.signInFailed", { provider: name }), e, { about: name });
    return false;
  } finally {
    unlisten?.();
    set(null);
  }
}

/** Stops waiting for the user: `signInAt` ends once the Rust side has. */
export function stopSigningIn(): void {
  if (!now || now.stopping) return;
  set({ ...now, stopping: true });
  invoke("cancel_mail_sign_in").catch((e) => {
    if (now) set({ ...now, stopping: false });
    sayFailed(i18n.t("mail.signInNotStopped"), e);
  });
}

/**
 * Signs out: the account and its leave are removed, then the provider is told. One that cannot be
 * reached is waited for (30 seconds at worst), and nothing is said of it: the account is gone.
 */
export async function signOut(onChange: (settings: Settings) => void): Promise<void> {
  if (leaving) return;
  leaving = true;
  tellAll();
  try {
    onChange(await invoke<Settings>("set_mail_account", { account: null, password: null }));
  } catch (e) {
    sayFailed(i18n.t("said.settingNotSaved"), e);
  } finally {
    leaving = false;
    tellAll();
  }
}
