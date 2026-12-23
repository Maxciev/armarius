import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { say, sayFailed } from "../messages";
import { LARGEST, bringSetup, readSetup, setupText, wearSettings } from "../setup";

/** Settings › Look, at its end: the window's look and layout saved as a file, and one brought back (`setup.ts`). */
export function MySetup({ onBrought }: { onBrought: () => void }) {
  const { t } = useTranslation();
  const picker = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);

  const keepFile = async () => {
    setBusy(true);
    try {
      const path = await save({ title: t("settings.setup.title"), defaultPath: "armarius-setup.json", filters: [{ name: t("settings.setup.title"), extensions: ["json"] }] });
      if (!path) return;
      const file = await invoke<string>("setup_save", { path, text: await setupText() });
      say(t("settings.setup.saved"), { about: file });
    } catch (e) {
      sayFailed(t("settings.setup.notSaved"), e);
    } finally {
      setBusy(false);
    }
  };

  const bring = async (picked: File | undefined) => {
    if (!picked) return;
    setBusy(true);
    try {
      const setup = picked.size > LARGEST ? null : readSetup(await picked.text());
      if (!setup) {
        sayFailed(t("settings.setup.badFile"), undefined, { about: picked.name });
        return;
      }
      const { before, left } = await bringSetup(setup);
      onBrought();
      say(t(left ? "settings.setup.backPart" : "settings.setup.back"), { about: picked.name, next: { label: t("gesture.undo"), run: () => wearSettings(before) } });
    } catch (e) {
      sayFailed(t("settings.setup.badFile"), e, { about: picked.name });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <h3 id="t-setup" className="settings-sub">
        {t("settings.setup.title")}
      </h3>
      <p className="muted">{t("settings.setup.hint")}</p>
      <div className="folder-actions">
        <button type="button" className="secondary" disabled={busy} onClick={() => void keepFile()}>
          {t("settings.setup.save")}
        </button>
        <button type="button" className="secondary" disabled={busy} onClick={() => picker.current?.click()}>
          {t("settings.setup.bring")}
        </button>
        <input
          ref={picker}
          type="file"
          accept=".json,application/json"
          hidden
          onChange={(e) => {
            void bring(e.currentTarget.files?.[0]);
            e.currentTarget.value = "";
          }}
        />
      </div>
    </>
  );
}
