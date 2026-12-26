// Settings › Assistant: the connector by which an assistant the user already has works with
// Armarius (docs/CONNECTOR.md). What it is, its switch and one for each thing an assistant may do;
// what to give each assistant so that it finds Armarius; who is connected, and what was asked today.

import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { save as askWhere } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import type { ConnectorCall, ConnectorHost, ConnectorLaunch, ConnectorSettings, Settings } from "../types";
import { CONNECTOR_AREAS, CONNECTOR_OFF, askConnector, useConnector } from "../connector";
import { isolated } from "../languages";
import { say, sayFailed } from "../messages";
import { systemOf } from "../systemWords";

interface Props {
  settings: Settings | null;
  onChange: (settings: Settings) => void;
}

export function AssistantPart({ settings, onChange }: Props) {
  const { t } = useTranslation();
  const connector = settings?.connector ?? CONNECTOR_OFF;
  const now = useConnector();
  /** What was asked for last and is not saved yet: a second switch pressed meanwhile adds to it. */
  const wanted = useRef<ConnectorSettings | null>(null);

  const save = async (change: (from: ConnectorSettings) => ConnectorSettings) => {
    const next = change(wanted.current ?? connector);
    wanted.current = next;
    try {
      onChange(await invoke<Settings>("set_connector", { connector: next }));
    } catch (e) {
      sayFailed(t("said.settingNotSaved"), e);
    } finally {
      if (wanted.current === next) wanted.current = null;
    }
  };

  // asked again each time the part is opened: what could not be read then is said here
  const on = connector.on;
  useEffect(() => {
    if (on) askConnector().catch((e) => sayFailed(t("connector.notRead"), e, { once: "connector" }));
  }, [on, t]);

  return (
    <>
      <section className="panel settings" aria-labelledby="t-assistant">
        <h2 id="t-assistant">{t("settings.parts.assistant")}</h2>
        <p>{t("connector.what")}</p>
        <p>{t("connector.proposes")}</p>
        <p>{t("connector.goes")}</p>
        <p>{t("connector.steered", { switch: t("connector.areas.firstLines") })}</p>
        <label className="check connector-switch">
          <input type="checkbox" checked={on} disabled={!settings} onChange={(e) => void save(turned(e.currentTarget.checked))} /> {t("connector.on")}
        </label>
        {on && now && !now.listening ? (
          <p className="banner banner-error" role="status">
            {t(now.taken ? "connector.taken" : "connector.notListening")}
          </p>
        ) : null}
        <h3 id="t-may" className="settings-sub">
          {t("connector.may")}
        </h3>
        <ul className="connector-areas" aria-labelledby="t-may">
          {CONNECTOR_AREAS.map((area) => (
            <li key={area}>
              <label className="check">
                <input
                  type="checkbox"
                  checked={connector.areas[area]}
                  disabled={!on}
                  aria-describedby={`t-may-${area}`}
                  onChange={(e) => {
                    const checked = e.currentTarget.checked;
                    void save((from) => ({ ...from, areas: { ...from.areas, [area]: checked } }));
                  }}
                />{" "}
                {t(`connector.areas.${area}`)}
              </label>
              <p id={`t-may-${area}`} className="muted">
                {t(`connector.areaHints.${area}`)}
              </p>
              {area === "discover" && on && connector.areas.discover && !connector.areas.library ? (
                <p className="banner" role="status">
                  {t("connector.needsLibrary", { switch: t("connector.areas.library") })}
                </p>
              ) : null}
            </li>
          ))}
        </ul>
      </section>
      {on ? <ConnectOne /> : null}
      {on || now?.calls.length ? <AskedToday on={on} hosts={now?.hosts ?? []} calls={now?.calls ?? []} onStop={() => void save(turned(false))} /> : null}
    </>
  );
}

const turned = (on: boolean) => (from: ConnectorSettings) => ({ ...from, on });

// ---------------------------------------------------------------- Connect an assistant

