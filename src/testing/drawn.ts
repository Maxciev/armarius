// The attributes of a drawing (`dress.ts`) as the stylesheet names them, for the tests that read its rules.

import { ATTRIBUTES } from "../dress";

/** "windowLayout", a name of `dataset`, as an attribute: `data-window-layout`. */
export const attribute = (name: string) => `data-${name.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`)}`;
/** An attribute of a drawing in a selector: its name, and the value it asks for (none: any). */
export const DRAWN = new RegExp(`\\[(${ATTRIBUTES.map(attribute).join("|")})(?:="([\\w-]+)")?\\]`, "g");
/** Whether a rule is a piece of a drawing: asked for by one of its values, a `:not()` aside. */
export const isDrawn = (selector: string) => selector.replace(/:not\((?:[^()]|\([^)]*\))*\)/g, "").search(DRAWN) >= 0;
