// What `App.tsx`'s routing draws besides the pages of books: the pages loaded when they are asked
// for, the frame a page shows meanwhile, the welcome of a window with no library yet, and what
// stands at the top of every page.

import { Suspense, lazy, useState, type ComponentProps, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useTyped } from "../typed";
import { LANGUAGES } from "../i18n";
import type { useAdding } from "../useAdding";
import type { useUpdates } from "../updates";
import type { LibraryView } from "../types";
import { LibraryChooser } from "./LibraryChooser";
import { NavIcon, type NavIconName } from "./NavIcon";
import { UpdateBanner } from "./UpdateNotice";
import { AddResult } from "./AddResult";
import { AdoptResult } from "./AdoptResult";
import { loadEditDialog } from "./EditBooks";
import { loadFieldInputs, loadFinishedDays, loadRatingCard } from "./BookPage";
import { loadToReadList } from "./LibraryPage";
import { loadFieldFilters } from "./FindControls";

// (the wall grouped, read when the wall is first grouped: session 35)
export const loadGroupedWall = () => import("./GroupedWall");
export const GroupedWall = lazy(() => loadGroupedWall().then((m) => ({ default: m.GroupedWall })));

// (the reader and its engine are only loaded when a book is opened)
export const BookReader = lazy(() => import("./BookReader"));

// The pages one goes to now and then are loaded when they are asked for, each a file of its own:
// the window's first file is smaller, and opens sooner. Once the library is shown they are read
// ahead, when the window has nothing else to do (see `readAhead`), so that going there is not
// slower; a page asked before shows its head meanwhile (`PageFrame`).
const loadSettingsPage = () => import("./SettingsPage");
const loadSortPage = () => import("./SortPage");
const loadReaderPage = () => import("./ReaderPage");
const loadMissingPage = () => import("./MissingPage");
const loadTagsPage = () => import("./TagsPage");
const loadTaking = () => import("./Taking");
const loadTextPage = () => import("./TextPage");
// (the home page too: when Armarius opens on it, its file is read as soon as that is known, with
// the library, see `useOpening`)
export const loadHomePage = () => import("./HomePage");
// (the palette too, opened by Ctrl+K, and the dialog of the books chosen: read ahead with them)
// (the palette once read: drawn at once from then on, as it was when it was in the first file)
let paletteRead: typeof import("./Palette") | null = null;
const loadPalette = () => import("./Palette").then((m) => (paletteRead = m));
export const SettingsPage = lazy(() => loadSettingsPage().then((m) => ({ default: m.SettingsPage })));
export const SortPage = lazy(() => loadSortPage().then((m) => ({ default: m.SortPage })));
export const ReaderPage = lazy(() => loadReaderPage().then((m) => ({ default: m.ReaderPage })));
export const MissingPage = lazy(() => loadMissingPage().then((m) => ({ default: m.MissingPage })));
export const TagsPage = lazy(() => loadTagsPage().then((m) => ({ default: m.TagsPage })));
export const HomePage = lazy(() => loadHomePage().then((m) => ({ default: m.HomePage })));
export const TextPage = lazy(() => loadTextPage().then((m) => ({ default: m.TextPage })));
const Taking = lazy(() => loadTaking().then((m) => ({ default: m.Taking })));
// (the Library's line of the text, read when the text's index is first there to answer)
export const AlsoInText = lazy(() => import("./AlsoInText").then((m) => ({ default: m.AlsoInText })));
const loadMyReading = () => import("./MyReading");
export const MyReading = lazy(() => loadMyReading().then((m) => ({ default: m.MyReading })));
const loadShortcuts = () => import("./ShortcutsDialog");
export const ShortcutsDialog = lazy(() => loadShortcuts().then((m) => ({ default: m.ShortcutsDialog })));
const PaletteLoaded = lazy(() => loadPalette().then((m) => ({ default: m.Palette })));

/** Reads the pages loaded when asked, once the window is idle; returns what stops it. */
export function readAhead(): () => void {
  const read = () => {
    for (const load of [
      loadSettingsPage,
      loadSortPage,
      loadReaderPage,
      loadMissingPage,
      loadTagsPage,
      loadTextPage,
      loadMyReading,
      loadToReadList,
      loadRatingCard,
      loadFinishedDays,
      loadHomePage,
      loadPalette,
      loadShortcuts,
      loadEditDialog,
      loadGroupedWall,
      loadFieldInputs,
      loadFieldFilters,
    ])
      load().catch(() => {
        // (asked again when the page is)
      });
  };
  if (typeof window.requestIdleCallback === "function") {
    const idle = window.requestIdleCallback(read, { timeout: 4000 });
    return () => window.cancelIdleCallback(idle);
  }
  const timer = window.setTimeout(read, 1500);
  return () => window.clearTimeout(timer);
}

