import { Suspense, lazy, useEffect } from "react";
import type { BookActions } from "../bookActions";
import type { LibraryView } from "../types";
import { closeMerge, useMerging } from "../merge";

// The dialog is a file of its own, loaded when it is first opened: the window's first file stays
// under its ceiling.
const MergeDialog = lazy(() => import("./MergeDialog"));

/** The dialog that makes books one (see `merge.ts`), drawn once by `App.tsx`; open while books are given to it. */
export function MergeBooks({ lib, actions }: { lib: LibraryView | null; actions: BookActions }) {
  const merging = useMerging();
  useEffect(() => closeMerge, []);
  return merging ? (
    <Suspense fallback={null}>
      <MergeDialog key={[merging.keep.id, ...merging.others.map((b) => b.id)].join(",")} lib={lib} merging={merging} actions={actions} />
    </Suspense>
  ) : null;
}
