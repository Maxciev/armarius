// On a book's page: the days it was finished, one for each time it was read to its end. A day is
// added or taken off by hand.

import { useState } from "react";
import { useTranslation } from "react-i18next";
import { dayText, daysWith, today } from "../readingLife";

interface Props {
  days: readonly string[];
  busy: boolean;
  onDays: (days: string[]) => void;
}

export function FinishedDays({ days, busy, onDays }: Props) {
  const { t, i18n } = useTranslation();
  const [adding, setAdding] = useState(false);
  const [day, setDay] = useState("");
  return (
    <div className="finished-days" role="group" aria-label={t("readingLife.finishedDays")}>
      <span className="finished-days-name">{t("readingLife.finished")}</span>
      {days.map((one, i) => {
        const said = dayText(one, i18n.language);
        return (
          <span key={`${one}-${i}`} className="finished-day">
            {said}
            <button type="button" className="finished-day-off" onClick={() => onDays(days.filter((_, n) => n !== i))} disabled={busy} aria-label={t("readingLife.removeDay", { day: said })}>
              <span aria-hidden="true">×</span>
            </button>
          </span>
        );
      })}
      {adding ? (
        <form
          className="finished-day-new"
          onSubmit={(e) => {
            e.preventDefault();
            if (!day) return;
            setAdding(false);
            setDay("");
            onDays(daysWith(days, null, day));
          }}
        >
          {/* eslint-disable-next-line jsx-a11y/no-autofocus -- the box opens at the user's own press */}
          <input type="date" max={today()} value={day} autoFocus aria-label={t("readingLife.whichDay")} onChange={(e) => setDay(e.currentTarget.value)} />
          <button type="submit" className="secondary" disabled={!day || busy}>
            {t("readingLife.addDay")}
          </button>
          <button type="button" className="link small" onClick={() => setAdding(false)}>
            {t("book.cancel")}
          </button>
        </form>
      ) : (
        <button type="button" className="link small" onClick={() => setAdding(true)} disabled={busy}>
          {t("readingLife.addDay")}
        </button>
      )}
    </div>
  );
}
