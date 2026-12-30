// Settings › About: the guide on Armarius's website, in the window's language when the website has
// it, in English otherwise. Its address is written, as the source's is under the licences.

import { openUrl } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";

/** The languages the website has beside English, each under its own folder, in lower case. */
const TRANSLATED = ["fr", "de", "es", "pt-BR", "zh-Hans", "it"];

const guideAt = (language: string) => `https://armarius.app/${TRANSLATED.includes(language) ? `${language.toLowerCase()}/` : ""}guide/`;

export function Guide() {
  const { t, i18n } = useTranslation();
  const address = guideAt(i18n.language);
  return (
    <section className="panel settings" aria-labelledby="t-guide">
      <h2 id="t-guide">{t("settings.guide")}</h2>
      <p>
        <button type="button" className="link" id="guide-address" dir="ltr" aria-labelledby="t-guide guide-address" onClick={() => void openUrl(address)}>
          {address.replace("https://", "").replace(/\/$/, "")}
        </button>
      </p>
    </section>
  );
}
