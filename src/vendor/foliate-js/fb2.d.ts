// foliate-js's reading of an FB2 (see README.md in this folder), typed for the tests.

import type { FoliateBook } from "./view.js";

export function makeFB2(blob: Blob): Promise<FoliateBook>;
