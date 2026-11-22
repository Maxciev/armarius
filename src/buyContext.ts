import { createContext } from "react";

export interface SeriesBuyInfo {
  authors: string[];
  /** ISO 639-1 language of the series' books, when known. */
  language: string | null;
}

export interface BuyContextValue {
  series: Map<string, SeriesBuyInfo>;
  preferredStore: string | null;
}

/** What the "Where to buy" panel needs about each series, shared from the app. */
export const BuyContext = createContext<BuyContextValue>({ series: new Map(), preferredStore: null });
