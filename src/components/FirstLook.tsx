// The first minute's third question (session 52 of the audit): which theme, asked at the head of
// the wall, each shown at once. It comes once what was taken in was said and read, in that
// message's place (lot G of docs/DESIGN-AUDIT.md: one thing at a time). It can be passed:
// Settings › Look opens on the same themes (and "follow the system"), the bookcase composed under
// them (session 57b; until then this asked "which bookcase?" among eight looks). Every theme
// shipped is proposed, as in Settings: until 2026-12-28 the three plain ones alone were, and a
// reader who did not open Settings never saw the others.

import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Theme } from "../theme";
import { ALL_THEMES, LookGallery } from "./Looks";

export function FirstLook({ theme, onTheme, onClose }: { theme: Theme; onTheme: (theme: Theme) => void; onClose: () => void }) {
  const { t } = useTranslation();
  const title = useRef<HTMLHeadingElement>(null);
  // (the button that led here went away with what it was in: the keyboard is not left nowhere)
  useEffect(() => {
    if (!document.activeElement || document.activeElement === document.body) title.current?.focus();
  }, []);
  return (
    <section className="panel first-look" aria-labelledby="t-first-look">
      <div className="first-look-head">
        <h2 id="t-first-look" ref={title} tabIndex={-1}>
          {t("welcome.whichLook")}
        </h2>
        <button type="button" className="secondary" onClick={onClose}>
          {t("add.close")}
        </button>
      </div>
      <LookGallery looks={ALL_THEMES} theme={theme} onTheme={onTheme} labelledBy="t-first-look" />
    </section>
  );
}
