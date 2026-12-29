import { useTranslation } from "react-i18next";
import { TIMES, fitAfter, type BookLook, type PagesShown } from "../reading";
import { chord } from "../keys";
import type { Reader } from "./reader";

/** How a book shows its pages when nothing was chosen: an EPUB may say so, the others go by the window. */
function pagesOf({ own, view }: Reader): PagesShown {
  const said = view?.book?.rendition?.spread;
  return own.pages ?? (said === "none" ? "one" : said === "both" || said === "portrait" ? "two" : "auto");
}

/** In "Display", the pages of a book that do not flow (a comic, a PDF, an EPUB of pages): how many, which way, how large. Kept for this book alone. */
export function Pages({ reader }: { reader: Reader }) {
  const { t, i18n } = useTranslation();
  const { own, onOwn, rtl, view } = reader;
  const choose = (chosen: BookLook) => onOwn({ ...own, ...chosen });
  const pages = pagesOf(reader);
  const direction = rtl ? "rtl" : "ltr";
  /** How many times larger than the whole page; as wide as the window, only the engine knows. */
  const times = own.fit === "width" ? null : (own.fit ?? 1);
  const step = (by: 1 | -1) => choose({ fit: fitAfter(times ?? view?.renderer.times ?? 1, by) });
  return (
    <>
      <div className="reading-choice">
        <span className="foot-label">{t("reading.pages")}</span>
        <div className="chips" role="radiogroup" aria-label={t("reading.pages")}>
          {(["one", "two", "auto"] as const).map((shown) => (
            <button key={shown} type="button" role="radio" className="chip" aria-checked={pages === shown} onClick={() => choose({ pages: shown })}>
              {t({ one: "reading.onePage", two: "reading.twoPages", auto: "reading.display.pagesAuto" }[shown])}
            </button>
          ))}
        </div>
      </div>
      <div className="reading-choice">
        <span className="foot-label">{t("reading.display.direction")}</span>
        <div className="chips" role="radiogroup" aria-label={t("reading.display.direction")}>
          {(["ltr", "rtl"] as const).map((way) => (
            <button key={way} type="button" role="radio" className="chip" aria-checked={direction === way} onClick={() => choose({ direction: way })}>
              {t(`reading.display.${way}`)}
            </button>
          ))}
        </div>
      </div>
      <div className="reading-choice">
        <span className="foot-label">{t("reading.display.fit")}</span>
        <div className="chips" role="radiogroup" aria-label={t("reading.display.fit")}>
          <button type="button" role="radio" className="chip" aria-checked={!own.fit} title={chord(t, "ctrl", "0")} onClick={() => choose({ fit: undefined })}>
            {t("reading.display.fitPage")}
          </button>
          <button type="button" role="radio" className="chip" aria-checked={own.fit === "width"} onClick={() => choose({ fit: "width" })}>
            {t("reading.display.fitWidth")}
          </button>
        </div>
        <div className="reading-size">
          <button type="button" className="secondary" onClick={() => step(-1)} disabled={times === 1} aria-label={t("reading.smaller")} title={t("reading.smaller")}>
            <span aria-hidden="true">−</span>
          </button>
          <span aria-live="polite">{times === null ? "" : new Intl.NumberFormat(i18n.language, { style: "percent" }).format(times)}</span>
          <button type="button" className="secondary" onClick={() => step(1)} disabled={times === TIMES[TIMES.length - 1]} aria-label={t("reading.larger")} title={t("reading.larger")}>
            <span aria-hidden="true">+</span>
          </button>
        </div>
        <span className="muted small">{t("reading.sizeWheel")}</span>
      </div>
    </>
  );
}
