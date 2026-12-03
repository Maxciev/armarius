import { useEffect, useRef, useState, type PointerEvent } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { tileSize } from "../wallpaperFit";
import { COVER_MIN, hangModes, hangWallpaper, keepHung, readWallpaper, type HangMode, type HungWallpaper, type KeptWallpaper, type WallpaperReading, type Zone } from "../wallpapers";

interface Props {
  file: File;
  /** The wallpaper was hung and is kept. */
  onKept: (kept: KeptWallpaper) => void;
  onClose: () => void;
}

// a few books for the preview's shelves: their size is the size of a cover in the library
// (few of them: it is the paper one has come to look at)
const SHELVES = [
  ["#7a3b2e", "#2f4f6f", "#c9a24a"],
  ["#44604f", "#a8643a"],
];

/**
 * The image, with a frame drawn over it by dragging: the part of it that is the paper alone.
 * (A photograph of a room shows a desk, a lamp, a skirting board: nothing can tell them from the
 * drawing of the paper as surely as the person who chose it.)
 */
function CropBox({ url, zone, onZone, label }: { url: string; zone: Zone | null; onZone: (zone: Zone) => void; label: string }) {
  const box = useRef<HTMLDivElement>(null);
  const from = useRef<[number, number] | null>(null);
  const at = (e: PointerEvent): [number, number] => {
    const r = box.current!.getBoundingClientRect();
    const share = (v: number) => Math.min(1, Math.max(0, v));
    return [share((e.clientX - r.left) / r.width), share((e.clientY - r.top) / r.height)];
  };
  return (
    <div
      className="hang-crop"
      ref={box}
      role="img"
      aria-label={label}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        from.current = at(e);
      }}
      onPointerMove={(e) => {
        if (!from.current) return;
        const [x, y] = at(e);
        const [fx, fy] = from.current;
        onZone([Math.min(fx, x), Math.min(fy, y), Math.max(fx, x), Math.max(fy, y)]);
      }}
      onPointerUp={() => (from.current = null)}
      onPointerCancel={() => (from.current = null)}
    >
      <img src={url} alt="" draggable={false} />
      {zone ? (
        <span className="hang-crop-frame" style={{ left: `${zone[0] * 100}%`, top: `${zone[1] * 100}%`, width: `${(zone[2] - zone[0]) * 100}%`, height: `${(zone[3] - zone[1]) * 100}%` }} />
      ) : null}
    </div>
  );
}

/**
 * Hanging one's own wallpaper: the image is read, its repeat looked for, and the result shown on
 * a piece of bookcase before anything is kept. Armarius says what it found, and nothing is hung
 * unseen: where the motif does not repeat in the image, the choice is the user's, with the
 * preview to judge by.
 */
