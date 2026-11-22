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

export interface ImportProgress {
  step: "base" | "couvertures";
  done: number;
  total: number;
}
