import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { LibraryChanged, LibraryView, ScanReport, Settings, WatchFrequency } from "../types";
import { onPhone } from "../phone";
import { settingsParts, type SettingsPart } from "../view";
import { LibraryFolder } from "./LibraryFolder";
import type { Adoption } from "./LibraryChooser";
import { ThisComputer } from "./ThisComputer";
import { UpdateSettings } from "./UpdateNotice";
import type { Updates } from "../updates";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { faultActions } from "../faults";
import { LANGUAGES } from "../i18n";
import { READ_BY_A_SPEAKER } from "../languages";
import { addCustomTheme, removeCustomTheme, useCustomThemes } from "../customThemes";
import { composition, themeFile, type Theme } from "../theme";
import { themePrompt } from "../themeFormat";
import { OPENINGS, keepSettings, useWindowSetting } from "../windowSettings";
import { LEGACY_ID, keptWallpapers, removeWallpaper, wallpaperUrl, wallpapersReady } from "../wallpapers";
import { WallpaperImport } from "./WallpaperImport";
import { ALL_THEMES, LookGallery, ThemeSample } from "./Looks";
import {
  BUILT_IN_ORDER,
  COLUMN_ORDER,
  COLUMNS,
  LEATHER_ORDER,
  LEATHERS,
  PAINT_ORDER,
  PAINTS,
  PRESETS,
  WALLPAPER_ORDER,
  wallColour,
  readThemeFile,
  type Back,
  type BuiltInTheme,
  type ColumnMaterial,
  type ThemeFile,
} from "../themes";
import { drawTexture, drawWallpaper } from "../textures";
import { STORE_IDS, STORE_NAMES, type StoreId } from "../stores";
import { CONTACT, reportProblem } from "../report";
import { ACCENTS, ACCENT_SWATCH, DENSITIES, EVENING_MODES, UI_SIZES, type Design } from "../design";
import { READER_COLORS, addedByHand, autoReaderColor, dotStyle, readerColor, readerInitial, type KnownReader } from "../readers";
import { AssistantPart } from "./Assistant";
import { SharingPart } from "./Sharing";
import { KoboSync } from "./KoboSync";
import { MySetup } from "./MySetup";
import { PeoplePart, ReaderPerson } from "./People";
import { usePeople, usePeopleAway } from "../people";
import { AddReader, AddressField, KindleNote, MailAccountPart } from "./ByMail";
import { Shortcuts } from "./Shortcuts";
import { Licences } from "./Licences";
import { Guide } from "./Guide";
import { Privacy } from "./Privacy";

interface Props {
  /** The part shown (Look when none is asked for). */
  part?: SettingsPart;
  onPart: (part: SettingsPart) => void;
  settings: Settings | null;
  onChange: (settings: Settings) => void;
  /** The provider of the mail account no longer takes the leave given by signing in. */
  onMailSignInLost: () => void;
  lib: LibraryView | null;
  updates: Updates;
  adoption: Adoption;
  onAdopt: (target: string, columns: string[]) => void;
  /** The library books are taken into from a computer, on a phone. */
  onLibrary: (view: LibraryView) => void;
  rescan: () => Promise<ScanReport | null>;
  /** What the window shows of the library changed, from "My library". */
  onLibraryChanged: (changed: LibraryChanged) => void;
  /** A shelf came back from the bin, or was given books, from "My library". */
  onShelvesChanged: () => void;
  theme: Theme;
  onTheme: (theme: Theme) => void;
  design: Design;
  onDesign: (design: Design) => void;
  /** How long the library took to open, shown at the bottom of About. */
  openMs: number | null;
  /** The e-readers the library knows, each with the colour of its mark. */
  readers: KnownReader[];
  onReadersChanged: () => void;
}

/**
 * Settings: a list of its parts at the side, one part shown at a time. Each part is a stop of
 * "back" (`View`), so that a link from another page opens the part it is about.
 */
export function SettingsPage({
  part = "look",
  onPart,
  settings,
  onChange,
  onMailSignInLost,
  lib,
  updates,
  adoption,
  onAdopt,
  onLibrary,
  rescan,
  onLibraryChanged,
  onShelvesChanged,
  theme,
  onTheme,
  design,
  onDesign,
  openMs,
  readers,
  onReadersChanged,
}: Props) {
  const { t } = useTranslation();
  let shown: ReactNode;
  switch (part) {
    case "look":
      shown = <LookPart theme={theme} onTheme={onTheme} design={design} onDesign={onDesign} />;
      break;
    case "library":
      shown = (
        <>
          <LibraryFolder
            lib={lib}
            phone={!!updates.info?.phone}
            onLibrary={onLibrary}
            adoption={adoption}
            onAdopt={onAdopt}
            rescan={rescan}
            onChanged={onLibraryChanged}
            onShelvesChanged={onShelvesChanged}
            hardcover={!!settings?.hardcoverShelves}
          />
          {lib ? <ThisComputer /> : null}
        </>
      );
      break;
    case "readers":
      shown = (
        <>
          <ReadersPart readers={readers} onReadersChanged={onReadersChanged} />
          <MailAccountPart settings={settings} onChange={onChange} onLost={onMailSignInLost} />
        </>
      );
      break;
    case "people":
      shown = <PeoplePart library={!!lib} settings={settings} onSettings={onChange} readers={readers} onReadersChanged={onReadersChanged} />;
      break;
    case "sources":
      shown = <SourcesPart settings={settings} onChange={onChange} />;
      break;
    case "language":
      shown = <LanguagePart />;
      break;
    case "assistant":
      shown = <AssistantPart settings={settings} onChange={onChange} />;
      break;
    case "sharing":
      shown = <SharingPart settings={settings} onChange={onChange} />;
      break;
    case "about":
      shown = <AboutPart updates={updates} openMs={lib ? openMs : null} />;
      break;
  }
  return (
    <>
      <header className="page-head">
        <h1>{t("settings.title")}</h1>
      </header>
      <div className="settings-layout">
        <nav className="panel settings-parts" aria-label={t("settings.title")}>
          <ul>
            {settingsParts().map((p) => (
              <li key={p}>
                <button type="button" aria-current={p === part ? "page" : undefined} onClick={() => onPart(p)}>
                  {t(`settings.parts.${p}`)}
                </button>
              </li>
            ))}
          </ul>
        </nav>
        <div className="settings-part">{shown}</div>
      </div>
    </>
  );
}

