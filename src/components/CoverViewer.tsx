import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { sayFailed } from "../messages";
import { Dialog } from "./Dialog";

/** One cover that can be looked at in large. */
export interface ViewCover {
  key: string;
  /** What it is, in words: "Current cover", "Apple Books US"… */
  label: string;
  w?: number;
  h?: number;
  /** A small picture, shown until the large one is there. */
  thumb?: string | null;
  /** The picture at full size: its address, or the way to fetch its file from the library. */
  full: string | (() => Promise<ArrayBuffer>) | null;
  /** It can be chosen from the viewer. */
  choosable?: boolean;
}

interface Props {
  covers: ViewCover[];
  /** The cover the viewer opens on. */
  start: string;
  /** The cover chosen now, and the way to choose another from here. */
  chosen?: string | null;
  onChoose?: (key: string) => void;
  onClose: () => void;
}

/** How much larger than the window a picture is shown once clicked. */
const ZOOM = 2.5;

/**
 * Covers in large, over the whole window: one at a time, or two side by side to compare them.
 * A click on a picture closes the viewer: one click to look, one click to come back. "Closer
 * view" enlarges the pictures further; two pictures side by side then move together.
 */
export function CoverViewer({ covers, start, chosen, onChoose, onClose }: Props) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  const [left, setLeft] = useState(start);
  const [right, setRight] = useState<string | null>(null);
  const [zoomed, setZoomed] = useState(false);
  // pictures fetched from the library, kept while the viewer is open
  const [files, setFiles] = useState<Record<string, string>>({});
  // large pictures that could not be had: the small one is shown instead
  const [failed, setFailed] = useState<Record<string, boolean>>({});
  const asked = useRef(new Set<string>());
  const made = useRef<string[]>([]);
  const frames = useRef<(HTMLDivElement | null)[]>([null, null]);
  const following = useRef(false);

  const index = (key: string) =>
    Math.max(
      0,
      covers.findIndex((c) => c.key === key),
    );
  const shown = [left, right].filter((key): key is string => key !== null).map((key) => covers[index(key)]);

  // the files of the covers shown are fetched once each
  useEffect(() => {
    for (const cover of shown) {
      if (!cover || typeof cover.full !== "function" || asked.current.has(cover.key)) continue;
      asked.current.add(cover.key);
      cover
        .full()
        .then((bytes) => {
          const url = URL.createObjectURL(new Blob([bytes]));
          made.current.push(url);
          setFiles((known) => ({ ...known, [cover.key]: url }));
        })
        .catch((e) => sayFailed(t("said.coverNotShown"), e));
    }
  });
  useEffect(
    () => () => {
      for (const url of made.current) URL.revokeObjectURL(url);
    },
    [],
  );

  const step = (pane: 0 | 1, by: number) => {
    const key = pane === 0 ? left : right;
    if (key === null || covers.length < 2) return;
    const next = covers[(index(key) + by + covers.length) % covers.length].key;
    if (pane === 0) setLeft(next);
    else setRight(next);
  };
  const compare = () => {
    if (right !== null) {
      setRight(null);
      return;
    }
    // next to the one looked at: the cover chosen, else the one that follows
    const other = chosen && chosen !== left && covers.some((c) => c.key === chosen) ? chosen : covers[(index(left) + 1) % covers.length].key;
    setRight(other);
  };

  // the keyboard: the arrows go from one cover to the next (Escape and Tab are the dialog's)
  const comparing = right !== null;
  const arrows = (e: KeyboardEvent) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return false;
    e.preventDefault();
    const forward = (e.key === "ArrowRight") !== (document.documentElement.dir === "rtl");
    // side by side, the first picture is the one compared to: the arrows change the other
    step(comparing ? 1 : 0, forward ? 1 : -1);
    return true;
  };

  // enlarged: the middle of the picture first
  useLayoutEffect(() => {
    for (const frame of frames.current) {
      if (!frame) continue;
      frame.scrollTop = zoomed ? (frame.scrollHeight - frame.clientHeight) / 2 : 0;
      frame.scrollLeft = zoomed ? (frame.scrollWidth - frame.clientWidth) / 2 : 0;
    }
  }, [zoomed, comparing]);

  /** Two pictures side by side show the same place: one follows the other. */
  const follow = (pane: number) => {
    if (following.current) {
      following.current = false;
      return;
    }
    const [from, to] = [frames.current[pane], frames.current[1 - pane]];
    if (!from || !to) return;
    const share = (at: number, all: number, seen: number) => (all > seen ? at / (all - seen) : 0);
    following.current = true;
    to.scrollTop = share(from.scrollTop, from.scrollHeight, from.clientHeight) * (to.scrollHeight - to.clientHeight);
    to.scrollLeft = share(from.scrollLeft, from.scrollWidth, from.clientWidth) * (to.scrollWidth - to.clientWidth);
  };

  return (
    <Dialog className="viewer" veil={false} label={t("cover.view")} first="[data-first]" onKey={arrows} onClose={onClose} data-comparing={comparing || undefined}>
      <div className="viewer-bar">
        {covers.length > 1 ? (
          <button type="button" className="secondary" aria-pressed={comparing} onClick={compare}>
            {t("cover.compare")}
          </button>
        ) : null}
        <button type="button" className="secondary" aria-pressed={zoomed} onClick={() => setZoomed((z) => !z)}>
          {t("cover.closer")}
        </button>
        <span className="viewer-hint small">{t("cover.closeHint")}</span>
        <button type="button" className="secondary" onClick={onClose} data-first>
          {t("add.close")}
        </button>
      </div>
      <div className="viewer-panes">
        {shown.map((cover, pane) =>
          cover ? (
            <figure key={pane} className="viewer-pane">
              {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- a click on the cover closes it, Escape does from the keyboard */}
              <div
                className={zoomed ? "viewer-frame viewer-zoomed" : "viewer-frame"}
                ref={(el) => {
                  frames.current[pane] = el;
                }}
                onScroll={() => follow(pane)}
                onClick={onClose}
              >
                <img
                  key={cover.key}
                  src={(failed[cover.key] ? null : typeof cover.full === "string" ? cover.full : files[cover.key]) ?? cover.thumb ?? undefined}
                  alt={cover.label}
                  referrerPolicy="no-referrer"
                  onError={() => setFailed((known) => (known[cover.key] ? known : { ...known, [cover.key]: true }))}
                  // the small picture stands in until the large one is there
                  style={{ backgroundImage: cover.thumb ? `url("${cover.thumb}")` : undefined, ...(zoomed ? { width: `${ZOOM * 100}%`, height: `${ZOOM * 100}%` } : {}) }}
                />
              </div>
              <figcaption className="viewer-caption">
                <div className="viewer-row">
                  {covers.length > 1 ? (
                    <button type="button" className="secondary viewer-step" onClick={() => step(pane as 0 | 1, -1)} aria-label={t("cover.previous")} title={t("cover.previous")}>
                      <span aria-hidden="true">‹</span>
                    </button>
                  ) : null}
                  <span className="viewer-what">
                    <strong>
                      <bdi>{cover.label}</bdi>
                    </strong>
                    {cover.w && cover.h ? (
                      <span>
                        {nf.format(cover.w)} × {nf.format(cover.h)} px
                      </span>
                    ) : null}
                    {covers.length > 1 ? (
                      <span className="viewer-count">
                        {nf.format(index(cover.key) + 1)} / {nf.format(covers.length)}
                      </span>
                    ) : null}
                  </span>
                  {covers.length > 1 ? (
                    <button type="button" className="secondary viewer-step" onClick={() => step(pane as 0 | 1, 1)} aria-label={t("cover.next")} title={t("cover.next")}>
                      <span aria-hidden="true">›</span>
                    </button>
                  ) : null}
                </div>
                {onChoose ? (
                  <div className="viewer-row viewer-pick">
                    {cover.choosable ? (
                      chosen === cover.key ? (
                        <span className="badge-ok">{t("cover.chosen")}</span>
                      ) : (
                        <button type="button" className="primary" onClick={() => onChoose(cover.key)}>
                          {t("cover.choose")}
                        </button>
                      )
                    ) : null}
                  </div>
                ) : null}
              </figcaption>
            </figure>
          ) : null,
        )}
      </div>
    </Dialog>
  );
}

