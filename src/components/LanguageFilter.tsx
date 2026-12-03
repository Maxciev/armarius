import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { NO_LANGUAGE, type LanguageCount } from "../library";
import { languageName } from "../sorting";
import { OVER } from "../popover";

/**
 * The "Language" button of the library: it opens a short menu of the languages found
 * in the library, each with its number of books. The chosen one shows on the button,
 * with a ✕ that brings every language back.
 */
export function LanguageFilter({ counts, value, onChange }: { counts: LanguageCount[]; value: string | null; onChange: (code: string | null) => void }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const outside = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", outside);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("mousedown", outside);
      document.removeEventListener("keydown", escape);
    };
  }, [open]);

  // a label, so a capital first letter even where language names take none ("anglais" → "Anglais")
  const name = (code: string) => {
    if (code === NO_LANGUAGE) return t("library.noLanguage");
    const text = languageName(code);
    return text.charAt(0).toLocaleUpperCase(i18n.language) + text.slice(1);
  };
  const number = new Intl.NumberFormat(i18n.language);
  const pick = (code: string | null) => {
    onChange(code);
    setOpen(false);
  };

  return (
    <div className="chips language-filter" ref={box} role="group" aria-label={t("library.language")}>
      <button type="button" className="chip" aria-pressed={value !== null} aria-haspopup="true" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <bdi>{value === null ? t("library.language") : name(value)}</bdi>
        <span aria-hidden="true">▾</span>
      </button>
      {value === null ? null : (
        <button type="button" className="chip" title={t("library.allLanguages")} aria-label={t("library.allLanguages")} onClick={() => pick(null)}>
          ✕
        </button>
      )}
      {open ? (
        <div className="language-menu" {...OVER}>
          <button type="button" aria-pressed={value === null} onClick={() => pick(null)}>
            <span>{t("library.allLanguages")}</span>
          </button>
          {counts.map((c) => (
            <button key={c.code} type="button" aria-pressed={value === c.code} onClick={() => pick(c.code)}>
              <bdi>{name(c.code)}</bdi>
              <span className="muted">{number.format(c.count)}</span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
