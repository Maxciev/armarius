// Back and forward: the pages gone through, each kept as it was when it was left.

export interface Trail<S> {
  stops: S[];
  /** Where one is among the stops. */
  at: number;
}

/** How many pages are kept: the oldest are forgotten first. */
export const TRAIL_LIMIT = 100;

export function startTrail<S>(first: S): Trail<S> {
  return { stops: [first], at: 0 };
}

export function currentStop<S>(trail: Trail<S>): S {
  return trail.stops[trail.at];
}

/**
 * Going to a new page. `here` is the page being left, as it is now (its place, its search): it
 * replaces what was kept of it. The pages one had gone back from are forgotten, as in a browser.
 */
export function visit<S>(trail: Trail<S>, here: S, next: S): Trail<S> {
  const stops = [...trail.stops.slice(0, trail.at), here, next].slice(-TRAIL_LIMIT);
  return { stops, at: stops.length - 1 };
}

/** The page being shown changed without one leaving it (a search typed, an order chosen). */
export function amend<S>(trail: Trail<S>, here: S): Trail<S> {
  return { stops: trail.stops.map((stop, i) => (i === trail.at ? here : stop)), at: trail.at };
}

/**
 * Back (-1) or forward (1). Stops that `stillThere` refuses (a book removed since) are passed
 * over. Null when there is nowhere to go.
 */
export function step<S>(trail: Trail<S>, here: S, by: -1 | 1, stillThere: (stop: S) => boolean = () => true): Trail<S> | null {
  let at = trail.at + by;
  while (at >= 0 && at < trail.stops.length && !stillThere(trail.stops[at])) at += by;
  if (at < 0 || at >= trail.stops.length) return null;
  return { ...amend(trail, here), at };
}

/** The stop just before this one, when there is one. */
export function previousStop<S>(trail: Trail<S>): S | undefined {
  return trail.stops[trail.at - 1];
}
