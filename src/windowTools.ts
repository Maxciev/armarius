// What only the window can do for an assistant, by the kind the bridge asks it under
// (`connector.ts`, which reads this file the first time one is asked for).

import { LAYOUT_KINDS } from "./layoutTools";
import { THEME_KINDS } from "./themeTools";
import { PICTURE_KINDS } from "./trials";

export const WINDOW_KINDS = { ...THEME_KINDS, ...LAYOUT_KINDS, ...PICTURE_KINDS };