// ---------------------------------------------------------------- Look

function LookPart({ theme, onTheme, design, onDesign }: { theme: Theme; onTheme: (theme: Theme) => void; design: Design; onDesign: (design: Design) => void }) {
  const { t } = useTranslation();
  // a setup brought back may hold themes and wallpapers: their lists are read again
  const [brought, setBrought] = useState(0);
  return (
    <section className="panel settings" aria-labelledby="t-look">
      <h2 id="t-look">{t("settings.parts.look")}</h2>
      <LookGallery looks={ALL_THEMES} theme={theme} onTheme={onTheme} labelledBy="t-look" />
      {/* (shown, not folded: the bookcases ready made of session 50 are composed here, light oak and the rest) */}
      <h3 id="t-compose" className="settings-sub">
        {t("settings.compose")}
      </h3>
      <BookcaseComposer key={`composer-${brought}`} theme={theme} onTheme={onTheme} />
      <AdvancedLooks key={`advanced-${brought}`} theme={theme} onTheme={onTheme} />

      <h3 id="t-accent" className="settings-sub">
        {t("settings.accent")}
      </h3>
      <div className="swatches" role="radiogroup" aria-labelledby="t-accent">
        {ACCENTS.map((accent) => (
          <button
            key={accent}
            type="button"
            role="radio"
            className="swatch"
            // the first is "the theme's own": it shows that theme's accent, not always a green
            style={{ background: accent === "theme" ? (themeFile(theme)?.colors.accent ?? ACCENT_SWATCH.theme) : ACCENT_SWATCH[accent] }}
            aria-checked={design.accent === accent}
            aria-label={t(`settings.accents.${accent}`)}
            title={t(`settings.accents.${accent}`)}
            onClick={() => onDesign({ ...design, accent })}
          />
        ))}
      </div>

      <h3 id="t-covers" className="settings-sub">
        {t("settings.covers")}
      </h3>
      <div className="chips" role="radiogroup" aria-labelledby="t-covers">
        {DENSITIES.map((density) => (
          <button key={density} type="button" role="radio" className="chip" aria-checked={design.density === density} onClick={() => onDesign({ ...design, density })}>
            {t(`settings.density.${density}`)}
          </button>
        ))}
      </div>
      <label className="check">
        <input type="checkbox" checked={design.shelves} onChange={(e) => onDesign({ ...design, shelves: e.currentTarget.checked })} /> {t("settings.shelves")}
      </label>
      <p className="muted small">{t("settings.coversHint")}</p>

      <h3 id="t-evening" className="settings-sub">
        {t("settings.evening")}
      </h3>
      <p className="muted">{t("settings.eveningHint")}</p>
      <div className="chips" role="radiogroup" aria-labelledby="t-evening">
        {EVENING_MODES.map((mode) => (
          <button key={mode} type="button" role="radio" className="chip" aria-checked={design.evening.mode === mode} onClick={() => onDesign({ ...design, evening: { ...design.evening, mode } })}>
            {t(`settings.eveningMode.${mode}`)}
          </button>
        ))}
      </div>
      {design.evening.mode === "scheduled" ? (
        <p className="evening-hours">
          <label>
            {t("settings.eveningFrom")}{" "}
            <input type="time" value={design.evening.from} onChange={(e) => e.currentTarget.value && onDesign({ ...design, evening: { ...design.evening, from: e.currentTarget.value } })} />
          </label>{" "}
          <label>
            {t("settings.eveningTo")}{" "}
            <input type="time" value={design.evening.to} onChange={(e) => e.currentTarget.value && onDesign({ ...design, evening: { ...design.evening, to: e.currentTarget.value } })} />
          </label>
        </p>
      ) : null}

      <h3 id="t-access" className="settings-sub">
        {t("settings.access")}
      </h3>
      <div className="chips" role="radiogroup" aria-label={t("settings.size")}>
        <span className="muted small">{t("settings.size")}</span>
        {UI_SIZES.map((size) => (
          <button key={size} type="button" role="radio" className="chip" aria-checked={design.size === size} onClick={() => onDesign({ ...design, size })}>
            {t("settings.sizePercent", { size })}
          </button>
        ))}
      </div>
      <label className="check">
        <input type="checkbox" checked={design.highContrast} onChange={(e) => onDesign({ ...design, highContrast: e.currentTarget.checked })} /> {t("settings.contrast")}
      </label>

      <MySetup onBrought={() => setBrought((n) => n + 1)} />
    </section>
  );
}

