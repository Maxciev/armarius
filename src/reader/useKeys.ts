import { useEffect } from "react";
import { asksShortcuts, typing as typed } from "../keys";
import { useLatest } from "../latest";
import { onMac } from "../mac";
import { layered } from "../popover";
import type { ReaderTool, ToolKey } from "./tools";
import type { Hear } from "./useEngine";

const typing = (target: EventTarget | null) => target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));

/** The key pressed is that one, held with those keys and no other. */
function pressed(e: KeyboardEvent, { key, ctrl, shift }: ToolKey): boolean {
  const held = onMac() ? e.metaKey : e.ctrlKey;
  const other = onMac() ? e.ctrlKey : e.metaKey;
  // (a digit is Shift's on a French keyboard: the key that bears it is enough, as in a browser)
  const same = e.key.toLowerCase() === key.toLowerCase() || (/^\d$/.test(key) && e.code === `Digit${key}`);
  return same && held === !!ctrl && !other && !e.altKey && e.shiftKey === !!shift;
}

/** Closes the book's tab, as a browser's (`shortcuts.closeBook`). */
const CLOSE: ToolKey = { key: "w", ctrl: true };

/** The window's own keys (`gestures.ts`): Alt and an arrow, which go back and forward, the palette's and the list of the shortcuts'. */
const ofWindow = (e: KeyboardEvent) =>
  (e.altKey && !e.ctrlKey && !e.metaKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) ||
  ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") ||
  (asksShortcuts(e) && !typed(e.target));

interface Options {
  hear: Hear;
  /** The book's tab is the one shown. A book kept open behind the library hears nothing. */
  showing: boolean;
  /** The tools this book is offered now: each hears its key. */
  tools: readonly ReaderTool[];
  onTool: (tool: ReaderTool) => void;
  onFull: () => void;
  /** Ctrl+W: the book's tab is closed. */
  onClose: () => void;
  /** Escape: closes what is open, the last first; false when nothing was. */
  onEscape: () => boolean;
  /** The arrows left and right (`Engine.arrow`). */
  arrow: (to: "left" | "right", held: boolean) => void;
  turn: (by: 1 | -1) => void;
  /** The arrows up and down (`Engine.line`). */
  line: (by: 1 | -1, held: boolean) => void;
}

/** The keys of the reader, wherever the pointer is: in the window, and in the book's own pages. */
export function useKeys({ hear, showing, tools, onTool, onFull, onClose, onEscape, arrow, turn, line }: Options) {
  const onKey = (e: KeyboardEvent) => {
    if (!showing) return;
    if (e.key === "F11" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      onFull();
      return;
    }
    // (taken in any case: on a Mac the menu's "Close window" has the same key. One book at a press,
    // and none under a question, which has the keyboard)
    if (pressed(e, CLOSE)) {
      e.preventDefault();
      if (!e.repeat && !layered()) onClose();
      return;
    }
    // (a key held with Ctrl is a tool's even where one types; a letter alone is a letter there)
    const tool = tools.find(({ key }) => key && pressed(e, key) && (key.ctrl || !typing(e.target)));
    if (tool) {
      e.preventDefault();
      onTool(tool);
      return;
    }
    // (Escape leaves a panel from its box too; the one that ends a Japanese word being typed is the keyboard's)
    if (e.ctrlKey || e.altKey || e.metaKey || (typing(e.target) && (e.key !== "Escape" || e.isComposing))) return;
    // (the space bar presses the button it is on)
    if (e.key === " " && e.target instanceof HTMLElement && e.target.closest("button, a")) return;
    if (e.key === "Escape") {
      if (!onEscape()) return;
    } else if (e.target instanceof Element && e.target.closest(".reading-panel")) {
      // (in a panel the arrows, the page keys and the space bar scroll it, as anywhere else)
      return;
    } else if (e.key === "ArrowLeft") arrow("left", e.repeat);
    else if (e.key === "ArrowRight") arrow("right", e.repeat);
    else if (e.key === "ArrowDown") line(1, e.repeat);
    else if (e.key === "ArrowUp") line(-1, e.repeat);
    else if (e.key === "PageDown" || (e.key === " " && !e.shiftKey)) turn(1);
    else if (e.key === "PageUp" || (e.key === " " && e.shiftKey)) turn(-1);
    else return;
    e.preventDefault();
  };
  // (what is set up once, on the window and on the book's pages, calls the handler of the last drawing)
  const latest = useLatest(onKey);
  useEffect(() => {
    const key = (e: KeyboardEvent) => latest.current(e);
    window.addEventListener("keydown", key);
    // (a page of the book is a document of its own: what is pressed there never reaches the window)
    const inPage = (e: KeyboardEvent) => {
      if (!ofWindow(e)) return key(e);
      const { key: pressed, code, altKey, ctrlKey, metaKey, shiftKey, repeat } = e;
      if (!window.dispatchEvent(new KeyboardEvent("keydown", { key: pressed, code, altKey, ctrlKey, metaKey, shiftKey, repeat, bubbles: true, cancelable: true }))) e.preventDefault();
    };
    const deaf = hear((doc) => doc.addEventListener("keydown", inPage));
    return () => {
      window.removeEventListener("keydown", key);
      deaf();
    };
  }, [hear, latest]);
}