export function WallpaperImport({ file, onKept, onClose }: Props) {
  const { t } = useTranslation();
  const root = useRef<HTMLDivElement>(null);
  const [reading, setReading] = useState<WallpaperReading | "bad" | null>(null);
  const [mode, setMode] = useState<HangMode>("match");
  const [hung, setHung] = useState<HungWallpaper | null>(null);
  // CSS pixels for one pixel of the picture
  const [size, setSize] = useState(0.5);
  const [keeping, setKeeping] = useState(false);
  const [notKept, setNotKept] = useState(false);
  // the part of the image that is read (the whole of it to begin with), and the frame being drawn
  const [zone, setZone] = useState<Zone | null>(null);
  const [cropping, setCropping] = useState(false);
  const [frame, setFrame] = useState<Zone | null>(null);
  const [image, setImage] = useState("");
  useEffect(() => {
    const url = URL.createObjectURL(file);
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the picture's address lives as long as the file is shown
    setImage(url);
    return () => URL.revokeObjectURL(url);
  }, [file]);

  useEffect(() => {
    let alive = true;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- another file or frame: the reading of the one before goes
    setReading(null);
    void readWallpaper(file, zone ?? undefined).then((read) => {
      if (!alive) return;
      if (!read) {
        setReading("bad");
        return;
      }
      const first = hangModes(read)[0];
      // one motif about 360 pixels wide to begin with, and never so enlarged that it blurs
      const motif = first === "match" ? tileSize(read.picture.width, read.picture.height, read.fit, "match")[0] : first === "drawn" && read.drawn ? read.drawn.motif : read.picture.width;
      // (a motif of the drawing alone is one shape, not a whole composition: half as wide)
      setSize(Math.min(0.75, Math.max(0.1, (first === "drawn" ? 180 : 360) / motif)));
      setMode(first);
      setReading(read);
    });
    return () => {
      alive = false;
    };
  }, [file, zone]);

  useEffect(() => {
    if (!reading || reading === "bad") return;
    let alive = true;
    let made: HungWallpaper | null = null;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- another reading or way of hanging: the wallpaper hung before goes
    setHung(null);
    void hangWallpaper(reading, mode)
      .then((h) => {
        made = h;
        if (alive) setHung(h);
        else URL.revokeObjectURL(h.url);
      })
      .catch(() => {
        if (alive) setReading("bad");
      });
    return () => {
      alive = false;
      if (made) URL.revokeObjectURL(made.url);
    };
  }, [reading, mode]);

  // the keyboard: Escape closes, and Tab stays in the window while it is open
  const close = useRef(onClose);
  // eslint-disable-next-line react-hooks/refs -- the latest `onClose`, for the listeners set up once: written at each drawing on purpose
  close.current = onClose;
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    root.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close.current();
      } else if (e.key === "Tab" && root.current) {
        const stops = [...root.current.querySelectorAll<HTMLElement>("button:not([disabled]), input:not([disabled])")];
        const [first, last] = [stops[0], stops[stops.length - 1]];
        if (e.shiftKey && (document.activeElement === first || document.activeElement === root.current)) {
          e.preventDefault();
          last?.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first?.focus();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      before?.focus?.();
    };
  }, []);

  const read = reading && reading !== "bad" ? reading : null;
  const width = hung && hung.mode !== "cover" ? (hung.tile.width / hung.scale) * size : 0;
  const back = !hung ? undefined : hung.mode === "cover" ? `url("${hung.url}") center / cover no-repeat` : `url("${hung.url}") 0 0 / ${width}px auto`;

  // a frame too small to hold a motif is not one
  const framed = frame && frame[2] - frame[0] >= 0.1 && frame[3] - frame[1] >= 0.1 ? frame : null;
  const crop = (to: Zone | null) => {
    setCropping(false);
    setZone(to);
  };

  const keep = async () => {
    if (!read || !hung || keeping) return;
    setKeeping(true);
    setNotKept(false);
    const kept = await keepHung(read, hung, width);
    setKeeping(false);
    if (kept) onKept(kept);
    else setNotKept(true);
  };

  return createPortal(
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- a click beside the window closes it, Escape does from the keyboard
    <div className="veil" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="panel hang" role="dialog" aria-modal="true" aria-labelledby="hang-title" ref={root} tabIndex={-1}>
        <h2 id="hang-title">{t("settings.hang.title")}</h2>
        {reading === "bad" ? (
          <p className="banner banner-error" role="alert">
            {t("settings.wallpaperBad")}
          </p>
        ) : cropping ? (
          <>
            <p className="muted small">{t("settings.hang.cropHint")}</p>
            <CropBox url={image} zone={frame} onZone={setFrame} label={t("settings.hang.crop")} />
            <div className="hang-crop-actions">
              <button type="button" className="chip" onClick={() => crop(null)}>
                {t("settings.hang.cropAll")}
              </button>
              <button type="button" className="chip" aria-pressed={!!framed} disabled={!framed} onClick={() => crop(framed)}>
                {t("settings.hang.cropKeep")}
              </button>
            </div>
          </>
        ) : !read ? (
          <p className="muted" role="status">
            {t("settings.hang.reading")}
          </p>
        ) : (
          <>
            <p className={read.found === "straight" || read.found === "drop" || read.found === "ready" || read.found === "drawing" ? "banner banner-ok" : "banner"} role="status">
              {t(`settings.hang.found.${read.found}`)}
            </p>
            <div className="hang-crop-tip">
              <span className="muted small">{t("settings.hang.cropTip")}</span>
              <button
                type="button"
                className="chip"
                onClick={() => {
                  setFrame(zone);
                  setCropping(true);
                }}
              >
                {t("settings.hang.crop")}
              </button>
            </div>
            <div className="hang-preview" style={{ background: back }} aria-busy={!hung} role="img" aria-label={t("settings.hang.preview")}>
              {SHELVES.map((books, row) => (
                <div className="hang-shelf" key={row} aria-hidden="true">
                  {books.map((colour, i) => (
                    <i key={colour} style={{ background: colour, height: 118 + ((i * 7 + row * 5) % 4) * 6 }} />
                  ))}
                </div>
              ))}
            </div>
            <div className="hang-row">
              <span className="foot-label" id="hang-how">
                {t("settings.hang.how")}
              </span>
              <div className="chips" role="radiogroup" aria-labelledby="hang-how">
                {hangModes(read).map((m) => {
                  const small = m === "cover" && !read.covers;
                  return (
                    <button
                      key={m}
                      type="button"
                      role="radio"
                      className="chip"
                      aria-checked={mode === m}
                      disabled={small}
                      title={small ? t("settings.hang.coverSmall", { min: COVER_MIN }) : undefined}
                      onClick={() => setMode(m)}
                    >
                      {t(`settings.hang.modes.${m}`)}
                    </button>
                  );
                })}
              </div>
            </div>
            <p className="muted small hang-hint">{t(`settings.hang.hints.${mode}`)}</p>
            {mode !== "cover" ? (
              <label className="hang-row">
                <span className="foot-label">{t("settings.hang.size")}</span>
                <input type="range" className="hang-size" min={0.05} max={1.5} step={0.01} value={size} onChange={(e) => setSize(Number(e.currentTarget.value))} />
              </label>
            ) : null}
            {notKept ? (
              <p className="banner banner-error" role="alert">
                {t("settings.hang.notKept")}
              </p>
            ) : null}
          </>
        )}
        <div className="hang-actions">
          <button type="button" className="secondary" onClick={onClose}>
            {t("book.cancel")}
          </button>
          {read && !cropping ? (
            <button type="button" className="primary" disabled={!hung || keeping} onClick={() => void keep()}>
              {t("settings.hang.hang")}
            </button>
          ) : null}
        </div>
      </div>
    </div>,
    document.body,
  );
}
