// The list of the shortcuts over the page: "?" from anywhere, and an entry of the palette (lot G of
// docs/DESIGN-AUDIT.md; until then it was at the foot of Settings › About alone). A file of its own,
// loaded when it is first asked for or read ahead before (see `Pages.tsx`).

import { useTranslation } from "react-i18next";
import { asksShortcuts } from "../keys";
import { Dialog } from "./Dialog";
import { ShortcutList } from "./Shortcuts";

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <Dialog
      className="panel shortcuts-over"
      labelledBy="t-shortcuts-over"
      onClose={onClose}
      onKey={(e) => {
        // (the key that opened it closes it too)
        if (!asksShortcuts(e)) return false;
        e.preventDefault();
        e.stopPropagation();
        if (!e.repeat) onClose();
        return true;
      }}
    >
      <div className="shortcuts-over-head">
        <h2 id="t-shortcuts-over">{t("shortcuts.title")}</h2>
        <button type="button" className="secondary" onClick={onClose}>
          {t("add.close")}
        </button>
      </div>
      <ShortcutList />
    </Dialog>
  );
}
