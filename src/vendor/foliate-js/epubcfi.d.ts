// The part of foliate-js's CFIs (see README.md in this folder) that Armarius uses, typed.

/** The start of a place, or its end: a place that covers a passage made a point. */
export function collapse(cfi: string, toEnd?: boolean): string;
/** Which of two places of one file comes first: under 0, the first; 0, the same; over 0, the second. */
export function compare(a: string, b: string): number;

/** The steps of a place; of one that covers a passage, those of what holds it, its start and its end. */
export type Steps = unknown[] & { parent?: Steps };
export function parse(cfi: string): Steps;
/** Two places, one in what the other leads to, as one. */
export function joinIndir(...cfis: string[]): string;
export function fromRange(range: Range): string;
export function toRange(doc: Document, steps: Steps): Range;
/** The place of a part of a book that gives none. */
export const fake: { fromIndex(index: number): string; toIndex(step: unknown): number };
