import { Suspense, lazy, useEffect } from "react";
import type { BookActions } from "../bookActions";
import { closeEditBooks, useEditing } from "../editBooks";

// The dialog is a file of its own, loaded when it is first opened: the window's first file stays
// under its ceiling. It is read ahead with the pages once the window is idle (see `readAhead`).
export const loadEditDialog = () => import("./EditDialog");
const EditDialog = lazy(loadEditDialog);

/** The dialog of the books chosen (see `editBooks.ts`), drawn once by `App.tsx`; open while books are given to it. */
export function EditBooks({ actions }: { actions: BookActions }) {
  const books = useEditing();
  // (a window closed closes it: it is not found open by the next)
  useEffect(() => closeEditBooks, []);
  return books ? (
    <Suspense fallback={null}>
      <EditDialog key={books.map((b) => b.id).join(",")} books={books} actions={actions} />
    </Suspense>
  ) : null;
}
