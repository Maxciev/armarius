import { invoke } from "@tauri-apps/api/core";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import i18n from "i18next";
import { say, sayFailed } from "../messages";

/** The numbers offered; the library's own is added when it is another. */
const CHOICES = [5, 10, 20, 50, 100];

/**
 * How many earlier versions of its card (`history/`) each book keeps, in "My library". The number
 * is the library's, in its `armarius.json`, the same on every device. A lower number takes nothing
 * away now: each book's oldest versions go at its next change, which is said before it is set.
 */
export function HistoryKept() {
  const {
    t,
    i18n: { language },
  } = useTranslation();
  const id = useId();
  const [kept, setKept] = useState<number | null>(null);
  const [chosen, setChosen] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const nf = new Intl.NumberFormat(language);

  useEffect(() => {
    invoke<number>("library_history_kept").then(
      (n) => {
        setKept(n);
        setChosen(n);
      },
      (e) => sayFailed(i18n.t("history.notRead"), e),
    );
  }, []);

  if (kept === null || chosen === null) return null;
  const choices = CHOICES.includes(kept) ? CHOICES : [...CHOICES, kept].sort((a, b) => a - b);
  const apply = async () => {
    setBusy(true);
    try {
      const now = await invoke<number>("library_history_set", { kept: chosen });
      setKept(now);
      setChosen(now);
      say(t("history.set", { n: nf.format(now) }));
    } catch (e) {
      sayFailed(t("history.notSet"), e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="found" aria-labelledby={`${id}-t`}>
      <h3 id={`${id}-t`}>{t("history.title")}</h3>
      <p className="muted">{t("history.hint")}</p>
      <div className="history-kept">
        <label>
          {t("history.label")}{" "}
          <select value={chosen} onChange={(e) => setChosen(Number(e.currentTarget.value))} aria-describedby={chosen < kept ? `${id}-lower` : undefined}>
            {choices.map((n) => (
              <option key={n} value={n}>
                {nf.format(n)}
              </option>
            ))}
          </select>
        </label>
        <button type="button" className="secondary" disabled={busy || chosen === kept} onClick={() => void apply()}>
          {t("history.apply", { n: nf.format(chosen) })}
        </button>
      </div>
      {chosen < kept ? (
        <p id={`${id}-lower`} className="muted">
          {t("history.lower", { n: nf.format(chosen) })}
        </p>
      ) : null}
    </section>
  );
}
