import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { typefaceName, type ReadingLook } from "../reading";
import { hasTypeface } from "../typefaces";

/**
 * A typeface of the computer, by its name (`ReadingLook.ownFont`): used once Enter is pressed or the
 * box is left. One the computer does not have is kept as typed and said; the book's own is shown.
 */
export function OwnFont({ look, onLook }: { look: ReadingLook; onLook: (look: ReadingLook) => void }) {
  const { t } = useTranslation();
  const id = useId();
  const chosen = look.ownFont ?? "";
  const [typed, setTyped] = useState(chosen);
  const use = () => {
    const name = typefaceName(typed);
    setTyped(name);
    if (name !== chosen) onLook({ ...look, ownFont: name || undefined });
  };
  const missing = chosen !== "" && !hasTypeface(chosen);
  return (
    <form
      className="reading-own-font"
      onSubmit={(e) => {
        e.preventDefault();
        use();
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
        onBlur={use}
      />
      <span id={`${id}-said`} className="muted small" role="status">
        {missing ? t("reading.display.fontMissing", { name: chosen }) : t("reading.display.fontHint")}
      </span>
    </form>
  );
}