/**
 * The assistants that start a program of this computer, Claude Desktop first, and where each takes
 * it: read on its maker's own pages, again on 2026-12-23 (docs/CONNECTOR.md, "Where each assistant takes
 * it"). `path` is what is pressed there, in the words of that program, which are in English.
 * `app` is the program named in the sentences, where the button names two.
 * - `file`: what is pasted goes into the file that opens;
 * - `terminal`: it is a line to run, `command` being the program that line calls;
 * - `fields`: the name, the command and its argument are typed in a form.
 * `drop` is where the one file made for it is dragged: Claude Desktop, installed as a Windows
 * package, has told Windows of no type of file, so a double click on the file opens nothing (seen
 * on 2026-12-24, docs/CONNECTOR.md).
 */
const ASSISTANTS = [
  { kind: "claudeDesktop", name: "Claude Desktop", way: "file", path: "Settings › Developer › Edit Config", drop: "Settings › Extensions", restart: true },
  { kind: "claudeCode", name: "Claude Code", way: "terminal", command: "claude" },
  { kind: "codex", name: "ChatGPT, Codex", app: "ChatGPT", way: "fields", path: "Settings › MCP servers › Add server › STDIO" },
  { kind: "geminiCli", name: "Gemini CLI", way: "terminal", command: "gemini" },
  { kind: "grok", name: "Grok Build", way: "terminal", command: "grok" },
  { kind: "lmStudio", name: "LM Studio", way: "file", path: "Program › Install › Edit mcp.json" },
  { kind: "jan", name: "Jan", way: "fields", path: "Settings › MCP Servers › +" },
  { kind: "other", name: null, way: "fields" },
] as const satisfies readonly { kind: string; name: string | null; app?: string; way: "file" | "terminal" | "fields"; path?: string; drop?: string; command?: string; restart?: boolean }[];

type Assistant = (typeof ASSISTANTS)[number];

function ConnectOne() {
  const { t } = useTranslation();
  const [kind, setKind] = useState<Assistant["kind"]>("claudeDesktop");
  const [launch, setLaunch] = useState<{ kind: string; what: ConnectorLaunch } | null>(null);
  useEffect(() => {
    let left = false;
    invoke<ConnectorLaunch>("connector_host", { kind })
      .then((what) => !left && setLaunch({ kind, what }))
      .catch((e) => !left && sayFailed(t("connector.launchNotRead"), e));
    return () => {
      left = true;
    };
  }, [kind, t]);
  const chosen: { name: string | null; app?: string; way: string; path?: string; drop?: string; command?: string; restart?: boolean } = ASSISTANTS.find((a) => a.kind === kind)!;
  // (until the answer comes for this one, nothing of the one before is left to be copied)
  const what = launch?.kind === kind ? launch.what : null;
  const names = { name: chosen.app ?? chosen.name ?? "", path: isolated(chosen.path ?? "") };
  if (what?.fleeting) {
    return (
      <section className="panel settings" aria-labelledby="t-connect">
        <h2 id="t-connect">{t("connector.connect")}</h2>
        <p className="banner" role="status">
          {t("connector.how.fleeting")}
        </p>
      </section>
    );
  }
  return (
    <section className="panel settings" aria-labelledby="t-connect">
      <h2 id="t-connect">{t("connector.connect")}</h2>
      <div className="chips" role="radiogroup" aria-labelledby="t-connect">
        {ASSISTANTS.map((a) => (
          <button key={a.kind} type="button" role="radio" className="chip" aria-checked={a.kind === kind} onClick={() => setKind(a.kind)}>
            {a.name ?? t("connector.other")}
          </button>
        ))}
      </div>
      {what?.bundle ? (
        <>
          <MakeBundle name={names.name} drop={isolated(chosen.drop ?? "")} />
          <h3 className="settings-sub">{t("connector.how.byHand")}</h3>
        </>
      ) : null}
      <p>{chosen.name === null ? t("connector.how.other") : t(`connector.how.${chosen.way}`, names)}</p>
      {chosen.way === "terminal" ? <InATerminal name={names.name} command={chosen.command ?? ""} /> : null}
      {what && chosen.way !== "fields" ? <ToCopy text={what.text} /> : null}
      {what && chosen.way === "fields" ? (
        <dl className="connector-fields">
          <Field label={t("connector.fields.name")} value="Armarius" />
          <Field label={t("connector.fields.command")} value={what.command} />
          <Field label={t("connector.fields.args")} value={what.args.map((arg) => (/\s/.test(arg) ? `"${arg}"` : arg)).join(" ")} />
        </dl>
      ) : null}
      {what?.file && chosen.way === "file" ? (
        <p className="muted small">
          {t("connector.how.thisFile")}{" "}
          <bdi dir="ltr" className="connector-path">
            {what.file}
          </bdi>
        </p>
      ) : null}
      {chosen.restart ? <p>{t("connector.how.restart", names)}</p> : null}
      {what?.file && chosen.way === "fields" ? (
        <>
          <p className="muted">
            {t("connector.how.orFile")}{" "}
            <bdi dir="ltr" className="connector-path">
              {what.file}
            </bdi>
          </p>
          <ToCopy text={what.text} />
        </>
      ) : null}
    </section>
  );
}

