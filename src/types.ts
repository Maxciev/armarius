export interface CustomSeries {
  label: string;
  name: string;
  value: string;
  index: number | null;
}

export interface Book {
  id: number;
  title: string;
  sort: string;
  authors: string[];
  authorSort: string;
  series: string | null;
  seriesIndex: number;
  customSeries: CustomSeries[];
  tags: string[];
  languages: string[];
  formats: string[];
  pubdate: string | null;
  added: string | null;
  rating: number | null;
  hasCover: boolean;
  hasComments: boolean;
  path: string;
  uuid: string | null;
}

export interface LibraryView {
  calibreLibrary: string;
  importedAt: number;
  thumbsDir: string;
  books: Book[];
  loadMs: number;
}

export interface ImportReport {
  view: LibraryView;
  thumbsMade: number;
  thumbsReused: number;
  coversFailed: number[];
  seconds: number;
}

export type VolumeStatus = "owned" | "missing" | "upcoming";

export interface Volume {
  position: number;
  title: string;
  date: string | null;
  year: number | null;
  url: string | null;
  status: VolumeStatus;
  ownedBookId: number | null;
  firstSeen: number;
  extra: boolean;
  publisher: string | null;
  isbn: string | null;
}

export interface UnitResult {
  key: string;
  series: string;
  cycle: string | null;
  status: "ok" | "notFound" | "error";
  source: string | null;
  sourceName: string | null;
  sourceUrl: string | null;
  error: string | null;
  checkedAt: number;
  firstCheckedAt: number;
  byCycle: boolean;
  volumes: Volume[];
}

export interface RunSummary {
  startedAt: number;
  finishedAt: number;
  checked: number;
  notFound: number;
  errors: number;
  cancelled: boolean;
}

export interface ReleaseStore {
  units: Record<string, UnitResult>;
  lastRun: RunSummary | null;
}

export type WatchEvent =
  | { kind: "progress"; done: number; total: number; current: string }
  | { kind: "unit"; unit: UnitResult }
  | { kind: "done"; summary: RunSummary };

export type WatchFrequency = "daily" | "weekly" | "monthly" | "off";

export interface Settings {
  hasHardcoverToken: boolean;
  hardcoverTokenFromEnv: boolean;
  watchFrequency: WatchFrequency;
  preferredStore: string | null;
}

export interface Offer {
  store: string;
  title: string;
  url: string;
  formattedPrice: string | null;
}

export interface ImportProgress {
  step: "database" | "covers";
  done: number;
  total: number;
}
