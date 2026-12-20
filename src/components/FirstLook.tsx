// The first minute's third question (session 52 of the audit): which bookcase, asked at the head
// of the wall while the books of the library just chosen come, each look shown at once. It can be
// passed: Settings › Look has the same eight.

import { useTranslation } from "react-i18next";
import type { Theme } from "../theme";
import { LookGallery } from "./Looks";

export function FirstLook({ theme, onTheme, onClose }: { theme: Theme; onTheme: (theme: Theme) => void; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <section className="panel first-look" aria-labelledby="t-first-look">
      <div className="first-look-head">
        <h2 id="t-first-look">{t("welcome.whichLook")}</h2>
        <button type="button" className="secondary" onClick={onClose}>
          {t("add.close")}
        </button>
      </div>
      <LookGallery theme={theme} onTheme={onTheme} labelledBy="t-first-look" />
    </section>
  );
}