/** A page while it is loaded, or while the library opens: its head, and nothing under it yet. */
export function PageFrame({ title, sign }: { title: string; sign?: NavIconName }) {
  return (
    <header className="page-head" aria-busy="true">
      <div>
        <h1 className={sign && "signed"}>
          {sign ? <NavIcon name={sign} /> : null}
          {title}
        </h1>
      </div>
    </header>
  );
}

/** Draws with the words typed: the pages that list series, authors or volumes, drawn again at each key (the library's page is not). */
export function WithWords({ children }: { children: (words: string) => ReactNode }) {
  return <>{children(useTyped())}</>;
}

interface WelcomeProps extends Pick<ComponentProps<typeof LibraryChooser>, "adoption" | "onAdopt"> {
  phone: boolean;
  /** The library books are taken into, on a phone. */
  onLibrary: (view: LibraryView) => void;
}

/** No library yet: the language, and the folder to choose or to make; on a phone, the computer to take books from. */
export function Welcome({ adoption, onAdopt, phone, onLibrary }: WelcomeProps) {
  const { t, i18n } = useTranslation();
  return (
    <section className="empty welcome">
      <label className="language welcome-language">
        <span className="foot-label">{t("foot.language")}</span>
        <select value={i18n.language} onChange={(e) => i18n.changeLanguage(e.currentTarget.value)}>
          {LANGUAGES.map((l) => (
            <option key={l.code} value={l.code} lang={l.code}>
              {l.name}
            </option>
          ))}
        </select>
      </label>
      {phone ? (
        <>
          <h1>{t("taking.title")}</h1>
          <p className="lead">{t("taking.intro")}</p>
          <Suspense fallback={null}>
            <Taking onLibrary={onLibrary} />
          </Suspense>
        </>
      ) : (
        <>
          {/* (the folder being read: what is happening, and nothing left to choose) */}
          <h1>{t(adoption.running ? "welcome.stepRead" : "welcome.title")}</h1>
          {adoption.running ? null : <p className="lead">{t("welcome.intro")}</p>}
          <LibraryChooser adoption={adoption} onAdopt={onAdopt} first />
          {adoption.running ? null : <p className="muted">{t("welcome.none")}</p>}
        </>
      )}
    </section>
  );
}

type Adding = ReturnType<typeof useAdding>;

interface NoticesProps extends Pick<Adding, "dropping" | "added" | "setAdded" | "adopted" | "setAdopted"> {
  updates: ReturnType<typeof useUpdates>;
  /** "Organize": the books in "To organize". */
  startSort: (ids: number[], name: string) => void;
}

/** What stands at the top of every page: books being dropped, a new version, books added, a folder taken in. */
export function Notices({ dropping, added, setAdded, adopted, setAdopted, updates, startSort }: NoticesProps) {
  const { t } = useTranslation();
  // "Later": the new version is not offered again until Armarius starts again
  const [updateLater, setUpdateLater] = useState(false);
  return (
    <>
      {dropping ? (
        <div className="drop-overlay" role="status">
          <span>{t("add.dropHere")}</span>
        </div>
      ) : null}
      {/* (what is being done, and the folder's state, are at the bottom of the menu: `UnderWay`) */}
      {updateLater && updates.state.phase === "available" ? null : <UpdateBanner updates={updates} onLater={() => setUpdateLater(true)} />}
      {added ? (
        <AddResult
          report={added}
          onClose={() => setAdded(null)}
          onOrganize={(ids) => {
            setAdded(null);
            startSort(ids, "");
          }}
        />
      ) : null}
      {adopted ? (
        <AdoptResult
          report={adopted}
          onClose={() => setAdopted(null)}
          onOrganize={() => {
            setAdopted(null);
            startSort([], "");
          }}
        />
      ) : null}
    </>
  );
}

/** The palette (Ctrl+K): drawn at once once its file is read (`lazy` would wait for it the first time even then). */
export function Palette(props: ComponentProps<typeof PaletteLoaded>) {
  return paletteRead ? <paletteRead.Palette {...props} /> : <PaletteLoaded {...props} />;
}
