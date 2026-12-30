// "You might like", at the foot of "Missing books" (docs/CONNECTOR.md): books the library does not
// have, proposed by the assistant the user connected and checked by Armarius. The box asks the
// assistant nothing: it gives a request to copy into it, and shows what came of it.

import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Discovered, Settings, Suggestion } from "../types";
import type { SeriesBuyInfo } from "../buyContext";
import { useConnector } from "../connector";
import { confirmFirst } from "../dialogs";
import { discoverPrompt } from "../discover";
import { fmtIndex, normalize } from "../library";
import { sayAgain, say, sayFailed } from "../messages";
import { normalizeLanguage } from "../metadata/languages";
import { sourceLabel } from "../releases";
import { BuyPanel } from "./BuyPanel";

interface Props {
  settings: Settings | null;
  /** The words of the search, normalized: only the books they name are shown. */
  words: readonly string[];
  onOpenAssistant: () => void;
  onOpenBook: (id: number) => void;
}

/**
 * What was proposed, asked again each time the Rust side says it changed; null until it is known.
 * `there`: the settings are read, and name the area (an Armarius whose Rust side does not is asked nothing).
 */
function useDiscovered(there: boolean) {
  const { t } = useTranslation();
  const [found, setFound] = useState<Discovered | null>(null);
  /** The answer awaited last: one to a question before it is dropped. */
  const asked = useRef(0);
  const ask = useCallback(async (command: string, args?: Record<string, unknown>) => {
    const mine = ++asked.current;
    const answer = await invoke<Discovered>(command, args);
    if (mine === asked.current) setFound(answer);
  }, []);
  useEffect(() => {
    if (!there) return;
    const read = () =>
      ask("discover_list").then(
        () => sayAgain("discover"),
        (e) => sayFailed(t("discover.notRead"), e, { once: "discover" }),
      );
    const listening = listen("discover-changed", () => void read());
    // (asked once the window listens: a change in between is not lost)
    void listening.catch(() => {}).then(read);
    return () => void listening.then((stop) => stop()).catch(() => {});
  }, [there, ask, t]);
  return { found, ask };
}

export function Discover({ settings, words, onOpenAssistant, onOpenBook }: Props) {
  const { t } = useTranslation();
  const connector = settings?.connector;
  const on = !!connector?.on && !!connector.areas.discover;
  const connected = !!useConnector()?.hosts.length;
  const { found, ask } = useDiscovered(connector?.areas.discover !== undefined);
  const head = useRef<HTMLHeadingElement>(null);

  const all = found?.suggestions ?? [];
  const shown = all.filter((book) => {
    const hay = normalize([book.title, ...book.authors, book.series ?? ""].join(" "));
    return words.every((word) => hay.includes(word));
  });

  const change = async (command: string, args?: Record<string, unknown>) => {
    try {
      await ask(command, args);
    } catch (e) {
      sayFailed(t("discover.notChanged"), e);
      return false;
    }
    // (the button pressed is gone with its book: the keyboard stays in the box)
    head.current?.focus({ preventScroll: true });
    return true;
  };
  const notForMe = async (book: Suggestion) => {
    if (await change("discover_not_for_me", { id: book.id })) say(t("discover.notForMeDone", { title: book.title }), { about: book.title });
  };
  const forget = async () => {
    if (await confirmFirst(t("discover.forgetConfirm"), { yes: t("discover.forget") })) await change("discover_forget");
  };

  const toSettings = (
    <button type="button" className="secondary" onClick={onOpenAssistant}>
      {t("nav.settings")} › {t("settings.parts.assistant")}
    </button>
  );
  return (
    <section className="panel working discover" aria-labelledby="t-discover">
      <div className="panel-head">
        <h2 id="t-discover" ref={head} tabIndex={-1}>
          {t("discover.title")}
        </h2>
        {all.length ? (
          <button type="button" className="link small" onClick={() => void forget()}>
            {t("discover.forget")}
          </button>
        ) : null}
      </div>
      <p className="muted">{t("discover.what")}</p>
      {/* (nothing is said of the connector before the settings are read) */}
      {!settings ? null : (
        <div className="discover-ask">
          {!on ? (
            <>
              <p>{t("discover.off", { area: t("connector.areas.discover") })}</p>
              {toSettings}
            </>
          ) : !connected ? (
            <>
              <p>{t("discover.nobody")}</p>
              {toSettings}
            </>
          ) : (
            <Request />
          )}
        </div>
      )}
      {found?.checking ? (
        <p className="muted">
          {/* (the number alone is said again as it goes down) */}
          <span role="status">{t("discover.checking", { n: found.checking })}</span> · {t("discover.slow")}
        </p>
      ) : null}
      {shown.length ? (
        <ul className="volumes">
          {shown.map((book) => (
            <SuggestionRow key={book.id} book={book} onOpenBook={onOpenBook} onNotForMe={() => void notForMe(book)} />
          ))}
        </ul>
      ) : null}
    </section>
  );
}

