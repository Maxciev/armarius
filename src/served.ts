// The library given to the house's other devices (docs/NETWORK.md), the window's side: what the
// Rust side is told (`set_served`) and what it says of the server (`served_state`, then the event
// `served-state`). Only Settings › Sharing reads it, so it is asked and listened to while that part
// is open, and the window's first file does not hold it.

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** What is given, each its own switch, in the order they are shown. */
export const SERVED_THINGS = ["catalogue", "pages", "koreader", "armarius"] as const;
export type ServedThing = (typeof SERVED_THINGS)[number];

/** Who can reach the server: this computer alone, or the devices of the house. */
export const REACHES = ["computer", "network"] as const;

export interface Served extends Record<ServedThing, boolean> {
  on: boolean;
  port: number;
  reach: (typeof REACHES)[number];
}

/** One device that called today. */
export interface ServedCaller {
  address: string;
  what: ServedThing | "kobo";
  /** What the device calls itself, when it says so. */
  name: string | null;
  calls: number;
  /** On how many books' cards it wrote how far they were read. */
  books: number;
  last: string;
}

export interface ServedState {
  listening: boolean;
  /**
   * Why it does not listen: `servedPortTaken`, `servedNoPassword`, `servedFailed`; on a network the
   * user did not allow, `servedOtherNetwork`; where none is recognised, `servedNoNetwork`.
   */
  failed: string | null;
  /** "http://192.168.1.20:8380", the one to give first. */
  addresses: string[];
  today: ServedCaller[];
  /** The addresses that gave too many wrong passwords and were made to wait, in the last day. */
  waited: string[];
}

/** The server as it is until the user turns it on (and for a Rust side that does not say). */
export const SERVED_OFF: Served = { on: false, port: 8380, reach: "computer", catalogue: true, pages: true, koreader: true, armarius: false };

/** Where each thing is, under the server's address (docs/NETWORK.md, "The addresses"). */
export const SERVED_AT: Record<ServedThing, string> = { catalogue: "/opds", pages: "/", koreader: "/kosync", armarius: "" };

/** The ports the user may name: those below ask for an administrator on some systems. */
export const PORTS = { least: 1024, most: 65535 };

/** The fewest characters of its password: the Rust side refuses a shorter one (`settings.rs`). */
export const LEAST_PASSWORD = 8;

export const isPort = (port: number) => Number.isInteger(port) && port >= PORTS.least && port <= PORTS.most;

/**
 * What the server says of itself while the part is open; null until it is known. Asked again when
 * `served` changes: what was known of the server before it was turned on says nothing of it after.
 * `served` is null while the settings are not read, or come from a Rust side that has no server.
 */
export function useServedState(served: Served | null, onFailed: (e: unknown) => void): ServedState | null {
  const [known, setKnown] = useState<{ on: boolean; state: ServedState } | null>(null);
  const on = served?.on ?? null;
  const keep = useCallback((state: ServedState) => setKnown({ on: !!on, state }), [on]);

  useEffect(() => {
    if (!served) return;
    let over = false;
    // (an event is newer than an answer still awaited)
    let heard = false;
    const listening = listen<ServedState>("served-state", (e) => {
      heard = true;
      if (!over) keep(e.payload);
    });
    listening
      .catch(() => {})
      .then(() => (over ? null : invoke<ServedState>("served_state")))
      .then((state) => {
        if (state && !over && !heard) keep(state);
      })
      .catch((e) => {
        if (!over) onFailed(e);
      });
    return () => {
      over = true;
      void listening.then((stop) => stop()).catch(() => {});
    };
  }, [served, keep, onFailed]);

  return known && known.on === on ? known.state : null;
}
