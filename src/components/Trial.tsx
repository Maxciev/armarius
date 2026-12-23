import { Suspense, lazy, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { CONNECTOR_OFF } from "../connector";
import { layoutTried } from "../design";
import { sayFailed } from "../messages";
import { themeTried, watchTrial } from "../theme";
import type { Settings } from "../types";

const Specimen = lazy(() => import("./Specimen"));

/** While an assistant has a theme tried (`theme.ts`, `tryOn`) or a layout (`design.ts`, `tryLayout`): the page that shows it, over the window. Its bar turns everything off, as Settings › Assistant does. */
export function Trial({ settings, onSettings }: { settings: Settings | null; onSettings: (settings: Settings) => void }) {
  const { t } = useTranslation();
  const stop = () =>
    void invoke<Settings>("set_connector", { connector: { ...(settings?.connector ?? CONNECTOR_OFF), on: false } })
      .then(onSettings)
      .catch((e) => sayFailed(t("said.settingNotSaved"), e));
  const theme = useSyncExternalStore(watchTrial, themeTried);
  const layout = useSyncExternalStore(watchTrial, layoutTried);
  return theme || layout
    ? createPortal(
        <Suspense fallback={null}>
          <Specimen theme={theme} layout={theme ? null : layout} onStop={stop} />
        </Suspense>,
        document.body,
      )
    : null;
}
