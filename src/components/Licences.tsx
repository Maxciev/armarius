// Settings › About: Armarius's own licence, the address of its source, ISFDB's data, and what it ships with
// under what licence. The list is `LICENCES.txt`, written by `scripts/licences.mjs` and shipped
// beside the program; it is read when asked for, so it is in none of the window's files.

import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Fragment, useState } from "react";
import { useTranslation } from "react-i18next";
import { sayFailed } from "../messages";
import { Dialog } from "./Dialog";

export const SOURCE = "https://github.com/Maxciev/armarius";
/** ISFDB, whose data Armarius keeps a part of, and the licence it gives it under: both have to be said. */
const ISFDB = ["https://www.isfdb.org", "https://creativecommons.org/licenses/by/4.0"];

export function Licences() {
  const { t } = useTranslation();
  // null: closed; "": being read
  const [text, setText] = useState<string | null>(null);
  const show = () => {
    setText("");
    invoke<string>("licences_text").then(setText, (e) => {
      setText(null);
      sayFailed(t("licences.notRead"), e);
    });
  };
  return (
    <section className="panel settings" aria-labelledby="t-licences">
      <h2 id="t-licences">{t("licences.title")}</h2>
      <p className="muted">
        {t("licences.free")}{" "}
        <button type="button" className="link" dir="ltr" onClick={() => void openUrl(SOURCE)}>
          {SOURCE.replace("https://", "")}
        </button>
      </p>
      <p className="muted">
        {t("licences.isfdb")}{" "}
        {ISFDB.map((address, i) => (
          <Fragment key={address}>
            {i > 0 ? " · " : null}
            <button type="button" className="link" dir="ltr" onClick={() => void openUrl(address)}>
              {address.replace(/^https:\/\/(www\.)?/, "")}
            </button>
          </Fragment>
        ))}
      </p>
      <div className="folder-actions">
        <button type="button" className="secondary" onClick={show}>
          {t("licences.show")}
        </button>
      </div>
      {text !== null ? (
        // the box takes the focus and scrolls: the arrows and Page Down read the text
        <Dialog className="panel licences" labelledBy="licences-title" onClose={() => setText(null)}>
          <div className="licences-head">
            <h2 id="licences-title">{t("licences.title")}</h2>
            <button type="button" className="secondary" onClick={() => setText(null)}>
              {t("licences.close")}
            </button>
          </div>
          {text ? (
            <pre className="licences-text" dir="ltr" lang="en">
              {text}
            </pre>
          ) : (
            <p className="muted" role="status">
              {t("licences.reading")}
            </p>
          )}
        </Dialog>
      ) : null}
    </section>
  );
}
