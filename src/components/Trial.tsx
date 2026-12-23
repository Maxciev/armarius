import { Suspense, lazy, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { layoutTried } from "../design";
import { themeTried, watchTrial } from "../theme";

const Specimen = lazy(() => import("./Specimen"));

/** While an assistant has a theme tried (`theme.ts`, `tryOn`) or a layout (`design.ts`, `tryLayout`): the page that shows it, over the window. `onStop` turns the connector off. */
export function Trial({ onStop }: { onStop: () => void }) {
  const theme = useSyncExternalStore(watchTrial, themeTried);
  const layout = useSyncExternalStore(watchTrial, layoutTried);
  return theme || layout
    ? createPortal(
        <Suspense fallback={null}>
          <Specimen theme={theme} layout={theme ? null : layout} onStop={onStop} />
        </Suspense>,
        document.body,
      )
    : null;
}