/** What is copied into the assistant, and where it goes. */
function Request() {
  const { t, i18n } = useTranslation();
  const [copied, setCopied] = useState(false);
  const id = useId();
  const copy = () =>
    navigator.clipboard.writeText(discoverPrompt(i18n.language)).then(
      () => setCopied(true),
      (e) => sayFailed(t("said.notCopied"), e),
    );
  return (
    <>
      <p id={id}>{t("discover.paste")}</p>
      <button type="button" className="primary" aria-describedby={id} onClick={() => void copy()}>
        {copied ? t("discover.copied") : t("discover.copy")}
      </button>
    </>
  );
}

/** The year alone, of a year or of a date; one before our era keeps all its figures ("-1200"). */
const yearOf = (published: Suggestion["published"]) => /^-?\d{1,4}/.exec(String(published ?? ""))?.[0] ?? "";

/** One book proposed, drawn as a missing volume (`VolumeRow`), with why it is. */
function SuggestionRow({ book, onOpenBook, onNotForMe }: { book: Suggestion; onOpenBook: (id: number) => void; onNotForMe: () => void }) {
  const { t } = useTranslation();
  const [buying, setBuying] = useState(false);
  const title = useId();
  const known: SeriesBuyInfo = useMemo(() => ({ authors: book.authors, language: normalizeLanguage(book.language) }), [book.authors, book.language]);
  const number = fmtIndex(book.seriesIndex);
  const facts = [book.authors.join(", "), book.series ? `${book.series}${number ? ` ${number}` : ""}` : "", yearOf(book.published), book.publisher ?? ""].filter(Boolean);
  return (
    <li className="volume">
      <div className="volume-line">
        <span className="volume-main">
          <span id={title} className="volume-title">
            <bdi>{book.title}</bdi>
          </span>
          <span className="volume-meta">
            {facts.map((fact, n) => (
              <span key={n}>
                {n ? " · " : ""}
                <bdi>{fact}</bdi>
              </span>
            ))}
          </span>
        </span>
        <span className="volume-actions">
          <button type="button" className="secondary" aria-expanded={buying} aria-describedby={title} onClick={() => setBuying(!buying)}>
            {buying ? t("buy.close") : t("buy.open")}
          </button>
          <button type="button" className="link small" aria-describedby={title} onClick={onNotForMe}>
            {t("discover.notForMe")}
          </button>
        </span>
      </div>
      <div className="discover-why">
        {/* the assistant's own words, as text and marked as its own */}
        <p>
          <bdi>{book.reason}</bdi>
        </p>
        <p className="volume-meta">
          {book.by ? t("discover.by", { name: book.by }) : t("discover.bySomeone")}
          {book.source ? ` · ${t("discover.found", { source: sourceLabel(book.source) })}` : null}
        </p>
        {book.because.length ? (
          <p className="volume-meta">
            {t("discover.because")}{" "}
            {book.because.map((one, n) => (
              <span key={one.id}>
                {n ? " · " : ""}
                <button type="button" className="link" onClick={() => onOpenBook(one.id)}>
                  <bdi>{one.title}</bdi>
                </button>
              </span>
            ))}
          </p>
        ) : null}
      </div>
      {buying ? <BuyPanel volume={book} known={known} /> : null}
    </li>
  );
}
