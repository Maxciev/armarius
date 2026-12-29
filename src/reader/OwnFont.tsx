import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { normalize } from "../library";
import { typefaceName, type ReadingLook } from "../reading";
import { systemTypefaces } from "../systemTypefaces";
import { hasTypeface } from "../typefaces";

/**
 * A typeface of the computer, by its name (`ReadingLook.ownFont`): used once Enter is pressed or the
 * box is left, or pressed in the list under it, which holds those whose name has what is typed. One
 * the computer does not have is kept as typed and said; the book's own is shown.
 */
export function OwnFont({ look, onLook }: { look: ReadingLook; onLook: (look: ReadingLook) => void }) {
  const { t } = useTranslation();
  const id = useId();
  const chosen = look.ownFont ?? "";
  const [typed, setTyped] = useState(chosen);
  const [names, setNames] = useState<string[]>([]);
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => {
    let left = false;
    void systemTypefaces().then((all) => !left && setNames(all));
    return () => {
      left = true;
    };
  }, []);
  // the one in use in sight, among some hundreds
  useEffect(() => {
    const [box, used] = [list.current, list.current?.querySelector<HTMLElement>("[aria-pressed='true']")];
    if (!box || !used) return;
    // (not `offsetTop`: a line not drawn yet, `content-visibility`, is what it would be counted from)
    const [around, line] = [box.getBoundingClientRect(), used.getBoundingClientRect()];
    box.scrollTop += line.top - around.top - (around.height - line.height) / 2;
  }, [names, chosen]);

  const use = (asked: string) => {
    const name = typefaceName(asked);
    setTyped(name);
    if (name !== chosen) onLook({ ...look, ownFont: name || undefined });
  };
  const missing = chosen !== "" && !hasTypeface(chosen);
  // (the name in use is no search: the others are still there to be tried)
  const looked = typed === chosen ? "" : normalize(typed);
  const found = looked ? names.filter((name) => normalize(name).includes(looked)) : names;
  return (
    <form
      className="reading-own-font"
      onSubmit={(e) => {
        e.preventDefault();
        use(typed);
      }}
      onBlur={(e) => {
        // (from the box to its list, what is typed is only looked for)
        if (!e.currentTarget.contains(e.relatedTarget)) use(typed);
      }}
    >
      <label htmlFor={id} className="small">
        {t("reading.display.fontName")}
      </label>
      <input
        id={id}
        type="text"
        dir="auto"
        value={typed}
        maxLength={80}
        spellCheck={false}
        autoComplete="off"
        placeholder="Georgia"
        aria-describedby={`${id}-said`}
        style={chosen && !missing ? { fontFamily: `"${chosen}"` } : undefined}
        onChange={(e) => setTyped(e.currentTarget.value)}
      />
      <span id={`${id}-said`} className="muted small" role="status">
        {missing ? t("reading.display.fontMissing", { name: chosen }) : t("reading.display.fontHint")}
      </span>
      {found.length ? (
        <ul className="reading-fonts" aria-label={t("reading.display.fontList")} ref={list}>
          {found.map((name) => (
            <li key={name}>
              <button
                type="button"
                aria-pressed={name === chosen}
                style={{ fontFamily: `"${name}"` }}
                // (the box is not left, which would use what is typed there and move the list under the pointer)
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => use(name)}
              >
                <bdi>{name}</bdi>
              </button>
            </li>
          ))}
        </ul>
      ) : null}
    </form>
  );
}
