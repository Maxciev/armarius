// The privacy page on Armarius's website, in the window's language when the website has it, in
// English otherwise: Settings › About, and beside the sign-in to a mail account, where Google asks
// that it be found (docs/MAIL.md, "For the website").

import { openUrl } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";

/** The page's name is translated in its address. */
const TRANSLATED = new Map([
  ["fr", "fr/confidentialite"],
  ["de", "de/datenschutz"],
  ["es", "es/privacidad"],
  ["pt-BR", "pt-br/privacidade"],
  ["zh-Hans", "zh-hans/privacy"],
  ["it", "it/privacy"],
]);

export const privacyAt = (language: string) => `https://armarius.app/${TRANSLATED.get(language) ?? "privacy"}/`;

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