interface TileProps {
  thumb: string | null;
  /** Shown as the one chosen. */
  checked?: boolean;
  /** The way to choose it; without one, the cover can only be looked at. */
  onChoose?: () => void;
  /** Opens it in large. */
  onView: () => void;
  /** What is said under the picture. */
  children: ReactNode;
  /** What comes under the tile's own words (a box to tick, a button). */
  after?: ReactNode;
}

/**
 * A cover among others: its picture opens it in large, the words under it choose it.
 */
export function CoverTile({ thumb, checked, onChoose, onView, children, after }: TileProps) {
  const { t } = useTranslation();
  return (
    <div className="cover-cell" data-chosen={checked || undefined}>
      <button type="button" className="cover-zoom" onClick={onView} aria-label={t("cover.view")} title={t("cover.view")}>
        {thumb ? <img src={thumb} alt="" loading="lazy" referrerPolicy="no-referrer" /> : <span className="book-nocover" aria-hidden="true" />}
      </button>
      {onChoose ? (
        <button type="button" role="radio" aria-checked={!!checked} className="cover-choice" onClick={onChoose}>
          <span className="cover-pick">{checked ? t("cover.chosen") : t("cover.choose")}</span>
          {children}
        </button>
      ) : (
        <div className="cover-choice cover-fixed">{children}</div>
      )}
      {after}
    </div>
  );
}
