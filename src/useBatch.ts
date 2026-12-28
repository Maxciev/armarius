// A batch of "To organize" being reviewed: read again when an assistant's words change it, its
// choices saved each on the proposal the user saw, written into the library and taken back. What
// draws it is the page's (`BatchView`, and a saga's order when session C16 adds its list).

import { useCallback, useEffect, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { inOrder } from "./inOrder";
import { useLatest } from "./latest";
import { sayFailed } from "./messages";
import { useEnhanceLine } from "./enhancing";
import { choiceOf, revisionOf, type BatchOutcome, type BookChoice, type Decision, type ReviewBatch } from "./sorting";

export type SetBatch = Dispatch<SetStateAction<ReviewBatch | null>>;

/** The choices are written, and the batch read again, in the order asked: an answer read before a
 * choice was written never takes its place on the screen. */
const inTurn = inOrder();

/** What the user chose or typed for a book on the screen, and did not save yet. */
export interface Unsaved {
  book: number;
  choice: BookChoice;
}

const changedSince = (e: unknown) => (e as { code?: string } | null)?.code === "batchChanged";

export function useBatch(batch: ReviewBatch, onChange: SetBatch, onLibraryChanged: () => void) {
  const { t } = useTranslation();
  const { id } = batch;
  const latest = useLatest(batch);
  const [error, setError] = useState<unknown>(null);

  /** (the batch may have been left meanwhile: its answer does not open it again) */
  const take = useCallback((change: (b: ReviewBatch) => ReviewBatch) => onChange((b) => (b?.id === id ? change(b) : b)), [onChange, id]);
  const reload = useCallback(async (): Promise<ReviewBatch> => {
    const fresh = await inTurn(() => invoke<ReviewBatch>("sort_batch", { id }));
    take(() => fresh);
    return fresh;
  }, [id, take]);

  // An assistant's words changed books of this batch: read again, once for all those said while
  // the reading waits its turn (fifty books are proposed in one call).
  useEffect(() => {
    let live = true;
    let waiting = false;
    const follow = () => {
      if (waiting) return;
      waiting = true;
      inTurn(() => {
        waiting = false;
        return invoke<ReviewBatch>("sort_batch", { id });
      }).then(
        (fresh) => live && take(() => fresh),
        (e) => live && sayFailed(t("said.batchNotRead"), e),
      );
    };
    const listening = listen<[string, number]>("sort-batch-changed", (e) => {
      if (e.payload[0] === id) follow();
    });
    return () => {
      live = false;
      void listening.then((stop) => stop());
    };
  }, [id, take, t]);

  // A cover chosen in this batch was enlarged in the background: it is the book's own now, and
  // the choice kept with the batch says so (see `keep_current_cover`). The batch is read again.
  const line = useEnhanceLine();
  const madeHere = line.done.filter((d) => d.batch === id).length;
  const madeSeen = useRef(madeHere);
  useEffect(() => {
    if (madeHere > madeSeen.current) reload().catch((e) => sayFailed(t("said.batchNotRead"), e));
    madeSeen.current = madeHere;
  }, [madeHere, reload, t]);

  // ---- The choices

  /** The book whose choice was refused: what is proposed for it changed under the user's eyes. */
  const [refused, setRefused] = useState<number | null>(null);
  /** Saves one book's choice; the batch as it is then, or null when it was not saved. */
  const save = async (book: number, choice: BookChoice): Promise<ReviewBatch | null> => {
    setError(null);
    setRefused(null);
    // (the proposal drawn when the button was pressed)
    const revision = revisionOf(batch, book);
    try {
      await inTurn(() => invoke("sort_set_choice", { id, book, choice, revision }));
    } catch (e) {
      if (!changedSince(e)) setError(e);
      else {
        setRefused(book);
        await reload().catch(setError);
      }
      return null;
    }
    // (decided again since it was saved: the batch read again says what became of the choice)
    const noted = (b: ReviewBatch): ReviewBatch => (revisionOf(b, book) === revision ? { ...b, choices: { ...b.choices, [String(book)]: choice } } : b);
    take(noted);
    return noted(latest.current);
  };

  const [accepting, setAccepting] = useState(false);
  /** Books left to check by the last gesture: an assistant changed them before their turn came. */
  const [leftToCheck, setLeftToCheck] = useState(0);
  /**
   * Books validated in one gesture, as proposed and with what was already chosen for each kept.
   * Nothing is written yet: "Write" does. The batch as it is after. `typed` is what the screen
   * shows for one of them and was not saved: it is what is accepted for that one.
   */
  const accept = async (books: Decision[], typed?: Unsaved | null): Promise<ReviewBatch | null> => {
    setError(null);
    setRefused(null);
    setLeftToCheck(0);
    setAccepting(true);
    let left = 0;
    try {
      for (const { id: book } of books) {
        const kept = choiceOf(latest.current, book);
        const onScreen = typed?.book === book;
        // (answered by the user meanwhile; what is typed in one accepted before is saved still)
        if (kept.status !== "pending" && !(onScreen && kept.status === "validated")) continue;
        const choice = onScreen ? typed.choice : kept;
        try {
          await inTurn(() => invoke("sort_set_choice", { id, book, choice: { ...choice, status: "validated" }, revision: revisionOf(batch, book) }));
        } catch (e) {
          if (!changedSince(e)) throw e;
          left++;
        }
      }
    } catch (e) {
      setError(e);
    }
    setLeftToCheck(left);
    try {
      // (those accepted before a failure stay so)
      return await reload();
    } catch (e) {
      setError(e);
      return null;
    } finally {
      setAccepting(false);
    }
  };

  // ---- Written, and taken back

  const [applying, setApplying] = useState<{ done: number; total: number } | null>(null);
  const [outcome, setOutcome] = useState<BatchOutcome | null>(null);
  const [takingBack, setTakingBack] = useState<{ done: number; total: number } | null>(null);
  const [takenBack, setTakenBack] = useState<{ back: number; failed: BatchOutcome["failed"] } | null>(null);

  /**
   * Writes the validated books into the library; the earlier card and cover of each are kept.
   * `typed` is what the screen shows for one of them and was not saved: it is saved first, and
   * nothing is written when it cannot be.
   */
  const apply = async (total: number, typed?: Unsaved | null): Promise<boolean> => {
    setError(null);
    setOutcome(null);
    setTakenBack(null);
    setLeftToCheck(0);
    setApplying({ done: 0, total });
    if (typed && !(await save(typed.book, { ...typed.choice, status: "validated" }))) {
      setApplying(null);
      return false;
    }
    const unlisten = await listen<[number, number]>("sort-apply", (e) => setApplying({ done: e.payload[0], total: e.payload[1] }));
    try {
      const result = await invoke<BatchOutcome>("sort_apply", { id });
      setOutcome(result);
      await reload();
      if (result.applied.length) onLibraryChanged();
      return result.failed.length === 0;
    } catch (e) {
      setError(e);
      return false;
    } finally {
      unlisten();
      setApplying(null);
    }
  };

  /**
   * The books just written, put back as they were, each by the entry of its `history/` the batch
   * made (`sort_revert`): what was changed in them since stays. They are to check again.
   */
  const takeBack = async (written: number[]) => {
    setError(null);
    setTakenBack(null);
    const failed: BatchOutcome["failed"] = [];
    let back = 0;
    setTakingBack({ done: 0, total: written.length });
    for (const [n, book] of written.entries()) {
      try {
        await invoke("sort_revert", { id, book });
        back++;
      } catch (e) {
        const { code, detail } = (e ?? {}) as { code?: string; detail?: string };
        failed.push({ book, title: batch.batch.books.find((d) => d.id === book)?.proposed.title ?? "", code: code ?? "internal", detail: detail ?? String(e) });
      }
      setTakingBack({ done: n + 1, total: written.length });
    }
    setTakingBack(null);
    setOutcome(null);
    setTakenBack({ back, failed });
    try {
      await reload();
    } catch (e) {
      setError(e);
    }
    if (back) onLibraryChanged();
  };

  const revert = async (book: number) => {
    setError(null);
    setOutcome(null);
    try {
      await invoke("sort_revert", { id, book });
      await reload();
      onLibraryChanged();
    } catch (e) {
      setError(e);
    }
  };

  return { error, setError, save, refused, accept, accepting, leftToCheck, apply, applying, outcome, takeBack, takingBack, takenBack, revert };
}
