// The rating set in a form as on a book's page: five stars, a click on one sets it (session 61). "None"
// stands beside them, and, in the dialog of several books, "No change" before them.

import { useTranslation } from "react-i18next";

export function StarsChoice({
  value,
  onChange,
  labelledBy,
  unchanged = false,
  now = null,
}: {
  /** 0 for none, 1 to 5 stars, null for no change (several books only). */
  value: number | null;
  onChange: (value: number | null) => void;
  labelledBy: string;
  /** Offer "No change" (the dialog of several books): chosen while `value` is null. */
  unchanged?: boolean;
  /** The stars the books share now, drawn quieter while nothing is changed. */
  now?: number | null;
}) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  // the stars drawn: those chosen, else those the books have now
  const shown = value ?? now ?? 0;
  return (
    <div className="stars-choice" role="radiogroup" aria-labelledby={labelledBy}>
      {unchanged ? (
        <button type="button" role="radio" className="chip" aria-checked={value === null} onClick={() => onChange(null)}>
          {t("editMany.noChange")}
        </button>
      ) : null}
      <span className="book-rating">
        {[1, 2, 3, 4, 5].map((n) => (
          <button
            key={n}
            type="button"
            role="radio"
            className="book-star"
            aria-checked={value === n}
            aria-label={t("book.stars", { count: n, n: nf.format(n) })}
            title={t("book.stars", { count: n, n: nf.format(n) })}
            data-on={n <= shown || undefined}
            data-now={(value === null && n <= shown) || undefined}
            onClick={() => onChange(n)}
          >
            <span aria-hidden="true">{n <= shown ? "★" : "☆"}</span>
          </button>
        ))}
      </span>
      <button type="button" role="radio" className="chip" aria-checked={value === 0} onClick={() => onChange(0)}>
        {t("book.formRatingNone")}
      </button>
    </div>
  );
}
