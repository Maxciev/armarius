import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Reader } from "./reader";

/** The foot of the page: the chapter, the slider that goes through the book, the page and the part read. */
export function Foot({ reader }: { reader: Reader }) {
  const { t, i18n } = useTranslation();
  const { at, fixed, look, ready, goTo } = reader;
  /** The place the slider is moved to, until the book is there. */
  const [seek, setSeek] = useState<number | null>(null);
  const seeking = useRef<number | undefined>(undefined);

  const percent = new Intl.NumberFormat(i18n.language, { style: "percent" }).format(seek ?? at.fraction);
  // a comic names its pages after their files: their number says more
  const nf = new Intl.NumberFormat(i18n.language);
  const where = fixed && at.page ? `${nf.format(at.page[0])}${at.pageTo ? `–${nf.format(at.pageTo)}` : ""} / ${nf.format(at.page[1])}` : at.label;
  const counted = fixed || seek !== null ? undefined : look.numbers === "chapter" ? (at.ofChapter ?? at.ofBook) : at.ofBook;
  const pageText = !counted ? "" : t(look.numbers === "chapter" && at.ofChapter ? "reading.pageOfChapter" : "reading.pageOf", { page: nf.format(counted[0]), total: nf.format(counted[1]) });

  return (
    <footer className="reading-foot">
      <span className="reading-chapter muted small">
        <bdi>{where}</bdi>
      </span>
      <input
        type="range"
        className="reading-progress"
        min={0}
        max={1000}
        value={Math.round((seek ?? at.fraction) * 1000)}
        aria-label={t("reading.position")}
        aria-valuetext={percent}
        disabled={!ready}
        onChange={(e) => {
          const to = Number(e.currentTarget.value) / 1000;
          setSeek(to);
          window.clearTimeout(seeking.current);
          seeking.current = window.setTimeout(() => void goTo({ fraction: to }).finally(() => setSeek(null)), 180);
        }}
      />
      <span className="reading-percent small">{pageText ? `${pageText} · ${percent}` : percent}</span>
    </footer>
  );
}
