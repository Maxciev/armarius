import { Suspense, lazy, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { themeTried, watchTrial } from "../theme";

const Specimen = lazy(() => import("./Specimen"));

/** While an assistant has a theme tried (`theme.ts`, `tryOn`): the page that shows everything, over the window. */
export function Trial() {
  const theme = useSyncExternalStore(watchTrial, themeTried);
  return theme
    ? createPortal(
        <Suspense fallback={null}>
          <Specimen theme={theme} />
        </Suspense>,
        document.body,
      )
    : null;
}
