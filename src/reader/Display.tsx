import { useTranslation } from "react-i18next";
import { FONT_FACES, fontsFor, MARGINS, PAPERS, SIZE_MAX, SIZE_MIN, SIZE_STEP, SPACINGS } from "../reading";
import { bookLanguageKeys } from "../library";
import { languageName } from "../sorting";
import { OwnFont } from "./OwnFont";
import { Pages } from "./Pages";
import type { Reader } from "./reader";
import { canSpeak, VOICES, voicesFor } from "./voices";

/** The panel "Display": the paper; for a book of pages, how they are shown (`Pages.tsx`); and for a book whose pages flow, the text and the white around it. */
export default function Display({ reader }: { reader: Reader }) {
  const { t, i18n } = useTranslation();
  const { look, onLook, fixed, book, kept } = reader;
  const silent = !fixed && !!kept[VOICES] && !voicesFor(book, kept[VOICES]).length;
  const scrolled = look.flow === "scrolled";
  const size = new Intl.NumberFormat(i18n.language, { style: "percent" }).format(look.size / 100);
  return (
    <>
      <div className="reading-choice">
        <span className="foot-label">{t("reading.paper")}</span>
        <div className="chips" role="radiogroup" aria-label={t("reading.paper")}>
          {PAPERS.map((paper) => (
            <button key={paper} type="button" role="radio" className="chip" aria-checked={look.paper === paper} onClick={() => onLook({ ...look, paper })}>
              {t(`reading.papers.${paper}`)}
            </button>
          ))}
        </div>
      </div>
      {fixed ? (
        <>
          <Pages reader={reader} />
          <p className="muted small">{t("reading.fixedNote")}</p>
        </>
      ) : (
        <>
          <div className="reading-choice">
            <span className="foot-label">{t("reading.size")}</span>
            <div className="reading-size">
              <button
                type="button"
                className="secondary"
                onClick={() => onLook({ ...look, size: look.size - SIZE_STEP })}
                disabled={look.size <= SIZE_MIN}
                aria-label={t("reading.smaller")}
                title={t("reading.smaller")}
              >
                <span aria-hidden="true">A−</span>
              </button>
              <span aria-live="polite">{size}</span>
              <button
                type="button"
                className="secondary"
                onClick={() => onLook({ ...look, size: look.size + SIZE_STEP })}
                disabled={look.size >= SIZE_MAX}
                aria-label={t("reading.larger")}
                title={t("reading.larger")}
              >
                <span aria-hidden="true">A+</span>
              </button>
            </div>
            <span className="muted small">{t("reading.sizeWheel")}</span>
          </div>
          <div className="reading-choice">
            <span className="foot-label">{t("reading.margins")}</span>
            <div className="chips" role="radiogroup" aria-label={t("reading.margins")}>
              {MARGINS.map((margins) => (
                <button key={margins} type="button" role="radio" className="chip" aria-checked={look.margins === margins} onClick={() => onLook({ ...look, margins })}>
                  {t(`reading.marginsOf.${margins}`)}
                </button>
              ))}
            </div>
          </div>
          <div className="reading-choice">
            <span className="foot-label">{t("reading.spacing")}</span>
            <div className="chips" role="radiogroup" aria-label={t("reading.spacing")}>
              {SPACINGS.map((spacing) => (
                <button key={spacing} type="button" role="radio" className="chip" aria-checked={look.spacing === spacing} onClick={() => onLook({ ...look, spacing })}>
                  {t(`reading.spacingOf.${spacing}`)}
                </button>
              ))}
            </div>
          </div>
          <div className="reading-choice">
            <span className="foot-label">{t("reading.font")}</span>
            <div className="chips" role="radiogroup" aria-label={t("reading.font")}>
              {fontsFor(look, book, i18n.language).map((font) => (
                <button
                  key={font}
                  type="button"
                  role="radio"
                  className="chip"
                  aria-checked={look.font === font}
                  onClick={() => onLook({ ...look, font })}
                  style={font === "book" || font === "own" ? undefined : { fontFamily: FONT_FACES[font].stack }}
                >
                  {font === "book" ? t("reading.fonts.book") : font === "own" ? t("reading.display.ownFont") : FONT_FACES[font].name}
                </button>
              ))}
            </div>
            {look.font === "own" ? <OwnFont look={look} onLook={onLook} /> : null}
          </div>
          <div className="reading-choice">
            <span className="foot-label">{t("reading.display.alignment")}</span>
            <div className="chips" role="radiogroup" aria-label={t("reading.display.alignment")}>
              {[true, false].map((justify) => (
                <button key={String(justify)} type="button" role="radio" className="chip" aria-checked={look.justify === justify} onClick={() => onLook({ ...look, justify })}>
                  {t(justify ? "reading.display.justified" : "reading.display.ragged")}
                </button>
              ))}
            </div>
          </div>
          <div className="reading-choice">
            <span className="foot-label">{t("reading.pageNumbers")}</span>
            <div className="chips" role="radiogroup" aria-label={t("reading.pageNumbers")}>
              {(["book", "chapter"] as const).map((numbers) => (
                <button key={numbers} type="button" role="radio" className="chip" aria-checked={look.numbers === numbers} onClick={() => onLook({ ...look, numbers })}>
                  {t(numbers === "book" ? "reading.numbersBook" : "reading.numbersChapter")}
                </button>
              ))}
            </div>
          </div>
          <div className="reading-choice">
            <span className="foot-label">{t("reading.pages")}</span>
            <div className="chips" role="radiogroup" aria-label={t("reading.pages")}>
              {([1, 2] as const).map((pages) => (
                <button key={pages} type="button" role="radio" className="chip" aria-checked={!scrolled && look.pages === pages} onClick={() => onLook({ ...look, flow: "pages", pages })}>
                  {t(pages === 1 ? "reading.onePage" : "reading.twoPages")}
                </button>
              ))}
              <button type="button" role="radio" className="chip" aria-checked={scrolled} onClick={() => onLook({ ...look, flow: "scrolled" })}>
                {t("reading.display.scrolled")}
              </button>
            </div>
          </div>
          {silent ? <p className="muted small">{canSpeak() ? t("reading.aloud.noVoice", { language: bookLanguageKeys(book).map(languageName).join(", ") }) : t("reading.aloud.noSpeech")}</p> : null}
        </>
      )}
    </>
  );
}