/** Under "Advanced": the user's own themes, importing one, making one with an AI (the terminal is at the head since session 57b). */
function AdvancedLooks({ theme, onTheme }: { theme: Theme; onTheme: (theme: Theme) => void }) {
  const { t } = useTranslation();
  const custom = useCustomThemes();
  const [copied, setCopied] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const prompt = themePrompt(t("settings.themePromptDescribe"));
  // opened by itself, once, when the theme shown is one of those it holds
  const [opened] = useState(() => theme.startsWith("custom:"));

  const importFile = async (picked: File | undefined) => {
    if (!picked) return;
    let raw: unknown;
    try {
      // (an AI may wrap its answer in a code fence: what is between the braces is the theme)
      const text = await picked.text();
      raw = JSON.parse(text.slice(text.indexOf("{"), text.lastIndexOf("}") + 1));
    } catch {
      sayFailed(t("settings.themeBadFile"), undefined, { about: picked.name });
      return;
    }
    const read = readThemeFile(raw);
    if ("problems" in read) {
      const contrast = read.problems.flatMap((p) => (p.kind === "contrast" ? [t("settings.themeTooLow", { what: t(`settings.contrastChecks.${p.check}`), ratio: p.ratio, min: p.min })] : []));
      sayFailed(contrast.length ? t("settings.themeRefused", { reasons: contrast.join(" ; ") }) : t("settings.themeBadFile"), undefined, { about: picked.name });
      return;
    }
    const id = addCustomTheme(read.theme);
    onTheme(`custom:${id}`);
    say(t("settings.themeImported", { name: read.theme.name }));
  };

  const remove = (id: string) => {
    removeCustomTheme(id);
    if (theme === `custom:${id}`) onTheme("system");
  };

  const card = (value: Theme, file: ThemeFile, name: string, order: number, removable?: string) => (
    <div key={value} style={{ position: "relative" }}>
      <button type="button" role="radio" className="theme-card" aria-checked={theme === value} onClick={() => onTheme(value)}>
        <ThemeSample file={file} order={order} />
        <span className="theme-card-name">{name}</span>
        <span className="theme-card-kind">{t(file.dark ? "settings.themeDark" : "settings.themeLight")}</span>
      </button>
      {removable ? (
        <button type="button" className="theme-remove" aria-label={t("settings.themeRemove", { name })} title={t("settings.themeRemove", { name })} onClick={() => remove(removable)}>
          ×
        </button>
      ) : null}
    </div>
  );

  return (
    <details className="look-more" open={opened}>
      <summary>{t("settings.advanced")}</summary>
      {custom.length ? (
        <div className="theme-gallery" role="radiogroup" aria-label={t("settings.advanced")}>
          {custom.map((c, i) => card(`custom:${c.id}`, c.file, c.file.name, i, c.id))}
        </div>
      ) : null}
      <div className="folder-actions">
        <button type="button" className="secondary" onClick={() => picker.current?.click()}>
          {t("settings.importTheme")}
        </button>
        <input
          ref={picker}
          type="file"
          accept=".json,application/json,text/plain"
          hidden
          onChange={(e) => {
            void importFile(e.currentTarget.files?.[0]);
            e.currentTarget.value = "";
          }}
        />
      </div>
      <details className="theme-ai">
        <summary>{t("settings.themeAi")}</summary>
        <p className="muted">{t("settings.themeAiHint")}</p>
        <pre className="theme-prompt">{prompt}</pre>
        <div className="folder-actions">
          <button
            type="button"
            className="secondary"
            onClick={() => {
              navigator.clipboard.writeText(prompt).then(
                () => setCopied(true),
                (e) => sayFailed(t("said.notCopied"), e),
              );
            }}
          >
            {copied ? t("settings.themeAiCopied") : t("settings.themeAiCopy")}
          </button>
        </div>
      </details>
    </details>
  );
}

/**
 * One part of the composer, folded unless it holds what is worn (lot G of docs/DESIGN-AUDIT.md: some
 * twenty-eight chips were shown at once). Folded, a few of its samples stand beside its name. What
 * is chosen unfolds its part and folds no other: nothing moves under the pointer.
 */
function ComposerPart({ name, current, samples, children }: { name: string; current: boolean; samples: string[]; children: ReactNode }) {
  const [open, setOpen] = useState(current);
  const [was, setWas] = useState(current);
  if (was !== current) {
    setWas(current);
    if (current) setOpen(true);
  }
  return (
    <details className="composer-part" open={open} onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>
        {name}
        <span className="composer-dots" aria-hidden="true">
          {samples.map((sample, i) => (
            <i key={i} style={{ background: sample }} />
          ))}
        </span>
      </summary>
      <div className="composer-family">{children}</div>
    </details>
  );
}

/**
 * Compose one's bookcase: the column's material, then the back. Metal and paper keep their own;
 * a wooden bookcase can be lined with the same wood, a leather, a wall paint (or one's own colour)
 * or a wallpaper (or one's own images, each hung through WallpaperImport and kept on this device).
 */
