import { FONT_FACES } from "../reading";
import { faceOf } from "../readingPage";
import type { Passage, Reader } from "./reader";

/** The typeface and the size of what is written over the page: the page's own, a little smaller. */
export const noteType = (look: Reader["look"]) => ({ fontFamily: faceOf(look) ?? FONT_FACES.literata.stack, fontSize: `${Math.min(24, Math.round(look.size * 0.145))}px` });

/** The space between what is put there and the passage, and between it and the edges of the stage. */
const GAP = 8;

/**
 * Puts an element of the stage beside a passage: over it; under it when there is no room; on it when
 * it fills the page. With no passage in sight, in the middle of the stage.
 */
export function putBeside(element: HTMLElement | null, box: Passage["box"] | null) {
  const stage = element?.parentElement;
  if (!element || !stage) return;
  const [width, height] = [element.offsetWidth, element.offsetHeight];
  const left = box ? (box.left + box.right - width) / 2 : (stage.clientWidth - width) / 2;
  const [over, under] = box ? [box.top - GAP - height, box.bottom + GAP] : [(stage.clientHeight - height) / 2, GAP];
  const top = over >= GAP ? over : under + height + GAP <= stage.clientHeight ? under : GAP;
  element.style.left = `${Math.max(GAP, Math.min(left, stage.clientWidth - width - GAP))}px`;
  element.style.top = `${top}px`;
}
