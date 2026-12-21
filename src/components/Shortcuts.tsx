import { Fragment } from "react";
import { useTranslation } from "react-i18next";
import { keyName, shortcutsHere } from "../keys";

/** Settings: the keyboard shortcuts, and what the mouse does that is not written anywhere. */
export function Shortcuts() {
  const { t } = useTranslation();
  return (
    <section className="panel settings" aria-labelledby="t-shortcuts" id="shortcuts">
      <h2 id="t-shortcuts">{t("shortcuts.title")}</h2>
      {shortcutsHere().map(({ group, list }) => (
        <div key={group}>
          <h3 className="small">{t(group)}</h3>
          <dl className="shortcuts">
            {list.map((shortcut) => (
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
    </section>
  );
}
