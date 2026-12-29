// The end of a book read in the reader: its rating and its day are asked under the page
// (`components/RatingCard.tsx`), if Settings lets it.

import { useEffect, useRef, useState } from "react";
import { RatingCard } from "../components/RatingCard";
import { today } from "../readingLife";
import { useWindowSetting } from "../windowSettings";
import type { Reader } from "./reader";

/** The part of a book that is its end, as the card is marked "read" (`useEngine.ts`). */
const ENDED = 0.99;
/** Pages turned before a book read already counts as read once more: opened at its end, it was not. */
const TURNS = 10;

function Ended({ reader }: { reader: Reader }) {
  const { book, ready, shown, at, onBook } = reader;
  const wanted = useWindowSetting("askRating");
  /** What is asked: of a book read for the first time, the day its card was just given. */
  const [asked, setAsked] = useState<{ written: string | null } | null>(null);
  const ended = ready && at.fraction >= ENDED;

  // it became read by this reading: its card has today already
  const was = useRef(book.read);
  const once = useRef(false);
  useEffect(() => {
    const before = was.current;
    was.current = book.read;
    if (book.read === "read" && before !== "read" && ended && shown) {
      once.current = true;
      setAsked({ written: today() });
    }
  }, [book.read, ended, shown]);

  // read once more, to its end
  const turned = useRef(0);
  const last = useRef(at.fraction);
  useEffect(() => {
    if (ready && at.fraction > last.current) turned.current += 1;
    last.current = at.fraction;
    if (!ended || once.current || was.current !== "read" || turned.current < TURNS) return;
    const later = window.setTimeout(() => {
      once.current = true;
      setAsked((now) => now ?? { written: null });
    }, 1500);
    return () => window.clearTimeout(later);
  }, [ready, ended, at.fraction]);

  if (!asked || !wanted) return null;
  return (
    <div className="reading-ended">
      <RatingCard book={book} again={!asked.written} written={asked.written} onChanged={onBook} onClose={() => setAsked(null)} />
    </div>
  );
}

export default Ended;
