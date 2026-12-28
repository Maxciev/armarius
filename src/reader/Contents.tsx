import { useTranslation } from "react-i18next";
import type { TocItem } from "../vendor/foliate-js/view.js";
import type { Reader } from "./reader";

/** The panel "Contents": the book's chapters; one pressed is gone to, and the panel closes. */
export default function Contents({ reader }: { reader: Reader }) {
  const { t } = useTranslation();
  const goTo = (item: TocItem) => {
    reader.open(null);
    void reader.goTo(item.href);
  };
  const contents = (items: TocItem[], depth: number) => (
    <ul className={depth ? "reading-toc reading-toc-sub" : "reading-toc"}>
      {items.map((item, n) => (
        <li key={`${depth}-${n}-${item.href}`}>
          <button type="button" className="reading-toc-item" aria-current={item.href === reader.at.href ? "true" : undefined} onClick={() => goTo(item)}>
            <bdi>{item.label?.trim() || "—"}</bdi>
          </button>
          {item.subitems?.length ? contents(item.subitems, depth + 1) : null}
        </li>
      ))}
    </ul>
  );
  return reader.toc.length ? contents(reader.toc, 0) : <p className="muted">{t("reading.noContents")}</p>;
}
