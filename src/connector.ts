// The connector for an assistant (docs/CONNECTOR.md), the window's side: who is connected and what
// they asked today, as the Rust side tells it (`connector_state`, then its events), and the bridge,
// by which the Rust side asks the window for what only the window can do (`connector-ask`, answered
// by `connector_answer`). An event is lost while nobody listens: the page says when it does
// (`connector_listening`), and is given what was asked before.
//
// Like `underWay.ts`, plain functions and not a hook: the bridge answers whichever page is shown,
// and the calls are there when Settings is opened after them.

import { useEffect, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ConnectorArea, ConnectorCall, ConnectorSettings, ConnectorState } from "./types";

/** What an assistant may do, each its own switch, in the order they are shown. */
export const CONNECTOR_AREAS: readonly ConnectorArea[] = ["library", "firstLines", "organize", "discover", "themes", "layout"];

/** The connector as it is until the user turns it on (and for a Rust side that does not say). */
export const CONNECTOR_OFF: ConnectorSettings = { on: false, areas: { library: true, firstLines: true, organize: false, discover: false, themes: false, layout: false } };

// ---- Who is connected, and what was asked

const NOTHING: ConnectorState = { listening: false, hosts: [], calls: [] };

let state: ConnectorState | null = null;
/** The calls heard of while the state was being asked for: its answer may be older than they are. */
let heard: ConnectorCall[] | null = null;
/** The state asked for last: an answer to one before it is dropped. */
let asked = 0;
const watchers = new Set<() => void>();

/** The most calls kept, as the Rust side keeps them (`KEPT`, `connector/mod.rs`): an assistant can ask all day. */
const KEPT = 500;

/** Keeps `next`, less the calls of the day before (the Rust side keeps the last 24 hours, the window says today's) and the oldest past the most. */
function set(next: ConnectorState | null) {
  const dawn = new Date().setHours(0, 0, 0, 0) / 1000;
  state = next && { ...next, calls: next.calls.filter((call) => call.at >= dawn).slice(-KEPT) };
  for (const tell of watchers) tell();
}

const same = (a: ConnectorCall, b: ConnectorCall) => a.at === b.at && a.tool === b.tool && a.summary === b.summary;

/** Asks the Rust side who is connected and what was asked today. */
export async function askConnector(): Promise<void> {
  const mine = ++asked;
  heard = [];
  try {
    const answer = await invoke<ConnectorState>("connector_state");
    if (mine !== asked) return;
    const since = heard.filter((call) => !answer.calls.some((known) => same(known, call)));
    heard = null;
    set({ ...answer, calls: [...answer.calls, ...since] });
  } catch (e) {
    if (mine !== asked) return;
    heard = null;
    throw e;
  }
}

function told(next: ConnectorState) {
  // (newer than any answer still awaited)
  asked++;
  heard = null;
  set(next);
}

function called(call: ConnectorCall) {
  heard?.push(call);
  const now = state ?? NOTHING;
  set({ ...now, calls: [...now.calls, call] });
}

/** The connector was turned off: nobody is there any more. What was asked today stays, to be read. */
function closed() {
  asked++;
  heard = null;
  if (state) set({ ...NOTHING, calls: state.calls });
}

/** Forgets what is known of the connector (for the tests, between two windows drawn). */
export function forgetConnector(): void {
  asked++;
  heard = null;
  if (state) set(null);
}

function watch(tell: () => void) {
  watchers.add(tell);
  return () => {
    watchers.delete(tell);
  };
}

/** Who is connected and what was asked, drawn again when it changes; null while it is not known. */
export function useConnector(): ConnectorState | null {
  return useSyncExternalStore(watch, () => state);
}

// ---- The bridge

/** What the Rust side asks of the window. */
export interface Asked {
  id: number;
  kind: string;
  payload: unknown;
}

/** What the window answers: what was asked for, or why not (a code of docs/CONNECTOR.md). */
export type Answer = { ok: unknown } | { error: { code: string; detail: string } };

/** What the window does for each kind it knows, read the first time one is asked for. */
const tool = (kind: string) => [kind, async (payload: unknown) => (await import("./windowTools")).WINDOW_KINDS[kind](payload)] as const;
const THEMES = ["themeFormat", "themesList", "themeTry", "themeKeep", "themeDrop"];
const LAYOUT = ["layoutGet", "layoutTry", "layoutKeep", "layoutDrop"];
const KINDS: ReadonlyMap<string, (payload: unknown) => Promise<unknown>> = new Map([...THEMES, ...LAYOUT, "picture", "pictured"].map(tool));

function why(e: unknown): { code: string; detail: string } {
  if (e && typeof e === "object" && "code" in e) {
    const { code, detail } = e as { code: unknown; detail?: unknown };
    return { code: String(code), detail: String(detail ?? "") };
  }
  return { code: "internal", detail: String(e) };
}

async function answer({ id, kind, payload }: Asked): Promise<void> {
  const known = KINDS.get(kind);
  let result: Answer;
  try {
    result = known ? { ok: await known(payload) } : { error: { code: "connectorUnknownKind", detail: kind } };
  } catch (e) {
    result = { error: why(e) };
  }
  // (an answer that comes too late has nobody left to read it)
  await invoke("connector_answer", { id, result }).catch(() => {});
}

/** This page's name: another each time the window is loaded. */
const RAN = Date.now();
const PAGE = `${Date.now()}-${Math.random().toString(36).slice(2)}`;
/** Diagnosis: when each part of the page came. */
const parts = () => {
  const t = performance.timing;
  const files = performance.getEntriesByType("resource").map((r) => `${r.name.split("/").pop()}:${Math.round(performance.timeOrigin + r.startTime)}+${Math.round(r.duration)}`);
  return ` nav=${t.navigationStart} fetch=${t.fetchStart} request=${t.requestStart} response=${t.responseStart} html=${t.responseEnd} dcl=${t.domContentLoadedEventEnd} ran=${RAN} now=${Date.now()} vis=${document.visibilityState} ${files.join(" ")}`;
};

/**
 * Says that this page listens, and answers what was asked before it did. (One may come by the event too
 * as the page begins: `taken` holds the few of that moment, so that none is done twice.)
 */
async function listens(taken: Set<number>): Promise<void> {
  const before = await invoke<Asked[]>("connector_listening", { page: PAGE + parts() });
  for (const one of before) {
    if (taken.has(one.id)) continue;
    taken.add(one.id);
    void answer(one);
  }
}

/**
 * Listens to the connector for as long as the window is open, and asks who is there as soon as it
 * is on (`on`: whether it is, as the settings say).
 */
export function useConnectorBridge(on: boolean): void {
  useEffect(() => {
    let [over, early] = [false, true];
    const taken = new Set<number>();
    const listening = [
      listen<ConnectorState>("connector-state", (e) => told(e.payload)),
      listen<ConnectorCall>("connector-call", (e) => called(e.payload)),
      listen<Asked>("connector-ask", (e) => {
        if (taken.has(e.payload.id)) return;
        if (early) taken.add(e.payload.id);
        void answer(e.payload);
      }),
    ];
    void Promise.all(listening)
      .then(() => (over ? undefined : listens(taken)))
      .catch(() => {})
      .finally(() => (early = false));
    return () => {
      over = true;
      for (const one of listening) void one.then((stop) => stop()).catch(() => {});
    };
  }, []);
  useEffect(() => {
    // (what cannot be asked is said where it is shown: Settings › Assistant asks again)
    if (on) askConnector().catch(() => {});
    else closed();
  }, [on]);
}
