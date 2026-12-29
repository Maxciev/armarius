import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { NOTE_COLOURS, WORDS_MOST, type NoteColour } from "../notes";
import { putBeside } from "./beside";
import type { BookNotes, Opened } from "./notesKept";

/** How long after the last letter typed the words are kept, in milliseconds: they are also when the box closes. */
const TYPED = 1000;

/**
 * The box of a note, beside its passage: its colour, its words, "Remove". What is chosen or typed
 * is kept without a button; Escape or a press elsewhere closes it, once kept.
 */
export function NoteBox({ opened, of }: { opened: Opened; of: BookNotes }) {
  const { t } = useTranslation();
  const { key, note } = opened;
  const [words, setWords] = useState(note.words);
  // (one not kept yet is yellow as soon as something is written, unless another is chosen)
  const [colour, setColour] = useState(note.colour ?? (note.id ? null : "yellow"));
  const box = useRef<HTMLDivElement>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const typed = useRef<number | undefined>(undefined);
  const kept = of.kept(key);

  useLayoutEffect(() => putBeside(box.current, opened.box));
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    const element = box.current;
    // (a highlight pressed may only be looked at: the first key is not a letter of its note)
    (note.id && note.text ? element : area.current)?.focus({ preventScroll: true });
    const press = (e: PointerEvent) => {
      if (!element?.contains(e.target as Node)) void of.close();
    };
    // (the wheel turns the page: here it moves through the words. With Ctrl it stays the page's)
    const wheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) e.stopPropagation();
    };
    window.addEventListener("pointerdown", press, true);
    element?.addEventListener("wheel", wheel);
    return () => {
      window.clearTimeout(typed.current);
      window.removeEventListener("pointerdown", press, true);
      element?.removeEventListener("wheel", wheel);
      if (!document.activeElement || document.activeElement === document.body) before?.focus?.({ preventScroll: true });
    };
  }, [of, note]);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) {
      e.preventDefault();
      void of.close();
    } else if (e.ctrlKey || e.metaKey) return;
    // (the arrows and the space bar turn the page: not from here)
    e.stopPropagation();
  };
  const choose = (chosen: NoteColour) => {
    setColour(chosen);
    of.type(key, { colour: chosen });
    void of.keep();
  };

  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Escape closes it, wherever the focus is in it
    <div className="reading-passage reading-note-box" role="dialog" aria-label={t("reader.notes.write")} tabIndex={-1} ref={box} onKeyDown={onKeyDown}>
      {note.text && !(note.id && opened.box) ? (
        <p className="reading-noted-text small" dir="auto">
          {note.text}
        </p>
      ) : null}
      {note.text ? (
        <div className="reading-swatches" role="radiogroup" aria-label={t("reader.notes.colour")}>
          {NOTE_COLOURS.map((name) => (
            <button
              key={name}
              type="button"
              role="radio"
              className={`reading-swatch reading-swatch-${name}`}
              aria-checked={colour === name}
              aria-label={t(`reader.notes.highlight.${name}`)}
              title={t(`reader.notes.highlight.${name}`)}
              onClick={() => choose(name)}
            />
          ))}
        </div>
      ) : null}
      <textarea
        ref={area}
        className="reading-note-words"
        dir="auto"
        rows={3}
        maxLength={WORDS_MOST}
        value={words}
        aria-label={t("reader.notes.words")}
        placeholder={t("reader.notes.words")}
        onChange={(e) => {
          setWords(e.currentTarget.value);
          of.type(key, { words: e.currentTarget.value });
          window.clearTimeout(typed.current);
          typed.current = window.setTimeout(() => void of.keep(), TYPED);
        }}
      />
      <div className="reading-note-do">
        {kept ? (
          <button type="button" className="secondary" onClick={() => void of.remove(kept)}>
            {t("settings.remove")}
          </button>
        ) : null}
        <button type="button" className="secondary" onClick={() => void of.close()}>
          {t("add.close")}
        </button>
      </div>
    </div>
  );
}
