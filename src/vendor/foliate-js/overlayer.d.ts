// The part of foliate-js's drawing over the text (see README.md in this folder) that Armarius uses, typed.

import type { Overlayer as Drawn } from "./view.js";

export class Overlayer implements Drawn {
  readonly element: SVGElement;
  add: Drawn["add"];
  remove: Drawn["remove"];
  hitTest: Drawn["hitTest"];
}
