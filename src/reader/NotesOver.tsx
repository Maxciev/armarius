import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ReadingStart } from "../reading";
import { NoteBox } from "./NoteBox";
import { BookNotes, notesOf } from "./notesKept";
import type { Reader } from "./reader";

/**
 * What the notes draw over the page for as long as the book is open: the marks at the page's corner
 * (a bookmark, a note written on the page) and the box of the note opened. The highlights are drawn
 * by the engine, under this (`notesKept.ts`). Nothing at all while the program keeps no notes.
 */
export default function NotesOver({ reader }: { reader: Reader }) {
  const { view } = reader;
  const { t } = useTranslation();
  // (drawn once the book is open: its view is there)
  const [of] = useState(() => (view ? new BookNotes(reader, view) : null));
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => of?.follow(reader, place.current?.parentElement ?? null));
  useEffect(() => of?.start(), [of]);

  // a book asked to be opened on its notes (its page, `BookNotes.tsx`): their panel, once
  const kept = notesOf(reader);
  const known = !!kept;
  const asked = useRef<ReadingStart | null>(null);
  const { start, open } = reader;
  useEffect(() => {
    if (!known || !start?.notes || asked.current === start) return;
    asked.current = start;
    open("notes");
  }, [known, start, open]);

  return (
    <>
      <div className="reading-corner" ref={place} hidden={!kept || !(kept.marked || kept.here.length)}>
        {kept?.here.map((note) => (
          <button
            key={note.id}
            type="button"
            className="reading-corner-note"
            aria-label={`${t("reading.notes.write")} · ${note.words.slice(0, 80)}`}
            title={note.words.slice(0, 400)}
            onClick={() => void kept.of.open(note, null)}
          >
            <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" aria-hidden="true">
              <path d="M5 4.5h14v10l-5 5H5z" />
              <path d="M19 14.5h-5v5M8.5 9h7M8.5 12.5h4" />
            </svg>
          </button>
        ))}
        {kept?.marked ? <span className="reading-corner-mark" aria-hidden="true" /> : null}
      </div>
      {kept?.opened ? <NoteBox key={kept.opened.key} opened={kept.opened} of={kept.of} /> : null}
    </>
  );
}