/**
 * A line run in a terminal, said for somebody who never opened one: how one is opened on this
 * system, how the line gets there, and what the terminal answers when the assistant is not installed.
 * (A Mac's sentences are written with "Ctrl" like every other: `mac.ts` makes it ⌘ there.)
 */
function InATerminal({ name, command }: { name: string; command: string }) {
  const { t } = useTranslation();
  const system = systemOf();
  return (
    <ol className="connector-steps">
      <li>{t(`connector.how.terminalSteps.open.${system}`)}</li>
      <li>{t(`connector.how.terminalSteps.paste.${system}`)}</li>
      <li>{t("connector.how.terminalSteps.done", { name, command: isolated(command) })}</li>
    </ol>
  );
}

/** The one file the assistant takes to be connected, made for this computer, and where it is dragged. */
function MakeBundle({ name, drop }: { name: string; drop: string }) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const make = async () => {
    setBusy(true);
    try {
      const path = await askWhere({ title: t("connector.connect"), defaultPath: "Armarius.mcpb", filters: [{ name, extensions: ["mcpb"] }] });
      if (!path) return;
      const file = await invoke<string>("connector_bundle", { path });
      const show = () => void revealItemInDir(file).catch((e) => sayFailed(t("connector.how.bundleNotShown"), e));
      say(t("connector.how.bundleMade", { name, path: drop }), { about: file, next: { label: t("connector.how.showBundle"), run: show } });
    } catch (e) {
      sayFailed(t("connector.how.bundleNotMade"), e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <p>{t("connector.how.bundle", { name, path: drop })}</p>
      <div className="folder-actions">
        <button type="button" className="secondary" disabled={busy} onClick={() => void make()}>
          {t("connector.how.makeBundle")}
        </button>
      </div>
    </>
  );
}

/** Copies a text, and says so on the button until another text is there. */
function CopyButton({ text, className, describedBy }: { text: string; className: string; describedBy: string }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState<string | null>(null);
  return (
    <button
      type="button"
      className={className}
      aria-describedby={describedBy}
      onClick={() => {
        navigator.clipboard.writeText(text).then(
          () => setCopied(text),
          (e) => sayFailed(t("said.notCopied"), e),
        );
      }}
    >
      {copied === text ? t("connector.copied") : t("connector.copy")}
    </button>
  );
}

/** What is pasted as it is. */
function ToCopy({ text }: { text: string }) {
  const id = useId();
  return (
    <div className="connector-copy">
      <pre id={id} className="theme-prompt" dir="ltr">
        {text}
      </pre>
      <CopyButton text={text} className="secondary" describedBy={id} />
    </div>
  );
}

function Field({ label, value }: { label: string; value: string }) {
  const id = useId();
  return (
    <div>
      <dt id={id} className="muted">
        {label}
      </dt>
      <dd>
        <code dir="ltr" className="connector-path">
          {value}
        </code>
        <CopyButton text={value} className="link small" describedBy={id} />
      </dd>
    </div>
  );
}

// ---------------------------------------------------------------- What was asked

/** The calls shown before "Show all". */
const FIRST_CALLS = 20;

/** The tools whose calls are said in words; one the window does not know yet is shown by its name. */
const SAID_TOOLS = [
  "library_overview",
  "books_find",
  "book_get",
  "book_first_lines",
  "organize_batches",
  "organize_start",
  "organize_status",
  "organize_book",
  "organize_propose",
  "organize_ask_again",
  "rules_get",
  "rules_propose",
  "series_lists",
  "series_propose",
  "discover_get",
  "discover_propose",
  "theme_format",
  "themes_list",
  "theme_try",
  "theme_keep",
  "theme_drop",
  "layout_get",
  "layout_try",
  "layout_keep",
  "layout_drop",
];

function AskedToday({ on, hosts, calls, onStop }: { on: boolean; hosts: readonly ConnectorHost[]; calls: readonly ConnectorCall[]; onStop: () => void }) {
  const { t, i18n } = useTranslation();
  const [all, setAll] = useState(false);
  const clock = new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" });
  const at = (seconds: number) => clock.format(new Date(seconds * 1000));
  // newest first; two of the same second in the order they came
  const newest = calls
    .map((call, n) => ({ call, n }))
    .sort((a, b) => b.call.at - a.call.at || b.n - a.n)
    .slice(0, all ? undefined : FIRST_CALLS);
  return (
    <section className="panel settings" aria-labelledby="t-asked">
      <h2 id="t-asked">{t("connector.asked")}</h2>
      {on ? (
        <>
          {hosts.length ? (
            <ul className="connector-hosts" aria-label={t("connector.connected")}>
              {hosts.map((host, n) => (
                <li key={n}>
                  <span className="connector-dot" aria-hidden="true" />
                  <bdi>{host.name || t("connector.other")}</bdi>
                  <span className="muted">
                    {host.version ? <bdi>{host.version}</bdi> : null}
                    {host.version ? " · " : ""}
                    {t("connector.since", { time: at(host.since) })}
                  </span>
                </li>
              ))}
            </ul>
          ) : (
            <p className="muted">{t("connector.nobody")}</p>
          )}
          {hosts.length ? <p className="muted">{t("connector.saidName")}</p> : null}
          <div className="folder-actions">
            <button type="button" className="secondary" onClick={onStop}>
              {t("connector.stop")}
            </button>
          </div>
        </>
      ) : null}
      <h3 id="t-calls" className="settings-sub">
        {t("connector.today")}
      </h3>
      {calls.length ? (
        <ol className="connector-calls" aria-labelledby="t-calls">
          {newest.map(({ call, n }) => (
            <li key={`${call.at}-${n}`}>
              <time className="muted">{at(call.at)}</time>
              <span className="connector-call">
                {SAID_TOOLS.includes(call.tool) ? t(`connector.tools.${call.tool}`) : <code>{call.tool}</code>}
                {call.summary ? (
                  <>
                    {" "}
                    <bdi className="connector-about">{call.summary}</bdi>
                  </>
                ) : null}
              </span>
              {call.error ? (
                <span className="connector-refused">{t("connector.refused")}</span>
              ) : typeof call.books === "number" ? (
                <span className="muted">{t("count.books", { count: call.books })}</span>
              ) : null}
            </li>
          ))}
        </ol>
      ) : (
        <p className="muted">{t("connector.nothing")}</p>
      )}
      {newest.length < calls.length ? (
        <button type="button" className="link" onClick={() => setAll(true)}>
          {t("connector.showAll", { n: new Intl.NumberFormat(i18n.language).format(calls.length) })}
        </button>
      ) : null}
    </section>
  );
}
