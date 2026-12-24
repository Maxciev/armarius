// The privacy page on Armarius's website, in French or in English (it has no other language):
// Settings › About, and beside the sign-in to a mail account, where Google asks that it be found
// (docs/MAIL.md, "For the website").

import { openUrl } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";

export const privacyAt = (language: string) => `https://armarius.app/${language === "fr" ? "fr/confidentialite" : "privacy"}/`;

/** Settings › About: its address is written, as the guide's is. */
export function Privacy() {
  const { t, i18n } = useTranslation();
  const address = privacyAt(i18n.language);
  return (
    <section className="panel settings" aria-labelledby="t-privacy">
      <h2 id="t-privacy">{t("settings.privacy")}</h2>
      <p>
        <button type="button" className="link" id="privacy-address" dir="ltr" aria-labelledby="t-privacy privacy-address" onClick={() => void openUrl(address)}>
          {address.replace("https://", "").replace(/\/$/, "")}
        </button>
      </p>
    </section>
  );
}

/** The same page, as a link at the end of a sentence. */
export function PrivacyLink() {
  const { t, i18n } = useTranslation();
  return (
    <button type="button" className="link" onClick={() => void openUrl(privacyAt(i18n.language))}>
      {t("settings.privacy")}
    </button>
  );
}
