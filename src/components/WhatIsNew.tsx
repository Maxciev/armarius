// "What is new" (see `whatIsNew.ts`): the version's lines where the messages are, at the bottom of
// the page, once after an update, until closed; and the same lines again in Settings › About.

import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useLines } from "../whatIsNew";

function Lines({ lines }: { lines: string[] }) {
  return (
    <ul className="whats-new-lines">
      {lines.map((line) => (
        // (the English lines in a language written right to left keep their own direction)
        <li key={line} dir="auto">
          {line}
        </li>
      ))}
    </ul>
  );
}

/** What this version brings, at the bottom of the page, closed by its cross. */
export function WhatIsNewCard({ version, onClose }: { version: string; onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const lines = useLines(version, i18n.language);
  if (!lines) return null;
  return (
    <section className="whats-new" aria-labelledby="whats-new-title">
      <div className="whats-new-head">
        <h2 id="whats-new-title">{t("update.newTitle", { version })}</h2>
        <button type="button" className="toast-close" onClick={onClose} aria-label={t("add.close")} title={t("add.close")}>
          <span aria-hidden="true">×</span>
        </button>
      </div>
      <Lines lines={lines} />
    </section>
  );
}

/** In Settings › About, under the running version: its lines, shown when asked. */
export function WhatIsNewAgain({ version }: { version: string }) {
  const { t, i18n } = useTranslation();
  const lines = useLines(version, i18n.language);
  const [open, setOpen] = useState(false);
  if (!lines) return null;
  return (
    <div className="whats-new-again">
      <button type="button" className="link" aria-expanded={open} aria-controls="whats-new-again" onClick={() => setOpen(!open)}>
        {t("update.newAgain", { version })}
      </button>
      {open ? (
        <div id="whats-new-again">
          <Lines lines={lines} />
        </div>
      ) : null}
    </div>
  );
}
