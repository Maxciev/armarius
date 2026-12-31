// The Library's head measured and laid out (`headLine.ts`). A part folded away cannot be measured:
// what each was wide is remembered by what it says. What says something new is drawn whole once,
// measured, and folded again before the window is painted.

import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { headLayout, settledRoom, WHOLE, type HeadLayout, type HeadMeasure } from "./headLine";
import { useShort } from "./narrow";

const PARTS = ["title", "view", "order", "group", "filters", "add"] as const;
/** What each part says, which is what its width goes by. */
export type HeadWords = Record<(typeof PARTS)[number], string>;

/** The "⋯" and the "+", until one was seen. */
const SMALL = 44;

/** `head` holds the parts, each marked `data-part`; `actions` is the box of the controls. */
export function useHeadLayout(head: RefObject<HTMLElement | null>, actions: RefObject<HTMLElement | null>, words: HeadWords): HeadLayout {
  const low = useShort();
  const [layout, setLayout] = useState(WHOLE);
  const known = useRef(new Map<string, number>());
  // the room the layout in force was made for, and the widths of its parts
  const laid = useRef<{ parts: string; room: number } | null>(null);
  const said = JSON.stringify(words);
  useLayoutEffect(() => {
    const room = head.current;
    const box = actions.current;
    if (!room || !box) return;
    const now = JSON.parse(said) as HeadWords;
    const nameOf = (part: string) => (part in now ? `${part}:${now[part as keyof HeadWords]}` : part);
    const drawn = [...room.querySelectorAll<HTMLElement>("[data-part]")];
    const measure = () => {
      const widths = drawn.map((part) => [nameOf(part.dataset.part!), part.offsetWidth] as const);
      // (the same words of another width: another typeface or theme. What is folded is measured again)
      if (widths.some(([name, width]) => Math.abs((known.current.get(name) ?? width) - width) > 1)) known.current.clear();
      for (const [name, width] of widths) known.current.set(name, width);
      const wide = (part: string) => known.current.get(nameOf(part));
      const [title, view, order, group, filters, add] = PARTS.map(wide);
      const all = [title, view, order, group, filters, add];
      let next = WHOLE;
      if (!all.includes(undefined)) {
        const sizes: Omit<HeadMeasure, "room"> = {
          low,
          gap: parseFloat(getComputedStyle(room).columnGap) || 0,
          between: parseFloat(getComputedStyle(box).columnGap) || 0,
          title: title!,
          view: view!,
          order: order!,
          group: group!,
          filters: filters!,
          add: add!,
          more: wide("more") ?? SMALL,
          plus: wide("plus") ?? SMALL,
        };
        const parts = JSON.stringify(sizes);
        const held = settledRoom(room.clientWidth, laid.current?.parts === parts ? laid.current.room : null);
        laid.current = { parts, room: held };
        next = headLayout({ ...sizes, room: held });
      }
      setLayout((was) => (JSON.stringify(was) === JSON.stringify(next) ? was : next));
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(room);
    for (const part of drawn) sizes.observe(part);
    return () => sizes.disconnect();
  }, [head, actions, low, said, layout]);
  return layout;
}
