import { useCallback, useEffect, useId, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { inOrder } from "../inOrder";
import { isolated } from "../languages";
import { errorMessage } from "../library";
import type { ConnectorCall, OrganizeRules as Rules, RuleWaiting } from "../types";

/** Each change is made on the rules as the one before left them. */
const inTurn = inOrder();

/** A series' other name, being added or changed: `was` is the name the rule was kept under. */
interface Typed {
  was: string | null;
  from: string;
  to: string;
}
const NOTHING: Typed = { was: null, from: "", to: "" };

const plain = (text: string) => text.trim().replace(/\s+/g, " ");

/** The name that already has a rule, when `from` → `to` cannot stand beside the others: a name is
 * sent to one other only, and never to one that is itself sent elsewhere. */
function taken(aliases: Record<string, string>, { was, from, to }: Typed): string | null {
  const others = Object.entries(aliases).filter(([name]) => name !== was);
  if (others.some(([name, kept]) => name === from || kept === from)) return from;
  return others.some(([name]) => name === to) ? to : null;
}

/**
 * The user's own rules for "To organize", in "My library": the other names of a series, the tags
 * never replaced, the sagas whose order they kept (each forgotten by a button), and the rules an
 * assistant proposed, which wait for their word. They are kept with
 * the library (`.armarius/rules.json`), each change saved as it is made; no book changes.
 */
export function OrganizeRules() {
  const { t, i18n } = useTranslation();
  // (a sentence in Arabic about a series in French keeps its own order)
  const named = (name: string) => (i18n.dir() === "rtl" ? isolated(name) : name);
  const id = useId();
  const [rules, setRules] = useState<Rules | null>(null);
  const [waiting, setWaiting] = useState<RuleWaiting[]>([]);
  const [error, setError] = useState<{ said: string; why: unknown } | null>(null);
  const [busy, setBusy] = useState(false);
  const [typed, setTyped] = useState<Typed>(NOTHING);
  const [tag, setTag] = useState("");

  const read = useCallback(
    () =>
      inTurn(() => Promise.all([invoke<Rules>("rules_get"), invoke<RuleWaiting[]>("rules_waiting")])).then(
        ([now, wait]) => {
          setRules(now);
          setWaiting(wait);
        },
        (why) => setError({ said: i18n.t("rules.notRead"), why }),
      ),
    [i18n],
  );
  useEffect(() => {
    void read();
    // (an assistant proposes one while this is shown)
    const listening = listen<ConnectorCall>("connector-call", (e) => {
      if (e.payload.tool === "rules_propose") void read();
    });
    return () => void listening.then((stop) => stop());
  }, [read]);

  /** Runs one change; the rules as the Rust side keeps them after it, or null when it failed. */
  const change = async (what: () => Promise<Rules>): Promise<Rules | null> => {
    setError(null);
    setBusy(true);
    try {
      const now = await inTurn(what);
      setRules(now);
      return now;
    } catch (why) {
      setError({ said: t("rules.notSaved"), why });
      return null;
    } finally {
      setBusy(false);
    }
  };
  // (what else the rules hold goes back as it came)
  const keep = (next: Partial<Rules>) => change(() => invoke<Rules>("rules_set", { rules: { ...rules, ...next } }));

  const settle = async (rule: RuleWaiting, kept: boolean) => {
    if (await change(() => invoke<Rules>("rules_settle", { id: rule.id, keep: kept }))) setWaiting((all) => all.filter((w) => w.id !== rule.id));
    // (answered from another window, or its file changed: what waits now is read again)
    else await inTurn(() => invoke<RuleWaiting[]>("rules_waiting")).then(setWaiting, () => {});
  };

  const failed = error ? (
    <p className="banner banner-error" role="alert">
      {error.said} {errorMessage(error.why)}
    </p>
  ) : null;
  if (!rules)
    return failed ? (
      <section className="found" aria-labelledby={`${id}-t`}>
        <h3 id={`${id}-t`}>{t("rules.title")}</h3>
        {failed}
      </section>
    ) : null;

  const aliases = rules.seriesAliases;
  const without = (name: string | null) => Object.fromEntries(Object.entries(aliases).filter(([from]) => from !== name));
  const asked: Typed = { ...typed, from: plain(typed.from), to: plain(typed.to) };
  const clash = asked.from ? taken(aliases, asked) : null;
  const ready = !!asked.from && !!asked.to && asked.from !== asked.to && !clash;
  const saveName = async (e: FormEvent) => {
    e.preventDefault();
    if (ready && !busy && (await keep({ seriesAliases: { ...without(asked.was), [asked.from]: asked.to } }))) setTyped(NOTHING);
  };
  const saveTag = async (e: FormEvent) => {
    e.preventDefault();
    const name = plain(tag);
    if (name && !busy && (await keep({ tagsProtected: [...rules.tagsProtected.filter((x) => x !== name), name] }))) setTag("");
  };
  const sagas = Object.entries(rules.sagas ?? {}).sort(([a], [b]) => a.localeCompare(b, i18n.language));
  const names = Object.entries(aliases).sort(([a], [b]) => a.localeCompare(b, i18n.language));

  return (
    <section className="found" aria-labelledby={`${id}-t`}>
      <h3 id={`${id}-t`}>{t("rules.title")}</h3>
      <p className="muted">{t("rules.hint")}</p>
      {failed}
      {waiting.length ? (
        <div className="found" role="group" aria-labelledby={`${id}-w`}>
          <h4 id={`${id}-w`}>{t("rules.waiting")}</h4>
          <ul className="found-list">
            {waiting.map((w) => {
              const says = w.rule.kind === "seriesAlias" ? t("rules.aliasSays", { from: named(w.rule.from), to: named(w.rule.to) }) : t("rules.tagSays", { tag: named(w.rule.tag) });
              return (
                <li key={w.id} className="bin-item">
                  <div>
                    <span>{says}</span>
                    {w.reason ? (
                      <span className="rule-reason small muted" dir="auto">
                        {w.reason}
                      </span>
                    ) : null}
                  </div>
                  <span className="rule-actions">
                    <button type="button" className="secondary" aria-label={`${t("rules.keep")} · ${says}`} disabled={busy} onClick={() => void settle(w, true)}>
                      {t("rules.keep")}
                    </button>
                    <button type="button" className="secondary" aria-label={`${t("rules.drop")} · ${says}`} disabled={busy} onClick={() => void settle(w, false)}>
                      {t("rules.drop")}
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        </div>
      ) : null}
      <h4 id={`${id}-s`} className="rule-kind">
        {t("rules.series")}
      </h4>
      <p className="muted">{t("rules.seriesHint")}</p>
      {names.length ? (
        <ul className="found-list rule-list" aria-labelledby={`${id}-s`}>
          {names.map(([from, to]) => (
            <li key={from} className="bin-item">
              <div>
                <span>{t("rules.aliasSays", { from: named(from), to: named(to) })}</span>
              </div>
              <span className="rule-actions">
                <button type="button" className="link" aria-label={`${t("mail.change")} · ${from}`} disabled={busy} onClick={() => setTyped({ was: from, from, to })}>
                  {t("mail.change")}
                </button>
                <button
                  type="button"
                  className="link"
                  aria-label={`${t("settings.remove")} · ${from}`}
                  disabled={busy}
                  onClick={() => {
                    if (typed.was === from) setTyped(NOTHING);
                    void keep({ seriesAliases: without(from) });
                  }}
                >
                  {t("settings.remove")}
                </button>
              </span>
            </li>
          ))}
        </ul>
      ) : null}
      <form className="key-form rule-form" onSubmit={(e) => void saveName(e)}>
        <label>
          {t("rules.from")}
          <input
            type="text"
            dir="auto"
            maxLength={200}
            value={typed.from}
            aria-invalid={clash ? true : undefined}
            aria-describedby={clash ? `${id}-clash` : undefined}
            onChange={(e) => setTyped({ ...typed, from: e.currentTarget.value })}
          />
        </label>
        <label>
          {t("rules.to")}
          <input type="text" dir="auto" maxLength={200} value={typed.to} onChange={(e) => setTyped({ ...typed, to: e.currentTarget.value })} />
        </label>
        <span className="rule-actions">
          <button type="submit" className="secondary" disabled={!ready || busy}>
            {typed.was === null ? t("mail.add") : t("book.save")}
          </button>
          {typed.was === null ? null : (
            <button type="button" className="link" onClick={() => setTyped(NOTHING)}>
              {t("book.cancel")}
            </button>
          )}
        </span>
      </form>
      {clash ? (
        <p id={`${id}-clash`} className="own-error small" role="status">
          {t("rules.taken", { name: clash })}
        </p>
      ) : null}
      <h4 id={`${id}-g`} className="rule-kind">
        {t("rules.tags")}
      </h4>
      <p className="muted">{t("rules.tagsHint")}</p>
      {rules.tagsProtected.length ? (
        <ul className="rule-tags" aria-labelledby={`${id}-g`}>
          {rules.tagsProtected.map((name) => (
            <li key={name} className="pill">
              <bdi>{name}</bdi>
              <button
                type="button"
                className="link"
                aria-label={`${t("settings.remove")} · ${name}`}
                disabled={busy}
                onClick={() => void keep({ tagsProtected: rules.tagsProtected.filter((x) => x !== name) })}
              >
                <span aria-hidden="true">×</span>
              </button>
            </li>
          ))}
        </ul>
      ) : null}
      <form className="key-form rule-form" onSubmit={(e) => void saveTag(e)}>
        <label>
          {t("rules.tag")}
          <input type="text" dir="auto" maxLength={60} value={tag} onChange={(e) => setTag(e.currentTarget.value)} />
        </label>
        <button type="submit" className="secondary" disabled={!plain(tag) || busy}>
          {t("mail.add")}
        </button>
      </form>
      {sagas.length ? (
        <>
          <h4 id={`${id}-o`} className="rule-kind">
            {t("rules.sagas")}
          </h4>
          <p className="muted">{t("rules.sagasHint")}</p>
          <ul className="found-list rule-list" aria-labelledby={`${id}-o`}>
            {sagas.map(([name, order]) => (
              <li key={name} className="bin-item">
                <div>
                  <strong>
                    <bdi>{name}</bdi>
                  </strong>
                  <span className="rule-reason small muted">{t(`order.numbers.${order.numbers}`)}</span>
                </div>
                <button
                  type="button"
                  className="link"
                  aria-label={`${t("sort.forget")} · ${name}`}
                  disabled={busy}
                  onClick={() => void keep({ sagas: Object.fromEntries(sagas.filter(([other]) => other !== name)) })}
                >
                  {t("sort.forget")}
                </button>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </section>
  );
}