function BookcaseComposer({ theme, onTheme }: { theme: Theme; onTheme: (theme: Theme) => void }) {
  const { t } = useTranslation();
  const chosen = composition(theme) ?? ((BUILT_IN_ORDER as string[]).includes(theme) ? PRESETS[theme as BuiltInTheme] : null);
  const [column, back] = chosen ?? ["oak", "same"];
  const [kept, setKept] = useState(keptWallpapers);
  // the image a wallpaper is being hung from (the window of WallpaperImport is open)
  const [hanging, setHanging] = useState<File | null>(null);
  // the kept wallpapers' images are read a moment after the page opens: their samples follow
  const [, setRead] = useState(false);
  useEffect(() => {
    let alive = true;
    void wallpapersReady().then(() => alive && setRead(true));
    return () => {
      alive = false;
    };
  }, []);
  const ownId = /^wall-own(?:-(.+))?$/.exec(back);
  const hungId = ownId ? (ownId[1] ?? LEGACY_ID) : null;
  const wallPicker = useRef<HTMLInputElement>(null);
  const ownPaint = /^paint-(#[0-9a-f]{6})$/i.exec(back)?.[1] ?? null;
  // small samples of each material, drawn once
  const samples = useMemo(() => {
    const out: Record<string, string> = {};
    for (const id of COLUMN_ORDER) {
      const c = COLUMNS[id];
      const kind = c.family === "wood" ? "wood" : c.family === "metal" ? "brushed" : "paper";
      out[id] = `${drawTexture(kind, c.base, c.grain, c.strength, { scale: 0.2 })}, ${c.base}`;
    }
    for (const id of LEATHER_ORDER) out[id] = `${drawTexture("leather", LEATHERS[id].base, LEATHERS[id].grain, 0.7, { scale: 0.2 })}, ${LEATHERS[id].base}`;
    for (const id of PAINT_ORDER) out[`paint-${id}`] = wallColour(PAINTS[id]);
    for (const id of WALLPAPER_ORDER) out[`wall-${id}`] = drawWallpaper(id, { scale: 0.5 }).replace(/ 0 0 \/ \d+px \d+px$/, " center / 44px 44px");
    return out;
  }, []);
  const choose = (c: ColumnMaterial, b: Back) => onTheme(`compose:${c}:${COLUMNS[c].family === "wood" ? b : "same"}`);
  const pick = (key: string, label: string, pressed: boolean, onClick: () => void, sample?: string) => (
    <button key={key} type="button" role="radio" className="chip material" aria-checked={pressed} onClick={onClick}>
      <i style={{ background: sample ?? samples[key] ?? COLUMNS[column].base }} aria-hidden="true" />
      {label}
    </button>
  );
  const families = ["wood", "metal", "paper"] as const;
  const wood = COLUMNS[column].family === "wood";

  const takeDown = (id: string) => {
    // the back it lined goes back to the bookcase's own wood
    if (chosen && hungId === id) choose(column, "same");
    void removeWallpaper(id).then(() => setKept(keptWallpapers()));
  };

  return (
    <div className="composer">
      <p className="muted">{t("settings.composeHint")}</p>
      <div className="composer-row">
        <span className="foot-label" id="t-column">
          {t("settings.column")}
        </span>
        <div className="composer-parts" role="radiogroup" aria-labelledby="t-column">
          {families.map((family) => {
            const ids = COLUMN_ORDER.filter((id) => COLUMNS[id].family === family);
            return (
              <ComposerPart key={family} name={t(`settings.families.${family}`)} current={COLUMNS[column].family === family} samples={ids.map((id) => samples[id])}>
                {ids.map((id) => pick(id, t(`settings.materials.${id}`), !!chosen && column === id, () => choose(id, back)))}
              </ComposerPart>
            );
          })}
        </div>
      </div>
      <div className="composer-row">
        <span className="foot-label" id="t-back">
          {t("settings.back")}
        </span>
        <div className="composer-parts" role="radiogroup" aria-labelledby="t-back">
          <span className="composer-family">{pick(column, t(`settings.sameMaterial.${COLUMNS[column].family}`), !!chosen && back === "same", () => choose(column, "same"))}</span>
          {wood ? (
            <>
              <ComposerPart name={t("settings.orLeather")} current={(LEATHER_ORDER as string[]).includes(back)} samples={LEATHER_ORDER.map((id) => samples[id])}>
                {LEATHER_ORDER.map((id) => pick(id, t(`settings.leathers.${id}`), !!chosen && back === id, () => choose(column, id)))}
              </ComposerPart>
              <ComposerPart name={t("settings.orPaint")} current={back.startsWith("paint-")} samples={PAINT_ORDER.map((id) => samples[`paint-${id}`])}>
                {PAINT_ORDER.map((id) => pick(`paint-${id}`, t(`settings.paints.${id}`), !!chosen && back === `paint-${id}`, () => choose(column, `paint-${id}`)))}
                {/* (a field and its name; the paint in use is said by the field, as the others say theirs) */}
                <label className="chip material">
                  <i style={{ background: ownPaint ? wallColour(ownPaint) : "conic-gradient(#b4583a, #d9a441, #9aab8f, #1e5a62, #7a1f2b, #b4583a)" }} aria-hidden="true" />
                  {t("settings.paintOwn")}
                  <input
                    type="color"
                    className="color-pick"
                    aria-current={ownPaint ? true : undefined}
                    value={ownPaint ?? "#9aab8f"}
                    onChange={(e) => choose(column, `paint-${e.currentTarget.value.toLowerCase()}`)}
                  />
                </label>
              </ComposerPart>
              <ComposerPart name={t("settings.orWallpaper")} current={back.startsWith("wall-")} samples={WALLPAPER_ORDER.map((id) => samples[`wall-${id}`])}>
                {WALLPAPER_ORDER.map((id) => pick(`wall-${id}`, t(`settings.wallpapers.${id}`), !!chosen && back === `wall-${id}`, () => choose(column, `wall-${id}`)))}
                {kept.map((w) => {
                  const url = wallpaperUrl(w.id);
                  const name = w.name || t("settings.wallpapers.own");
                  return (
                    <span key={w.id} className="kept-wallpaper">
                      {pick(`wall-own-${w.id}`, name, !!chosen && hungId === w.id, () => choose(column, `wall-own-${w.id}`), url ? `url("${url}") center / cover, ${w.average}` : w.average)}
                      <button type="button" className="chip-remove" aria-label={t("settings.wallpaperRemove", { name })} title={t("settings.wallpaperRemove", { name })} onClick={() => takeDown(w.id)}>
                        ×
                      </button>
                    </span>
                  );
                })}
                <button type="button" className="chip" onClick={() => wallPicker.current?.click()}>
                  {t("settings.wallpaperImport")}
                </button>
                <input
                  ref={wallPicker}
                  type="file"
                  accept="image/*"
                  hidden
                  onChange={(e) => {
                    setHanging(e.currentTarget.files?.[0] ?? null);
                    e.currentTarget.value = "";
                  }}
                />
              </ComposerPart>
            </>
          ) : null}
        </div>
      </div>
      {hanging ? (
        <WallpaperImport
          file={hanging}
          onClose={() => setHanging(null)}
          onKept={(w) => {
            setHanging(null);
            setKept(keptWallpapers());
            choose(column, `wall-own-${w.id}`);
          }}
        />
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------- E-readers

/**
 * Each e-reader the library knows: whose it is, the address it takes books at by mail, and the
 * colour of the dot it puts on the covers it holds. One never plugged in is added by hand.
 */
function ReadersPart({ readers, onReadersChanged }: { readers: KnownReader[]; onReadersChanged: () => void }) {
  const { t } = useTranslation();
  const people = usePeople();
  const away = usePeopleAway();
  const notSaved = (e: unknown) => sayFailed(t("said.settingNotSaved"), e);

  /** Each one in the family picks the colour of their own reader (null: the one the app gives). */
  const setReaderColor = async (key: string, color: string | null) => {
    try {
      await invoke("reader_set_color", { key, color });
      onReadersChanged();
    } catch (e) {
      notSaved(e);
    }
  };

  /** Whose reader it is: a first name, saved when the field is left. */
  const setReaderOwner = async (key: string, owner: string) => {
    try {
      await invoke("reader_set_owner", { key, owner });
      onReadersChanged();
    } catch (e) {
      notSaved(e);
    }
  };

  /** Where books are sent to it by mail, or nowhere (null): saved when the field is left. */
  const setReaderAddress = async (key: string, address: string | null) => {
    try {
      await invoke("reader_set_address", { key, address });
      onReadersChanged();
    } catch (e) {
      notSaved(e);
    }
  };
  const forget = async (key: string) => {
    try {
      await invoke("reader_forget", { key });
      onReadersChanged();
    } catch (e) {
      notSaved(e);
    }
  };
  // the family of the reader being added, while one is
  const [adding, setAdding] = useState<string | null>(null);

  return (
    <section className="panel settings" aria-labelledby="t-reader-colors">
      <h2 id="t-reader-colors">{t("settings.readerColors")}</h2>
      <p className="muted">{t("settings.readerColorsHint")}</p>
      {readers.length === 0 ? (
        <p className="muted">{t("settings.readerColorsNone")}</p>
      ) : (
        <ul className="reader-colors">
          {readers.map((reader) => {
            const current = readerColor(readers, reader.key);
            const nameId = `reader-color-${reader.key}`;
            return (
              <li key={reader.key}>
                <span className="reader-color-name">
                  <span className={reader.owner ? "reader-dot reader-dot-initial" : "reader-dot reader-dot-big"} style={dotStyle(current)} aria-hidden="true">
                    {readerInitial(reader.owner)}
                  </span>{" "}
                  <bdi id={nameId}>{reader.name || t("reader.familyOther")}</bdi>
                  {people.length > 1 || away || reader.nobodys ? (
                    <ReaderPerson reader={reader} onChanged={onReadersChanged} />
                  ) : (
                    <OwnerField owner={reader.owner ?? ""} onSave={(owner) => setReaderOwner(reader.key, owner)} />
                  )}
                </span>
                <div className="key-form">
                  <AddressField reader={reader} onSave={(address) => setReaderAddress(reader.key, address)} />
                  {addedByHand(reader) ? (
                    <button type="button" className="link small" onClick={() => forget(reader.key)}>
                      {t("reader.forget")}
                    </button>
                  ) : null}
                </div>
                <div className="swatches" role="radiogroup" aria-labelledby={nameId}>
                  {READER_COLORS.map((color, i) => (
                    <button
                      key={color}
                      type="button"
                      role="radio"
                      className="swatch"
                      style={{ background: color }}
                      aria-checked={reader.color === color}
                      aria-label={t("settings.colorNumber", { number: i + 1 })}
                      title={t("settings.colorNumber", { number: i + 1 })}
                      onClick={() => setReaderColor(reader.key, color)}
                    />
                  ))}
                  <button type="button" role="radio" className="chip chip-small" aria-checked={!reader.color} onClick={() => setReaderColor(reader.key, null)}>
                    <span className="reader-dot" style={{ background: autoReaderColor(readers, reader.key) }} aria-hidden="true" />
                    {t("settings.readerColorAuto")}
                  </button>
                </div>
                {reader.sync && !onPhone() ? <KoboSync reader={reader} onChanged={onReadersChanged} /> : null}
              </li>
            );
          })}
        </ul>
      )}
      {adding === "kindle" || readers.some((r) => r.profile === "kindle") ? <KindleNote /> : null}
      <AddReader onAdded={onReadersChanged} onFamily={setAdding} />
    </section>
  );
}

/** Whose reader it is, typed in place and saved when the field is left or Enter is pressed. */
function OwnerField({ owner, onSave }: { owner: string; onSave: (owner: string) => void }) {
  const { t } = useTranslation();
  const [value, setValue] = useState(owner);
  const save = () => {
    if (value.trim() !== owner) onSave(value.trim());
  };
  return (
    <label className="owner-field">
      <span className="muted small">{t("settings.readerOwner")}</span>
      <input
        type="text"
        value={value}
        maxLength={40}
        autoComplete="off"
        placeholder={t("settings.readerOwnerPlaceholder")}
        onChange={(e) => setValue(e.currentTarget.value)}
        onBlur={save}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
      />
    </label>
  );
}

// ---------------------------------------------------------------- Sources

const FREQUENCIES: WatchFrequency[] = ["daily", "weekly", "monthly", "off"];

/** Where Armarius asks about books: Hardcover, Google Books' key, the preferred store, the release watch. */
function SourcesPart({ settings, onChange }: { settings: Settings | null; onChange: (settings: Settings) => void }) {
  const { t } = useTranslation();
  const [token, setToken] = useState("");
  const [googleKey, setGoogleKey] = useState("");
  // the source whose key just saved is being asked about it
  const [checking, setChecking] = useState<string | null>(null);
  /** Asks the source at once whether it takes the key, rather than finding out at the next search; says its answer. */
  const checkKey = async (command: string, source: string) => {
    setChecking(source);
    try {
      if (await invoke<boolean>(command)) say(t("settings.keyAccepted", { source }));
    } catch (e) {
      sayFailed(errorMessage(e), undefined, { about: source });
    } finally {
      setChecking(null);
    }
  };
  const keyNote = (source: string) =>
    checking === source ? (
      <p className="muted" role="status">
        {t("settings.keyChecking", { source })}
      </p>
    ) : null;
  /** What could not be changed here is said (see `messages.ts`). */
  const notSaved = (e: unknown) => sayFailed(t("said.settingNotSaved"), e);

  const saveGoogle = async (value: string | null) => {
    try {
      onChange(await invoke<Settings>("set_google_books_key", { key: value }));
      setGoogleKey("");
    } catch (e) {
      notSaved(e);
      return;
    }
    if (value) await checkKey("check_google_books_key", "Google Books");
  };

  const setDictionary = async (on: boolean) => {
    try {
      onChange(await invoke<Settings>("set_dictionary", { on }));
    } catch (e) {
      notSaved(e);
    }
  };

  const save = async (value: string | null) => {
    try {
      onChange(await invoke<Settings>("set_hardcover_token", { token: value }));
      setToken("");
    } catch (e) {
      notSaved(e);
      return;
    }
    if (value) await checkKey("check_hardcover_token", "Hardcover");
  };

  /** Signing in to Hardcover: waiting for the reader to come back from their browser. */
  const [signIn, setSignIn] = useState<{ url: string | null; copied: boolean } | null>(null);
  const startSignIn = async () => {
    setSignIn({ url: null, copied: false });
    // the address of Hardcover's page, for a browser that did not open by itself
    const unlisten = await listen<string>("hardcover-sign-in", (e) => setSignIn((s) => (s ? { ...s, url: e.payload } : s)));
    try {
      onChange(await invoke<Settings>("hardcover_sign_in", { done: t("settings.signInDone"), failed: t("settings.signInFailed") }));
    } catch (e) {
      sayFailed(t("said.signInFailed"), e, { about: "Hardcover" });
    } finally {
      unlisten();
      setSignIn(null);
    }
  };
  const copySignIn = async () => {
    if (!signIn?.url) return;
    try {
      await navigator.clipboard.writeText(signIn.url);
      setSignIn((s) => (s ? { ...s, copied: true } : s));
    } catch (e) {
      sayFailed(t("said.notCopied"), e);
    }
  };
  const signOut = async () => {
    try {
      onChange(await invoke<Settings>("hardcover_sign_out"));
    } catch (e) {
      notSaved(e);
    }
  };

  const setStore = async (store: StoreId | null) => {
    try {
      onChange(await invoke<Settings>("set_preferred_store", { store }));
    } catch (e) {
      notSaved(e);
    }
  };

  const setFrequency = async (frequency: WatchFrequency) => {
    try {
      onChange(await invoke<Settings>("set_watch_frequency", { frequency }));
    } catch (e) {
      notSaved(e);
    }
  };

  /** The personal key at Hardcover: where one is made, and the field it is pasted in. */
  const getKey = (
    <button type="button" className="link" onClick={() => openUrl("https://hardcover.app/account/api")}>
      {t("settings.getKey")}
    </button>
  );
  const keyForm = (
    <form
      className="key-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (token.trim()) save(token.trim());
      }}
    >
      <label className="sr-only" htmlFor="hardcover-key">
        {t("settings.hardcover")}
      </label>
      <input id="hardcover-key" type="password" autoComplete="off" spellCheck={false} placeholder={t("settings.placeholder")} value={token} onChange={(e) => setToken(e.currentTarget.value)} />
      <button type="submit" className="primary" disabled={!token.trim()}>
        {t("settings.save")}
      </button>
      {settings?.hardcoverKeySaved ? (
        <button type="button" className="secondary" onClick={() => save(null)}>
          {t("settings.remove")}
        </button>
      ) : null}
    </form>
  );

  return (
    <>
      {settings?.hardcoverSignIn ? (
        // Armarius is registered at Hardcover: the reader signs in there, with no key to copy
        <section className="panel settings" aria-labelledby="t-hardcover">
          <h2 id="t-hardcover">Hardcover</h2>
          <p className="muted">{t("settings.signInHint")}</p>
          {settings.keysInVault ? null : <p className="muted">{t("settings.keysFile")}</p>}
          {settings.hardcoverTokenFromEnv ? <p>{t("settings.keyFromEnv")}</p> : null}
          {signIn ? (
            <>
              <p role="status">{t("settings.signInWaiting")}</p>
              <div className="key-form">
                {signIn.url ? (
                  <button type="button" className="link" onClick={copySignIn}>
                    {signIn.copied ? t("settings.signInCopied") : t("settings.signInCopy")}
                  </button>
                ) : null}
                <button type="button" className="secondary" onClick={() => invoke("cancel_hardcover_sign_in").catch((e) => sayFailed(t("said.signInNotStopped"), e))}>
                  {t("settings.signInCancel")}
                </button>
              </div>
            </>
          ) : settings.hardcoverSignedIn ? (
            <div className="key-form">
              <p>{settings.hardcoverAccount ? t("settings.signedInAs", { name: settings.hardcoverAccount }) : t("settings.signedIn")}</p>
              {settings.hardcoverShelves ? null : (
                // (signed in before their shelves were asked for: once more, and they are given)
                <button type="button" className="primary" onClick={startSignIn}>
                  {t("settings.signIn")}
                </button>
              )}
              <button type="button" className="secondary" onClick={signOut}>
                {t("settings.signOut")}
              </button>
            </div>
          ) : (
            <>
              {settings.hardcoverSignInEnded ? (
                <p className="banner banner-error" role="status">
                  {t("settings.signInEnded")}
                </p>
              ) : null}
              <div className="key-form">
                <button type="button" className="primary" onClick={startSignIn}>
                  {t("settings.signIn")}
                </button>
              </div>
            </>
          )}
          {settings.hardcoverKeySaved ? (
            <div className="key-form">
              <p className="muted">{t("settings.keyStill")}</p>
              <button type="button" className="secondary" onClick={() => save(null)}>
                {t("settings.remove")}
              </button>
            </div>
          ) : settings.hardcoverShelves ? null : (
            // (not signed in, or before their own shelves were asked for: `hardcover_auth::SCOPE`)
            <>
              <p className="muted">
                {t("settings.keyForShelves")} {getKey}
              </p>
              {keyForm}
            </>
          )}
          {keyNote("Hardcover")}
        </section>
      ) : (
        <section className="panel settings" aria-labelledby="t-hardcover">
          <h2 id="t-hardcover">{t("settings.hardcover")}</h2>
          <p className="muted">{t("settings.hardcoverHint")}</p>
          {settings ? <p className="muted">{settings.keysInVault ? t("settings.keysVault") : t("settings.keysFile")}</p> : null}
          <p>
            {settings?.hardcoverTokenFromEnv ? t("settings.keyFromEnv") : settings?.hasHardcoverToken ? t("settings.keySaved") : t("settings.noKey")} {getKey}
          </p>
          {keyForm}
          {keyNote("Hardcover")}
        </section>
      )}

      <section className="panel settings" aria-labelledby="t-gbooks">
        <h2 id="t-gbooks">{t("settings.gbooks")}</h2>
        <p className="muted">{t("settings.gbooksHint")}</p>
        <p>
          {settings?.hasGoogleBooksKey ? t("settings.keySaved") : t("settings.noKey")}{" "}
          <button type="button" className="link" onClick={() => openUrl("https://developers.google.com/books/docs/v1/using#APIKey")}>
            {t("settings.getKey")}
          </button>
        </p>
        <form
          className="key-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (googleKey.trim()) saveGoogle(googleKey.trim());
          }}
        >
          <label className="sr-only" htmlFor="gbooks-key">
            {t("settings.gbooks")}
          </label>
          <input
            id="gbooks-key"
            type="password"
            autoComplete="off"
            spellCheck={false}
            placeholder={t("settings.placeholder")}
            value={googleKey}
            onChange={(e) => setGoogleKey(e.currentTarget.value)}
          />
          <button type="submit" className="primary" disabled={!googleKey.trim()}>
            {t("settings.save")}
          </button>
          {settings?.hasGoogleBooksKey ? (
            <button type="button" className="secondary" onClick={() => saveGoogle(null)}>
              {t("settings.remove")}
            </button>
          ) : null}
        </form>
        {keyNote("Google Books")}
      </section>

      <section className="panel settings" aria-labelledby="t-dictionary">
        <h2 id="t-dictionary" tabIndex={-1}>
          {t("reader.define.title")}
        </h2>
        <p className="muted">{t("reader.define.hint")}</p>
        <label className="check">
          <input type="checkbox" checked={!!settings?.dictionary} disabled={!settings} onChange={(e) => void setDictionary(e.currentTarget.checked)} /> {t("reader.define.on")}
        </label>
      </section>

      <section className="panel settings" aria-labelledby="t-store">
        <h2 id="t-store">{t("settings.store")}</h2>
        <p className="muted">{t("settings.storeHint")}</p>
        <div className="chips" role="radiogroup" aria-labelledby="t-store">
          {[null, ...STORE_IDS].map((id) => (
            <button key={id ?? "none"} type="button" role="radio" className="chip" aria-checked={(settings?.preferredStore ?? null) === id} onClick={() => setStore(id)}>
              {id ? STORE_NAMES[id] : t("settings.storeNone")}
            </button>
          ))}
        </div>
      </section>

      <section className="panel settings" aria-labelledby="t-watch">
        <h2 id="t-watch">{t("settings.watch")}</h2>
        <p className="muted">{t("settings.watchHint")}</p>
        <div className="chips" role="radiogroup" aria-labelledby="t-watch">
          {FREQUENCIES.map((f) => (
            <button key={f} type="button" role="radio" className="chip" aria-checked={settings?.watchFrequency === f} onClick={() => setFrequency(f)}>
              {t(`settings.freq.${f}`)}
            </button>
          ))}
        </div>
      </section>
    </>
  );
}

// ---------------------------------------------------------------- Language and opening

function LanguagePart() {
  const { t, i18n } = useTranslation();
  const opening = useWindowSetting("opening");
  const askRating = useWindowSetting("askRating");
  return (
    <>
      <section className="panel settings" aria-labelledby="t-language">
        <h2 id="t-language">{t("foot.language")}</h2>
        <label className="language">
          <span className="sr-only">{t("foot.language")}</span>
          <select value={i18n.language} onChange={(e) => i18n.changeLanguage(e.currentTarget.value)}>
            {LANGUAGES.map((l) => (
              <option key={l.code} value={l.code} lang={l.code}>
                {l.name}
              </option>
            ))}
          </select>
        </label>
        {READ_BY_A_SPEAKER.includes(i18n.language) ? null : <p className="muted">{t("settings.languageUnread")}</p>}
      </section>
      {/* the page Armarius opens on: the home page while a book is being read, or one of the two for good (kept on this computer) */}
      <section className="panel settings" aria-labelledby="t-opening">
        <h2 id="t-opening">{t("settings.opening")}</h2>
        <div className="chips" role="radiogroup" aria-labelledby="t-opening">
          {OPENINGS.map((way) => (
            <button key={way} type="button" role="radio" className="chip" aria-checked={opening === way} onClick={() => keepSettings({ opening: way })}>
              {t(`settings.openingWays.${way}`)}
            </button>
          ))}
        </div>
      </section>
      {/* a book finished: its rating and its day asked on a small card, or never */}
      <section className="panel settings" aria-labelledby="t-ask-rating">
        <h2 id="t-ask-rating">{t("readingLife.title")}</h2>
        <label className="check">
          <input type="checkbox" checked={askRating} onChange={(e) => keepSettings({ askRating: e.currentTarget.checked })} /> {t("readingLife.ask")}
        </label>
        <p className="muted small">{t("readingLife.askHint")}</p>
      </section>
    </>
  );
}

// ---------------------------------------------------------------- About

/** The updates, the guide, the privacy page, a message to write, the journal of faults, the keyboard shortcuts, the licences. */
function AboutPart({ updates, openMs }: { updates: Updates; openMs: number | null }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  return (
    <>
      <UpdateSettings updates={updates} />
      <Guide />
      <Privacy />
      <section className="panel settings" aria-labelledby="t-report">
        <h2 id="t-report">{t("settings.report")}</h2>
        <p className="muted">{t("settings.reportHint", { address: CONTACT })}</p>
        <div className="folder-actions">
          <button type="button" className="secondary" onClick={() => void reportProblem(t)}>
            {t("settings.reportWrite")}
          </button>
          <button
            type="button"
            className="link"
            onClick={() => {
              navigator.clipboard.writeText(CONTACT).then(
                () => setCopied(true),
                (e) => sayFailed(t("said.notCopied"), e),
              );
            }}
          >
            {copied ? t("settings.reportCopied") : t("settings.reportCopy")}
          </button>
        </div>
        <div className="folder-actions">
          {faultActions(t).map((action) => (
            <button key={action.label} type="button" className="secondary" onClick={action.run}>
              {action.label}
            </button>
          ))}
        </div>
      </section>
      <Shortcuts />
      <Licences />
      {openMs !== null ? <p className="muted small">{t("foot.openedIn", { ms: openMs })}</p> : null}
    </>
  );
}
