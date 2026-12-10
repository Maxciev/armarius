import { createContext } from "react";

export interface SeriesBuyInfo {
  authors: string[];
  /** ISO 639-1 language of the series' books, when known. */
  language: string | null;
}

export interface BuyContextValue {
  /** What is known of a series' books (its main authors, their language), asked of the index when a panel opens. */
  series: (name: string) => Promise<SeriesBuyInfo>;
  preferredStore: string | null;
}

/** What the "Where to buy" panel needs about each series, shared from the app. */
export const BuyContext = createContext<BuyContextValue>({ series: () => Promise.resolve({ authors: [], language: null }), preferredStore: null });
