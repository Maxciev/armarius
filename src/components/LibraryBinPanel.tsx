import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import i18n from "i18next";
import { confirmFirst } from "../dialogs";
import { fmtBytes } from "../library";
import { say, sayFailed } from "../messages";
import { LIBRARY_BIN, type Binned, type LibraryChanged, type PutBack } from "../types";

interface Props {
  /** Asked again each time it changes: something went to the bin meanwhile. */
  asked: number;
  /** A book put back: the window shows it again. */
  onChanged: (changed: LibraryChanged) => void;
  /** A shelf put back: the shelves are asked again. */
  onShelvesChanged?: () => void;
}

/**
 * The library's own bin (`.armarius/bin`), in "My library": what it holds, each thing put back
 * where it was, and the bin emptied after a question that says how many books go for good.
 */
export function LibraryBinPanel({ asked, onChanged, onShelvesChanged }: Props) {
  const {
    t,
    i18n: { language },
  } = useTranslation();
  const [binned, setBinned] = useState<Binned[] | null>(null);
  const [busy, setBusy] = useState(false);
  const nf = new Intl.NumberFormat(language);

  const load = useCallback(() => {
    invoke<Binned[]>("library_bin_list").then(setBinned, (e) => sayFailed(i18n.t("bin.notRead"), e));
  }, []);
  useEffect(load, [load, asked]);

  const putBack = async (item: Binned) => {
    setBusy(true);
    try {
      const back = await invoke<PutBack>("library_bin_put_back", { entry: item.entry });
      onChanged(back.changed);
      if (back.kind === "shelf") onShelvesChanged?.();
      say(t("bin.putBackDone", { name: item.name, place: back.place }), { about: item.name });
    } catch (e) {
      sayFailed(t("bin.putBackFailed", { name: item.name }), e);
    } finally {
      setBusy(false);
      load();
    }
  };

  const empty = async () => {
    if (!binned?.length) return;
    const count = (kind: Binned["kind"]) => nf.format(binned.filter((b) => b.kind === kind).length);
    // what is deleted is what was shown and counted in the question, and nothing else
    const entries = binned.map((b) => b.entry);
    if (!(await confirmFirst(t("bin.confirm", { books: count("book"), shelves: count("shelf"), files: count("file") }), { yes: t("cover.delete"), no: t("book.cancel"), danger: true }))) return;
    setBusy(true);
    try {
      const gone = await invoke<number>("library_bin_empty", { entries });
      say(t("bin.emptied", { n: nf.format(gone) }));
    } catch (e) {
      sayFailed(t("bin.notEmptied"), e);
    } finally {
      setBusy(false);
      load();
    }
  };

  if (!binned) return null;
  return (
    <section className="found" aria-labelledby="t-bin">
      <h3 id="t-bin">{t("bin.title")}</h3>
      <p className="muted">{t("bin.hint", { place: LIBRARY_BIN })}</p>
      {binned.length ? (
        <>
          <ul className="found-list">
            {binned.map((item) => {
              const date = new Date(item.binned).toLocaleString(language, { dateStyle: "medium", timeStyle: "short" });
              return (
                <li key={item.entry} className="bin-item">
                  <div>
                    <strong>{item.name}</strong> <span className="muted">({t(item.kind === "book" ? "bin.kindBook" : item.kind === "shelf" ? "bin.kindShelf" : "bin.kindFile")})</span>
                    <br />
                    <span className="muted">
                      {t("bin.from")}{" "}
                      <span className="folder-inline-path" dir="ltr">
                        {item.from}
                      </span>
                      {" · "}
                      {t("bin.when", { date, size: fmtBytes(item.size) })}
                    </span>
                  </div>
                  <button type="button" className="secondary" disabled={busy} aria-label={t("bin.putBackNamed", { name: item.name })} onClick={() => void putBack(item)}>
                    {t("bin.putBack")}
                  </button>
                </li>
              );
            })}
          </ul>
          <div className="folder-actions">
            <button type="button" className="secondary danger" disabled={busy} onClick={() => void empty()}>
              {t("bin.empty")}
            </button>
          </div>
        </>
      ) : (
        <p>{t("bin.nothing")}</p>
      )}
    </section>
  );
}
