// The part of foliate-js's CFIs (see README.md in this folder) that Armarius uses, typed.

/** The start of a place, or its end: a place that covers a passage made a point. */
export function collapse(cfi: string, toEnd?: boolean): string;
/** Which of two places of one file comes first: under 0, the first; 0, the same; over 0, the second. */
export function compare(a: string, b: string): number;
