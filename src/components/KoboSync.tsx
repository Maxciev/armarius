// A Kobo's own sync with Armarius (docs/NETWORK.md, decision 12), under its line in Settings ›
// E-readers: what it does and what it costs is said before it is turned on, since the Kobo no longer
// syncs with its maker's shop meanwhile. Turning it on or off writes the reader's settings file, so
// the reader is plugged in then; the shelf is changed without it.

import { useCallback, useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../library";
import { shelfNamed, type Shelf } from "../finding";
import { say, sayFailed } from "../messages";
import { readerLabel, type KnownReader } from "../readers";
import type { ServedState } from "../served";

/** The choice of the whole library: no shelf has an empty name for its file. */
const WHOLE = "";

/** An address only this computer reaches. */
const HERE_ONLY = /^http:\/\/(127\.|localhost|\[::1\])/;

export function KoboSync({ reader, onChanged }: { reader: KnownReader; onChanged: () => void }) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [shelves, setShelves] = useState<Shelf[] | null>(null);
  /** This computer's address for a device of the house; null when there is none, undefined until it is known. */
  const [address, setAddress] = useState<string | null>();
  const [chosen, setChosen] = useState(WHOLE);
  const [busy, setBusy] = useState(false);
  const on = !!reader.sync?.on;
  const shown = on || open;
  const shelf = on ? (reader.sync?.shelf ?? WHOLE) : chosen;

  useEffect(() => {
    if (!shown) return;
    let over = false;
    invoke<Shelf[]>("shelves")
      .then((found) => {
        if (!over) setShelves(found);
      })
      .catch((e) => {
        if (!over) sayFailed(t("said.shelvesNotRead"), e);
      });
    invoke<ServedState>("served_state")
      // (the address of this computer alone is of no use to a reader)
      .then((state) => {
        const [first] = state.addresses;
        if (!over) setAddress(state.listening && first && !HERE_ONLY.test(first) ? first : null);
      })
      .catch(() => {
        if (!over) setAddress(null);
      });
    return () => {
      over = true;
    };
  }, [shown, t]);

  const name = readerLabel(reader);
  const ask = useCallback(
    async (on: boolean, shelf: string, done?: string) => {
      setBusy(true);
      try {
        await invoke<KnownReader>("reader_sync", { key: reader.key, on, shelf: shelf || null });
        if (done) say(done);
        setOpen(false);
        onChanged();
      } catch (e) {
        sayFailed(errorMessage(e), undefined, { about: name });
      } finally {
        setBusy(false);
      }
    },
    [reader.key, name, onChanged],
  );

  const day = (iso: string) => new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium", timeStyle: "short" }).format(new Date(iso));
  const lost = !!shelf && !!shelves && !shelves.some((s) => s.id === shelf);
  return (
    <div className="kobo-sync" role="group" aria-labelledby={`${id}-title`}>
      <p>
        <span id={`${id}-title`} className="kobo-sync-title">
          {t("koboSync.title")}
        </span>{" "}
        {shown ? null : (
          <button type="button" className="link small" aria-describedby={`${id}-title`} onClick={() => setOpen(true)}>
            {t("koboSync.setUp")}
          </button>
        )}
      </p>
      {on ? <p className="muted">{reader.sync?.asked ? t("koboSync.asked", { when: day(reader.sync.asked) }) : t("koboSync.never")}</p> : null}
      {open && !on ? (
        <>
          <p>{t("koboSync.what")}</p>
          <ul className="muted">
            <li>{t("koboSync.shop")}</li>
            <li>{t("koboSync.account")}</li>
            <li>{t("koboSync.highlights")}</li>
            <li>{t("koboSync.twice")}</li>
            <li>{t("koboSync.file")}</li>
          </ul>
        </>
      ) : null}
      {shown ? (
        <>
          <label className="owner-field address-field">
            <span className="muted small">{t("koboSync.books")}</span>
            <select
              value={shelf}
              disabled={busy || !shelves}
              onChange={(e) => {
                const next = e.currentTarget.value;
                if (on) void ask(true, next);
                else setChosen(next);
              }}
            >
              <option value={WHOLE}>{t("koboSync.whole")}</option>
              {lost ? <option value={shelf}>{t("koboSync.gone")}</option> : null}
              {(shelves ?? []).map((s) => {
                const { name } = shelfNamed(s, t);
                return (
                  <option key={s.id} value={s.id}>
                    {name}
                  </option>
                );
              })}
            </select>
          </label>
          <p className="muted">{t("koboSync.leaves", { toRead: t("readingLife.toRead") })}</p>
          {address === undefined ? null : address === null ? (
            <p className="banner banner-warn" role="status">
              {errorMessage({ code: "servedOff", detail: "" })}
            </p>
          ) : (
            <p className="muted">{t("koboSync.address", { address })}</p>
          )}
          <p className="muted">{t("koboSync.plug")}</p>
          <div className="rule-actions">
            {on ? (
              <>
                <button type="button" className="secondary" disabled={busy || !address} onClick={() => void ask(true, shelf, t("koboSync.renewed", { reader: name }))}>
                  {t("koboSync.renew")}
                </button>
                <button type="button" className="secondary" disabled={busy} onClick={() => void ask(false, WHOLE, t("koboSync.saidOff", { reader: name }))}>
                  {t("koboSync.turnOff")}
                </button>
              </>
            ) : (
              <>
                <button type="button" className="secondary" disabled={busy || !address} onClick={() => void ask(true, chosen, t("koboSync.saidOn", { reader: name }))}>
                  {t("koboSync.turnOn")}
                </button>
                <button type="button" className="link" onClick={() => setOpen(false)}>
                  {t("book.cancel")}
                </button>
              </>
            )}
          </div>
        </>
      ) : null}
    </div>
  );
}
