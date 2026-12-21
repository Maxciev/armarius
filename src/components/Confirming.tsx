// The question asked before something that cannot be taken back lightly (`dialogs.ts`): its first
// sentence, what follows from a yes, and two buttons. Escape, or a click beside it, is a no.

import { useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { questionNow, titleOf, watchQuestions, type Question } from "../dialogs";
import { Dialog } from "./Dialog";

/** A sentence whose quotation marks and question mark stay with their word at the end of a line. */
const kept = (words: string) => words.replace(/« /g, "«\u00a0").replace(/ ([»?!:;])/g, "\u00a0$1");

function Asked({ question }: { question: Question }) {
  const { t } = useTranslation();
  const [title, rest] = titleOf(question.message);
  return (
    <Dialog
      className="panel confirming"
      labelledBy="confirming-title"
      aria-describedby={rest ? "confirming-rest" : undefined}
      data-danger={question.danger || undefined}
      first={question.danger ? "[data-no]" : "[data-yes]"}
      onClose={() => question.answer(false)}
    >
      <h2 id="confirming-title">{kept(title)}</h2>
      {rest ? (
        <div id="confirming-rest">
          {rest.split(/\n+/).map((line, i) => (
            <p key={i}>{kept(line)}</p>
          ))}
        </div>
      ) : null}
      <div className="confirming-answers">
        <button type="button" className="secondary" data-no="" onClick={() => question.answer(false)}>
          {question.no ?? t("readerBooks.no")}
        </button>
        <button type="button" className="primary" data-yes="" onClick={() => question.answer(true)}>
          {question.yes ?? t("readerBooks.yes")}
        </button>
      </div>
    </Dialog>
  );
}

export function Confirming() {
  const question = useSyncExternalStore(watchQuestions, questionNow);
  // (a dialog of its own for each: the focus goes in again)
  return question ? <Asked key={question.message} question={question} /> : null;
}
