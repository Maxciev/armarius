import { Fragment, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { keyName, shortcutsHere } from "../keys";
import { notesKnown } from "../notes";

/** The keyboard shortcuts, and what the mouse does that is not written anywhere. */
export function ShortcutList() {
  const { t } = useTranslation();
  // the keys of a book's notes, when the program keeps them
  const [notes, setNotes] = useState(false);
  useEffect(() => {
    let shown = true;
    void notesKnown().then((known) => shown && setNotes(known));
    return () => {
      shown = false;
    };
  }, []);
  return (
    <>
      {shortcutsHere().map(({ group, list }) => (
        <div key={group}>
          <h3 className="small">{t(group)}</h3>
          <dl className="shortcuts">
            {list
              .filter(({ ofNotes }) => notes || !ofNotes)
              .map((shortcut) => (
                <div key={shortcut.does}>
                  <dt dir="ltr">
                    {shortcut.keys.map((together, i) => (
                      <Fragment key={i}>
                        {i ? <span className="muted"> / </span> : null}
                        {together.map((key, j) => (
                          <Fragment key={key}>
                            {j ? " + " : null}
                            <kbd>{keyName(t, key)}</kbd>
                          </Fragment>
                        ))}
                      </Fragment>
                    ))}
                  </dt>
                  <dd>{t(shortcut.does)}</dd>
                </div>
              ))}
          </dl>
        </div>
      ))}
      <p className="muted">{t("shortcuts.mouse")}</p>
    </>
  );
}

/** Settings › About: the same list as "?" shows (`ShortcutsDialog.tsx`). */
export function Shortcuts() {
  const { t } = useTranslation();
  return (
    <section className="panel settings" aria-labelledby="t-shortcuts" id="shortcuts">
      <h2 id="t-shortcuts">{t("shortcuts.title")}</h2>
      <ShortcutList />
    </section>
  );
}
