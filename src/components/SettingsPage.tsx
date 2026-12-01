import { useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { LibraryView, ScanReport, Settings, WatchFrequency } from "../types";
import { LibraryFolder } from "./LibraryFolder";
import type { Adoption } from "./LibraryChooser";
import { UpdateSettings } from "./UpdateNotice";
import type { Updates } from "../updates";
import { errorMessage } from "../library";
import { LANGUAGES } from "../i18n";
import type { Theme } from "../theme";
import { STORE_IDS, STORE_NAMES, type StoreId } from "../stores";
import { CONTACT, reportProblem } from "../report";
import { ACCENTS, ACCENT_SWATCH, DENSITIES, EVENING_MODES, UI_SIZES, type Design } from "../design";
import { READER_COLORS, autoReaderColor, readerColor, readerInitial, type KnownReader } from "../readers";

interface Props {
  settings: Settings | null;
  onChange: (settings: Settings) => void;
  lib: LibraryView | null;
  updates: Updates;
  adoption: Adoption;
  onAdopt: (target: string) => void;
  onStop: () => void;
  rescan: () => Promise<ScanReport | null>;
  theme: Theme;
  onTheme: (theme: Theme) => void;
  design: Design;
  onDesign: (design: Design) => void;
  /** How long the library took to open, shown at the bottom. */
  openMs: number | null;
  /** The e-readers the library knows, each with the colour of its mark. */
  readers: KnownReader[];
  onReadersChanged: () => void;
}

const THEMES: [Theme, string][] = [
  ["light", "theme.toLight"],
  ["dark", "theme.toDark"],
  ["system", "theme.system"],
];

const FREQUENCIES: WatchFrequency[] = ["daily", "weekly", "monthly", "off"];

export function SettingsPage({ settings, onChange, lib, updates, adoption, onAdopt, onStop, rescan, theme, onTheme, design, onDesign, openMs, readers, onReadersChanged }: Props) {
  const { t, i18n } = useTranslation();
  const [token, setToken] = useState("");
  const [copied, setCopied] = useState(false);
  // what each source said about the key just saved
  type KeyState = "checking" | "accepted" | { refused: unknown } | null;
  const [keyState, setKeyState] = useState<KeyState>(null);
  const [googleState, setGoogleState] = useState<KeyState>(null);
  /** Asks the source at once whether it takes the key, rather than finding out at the next search. */
  const checkKey = async (command: string, set: (state: KeyState) => void) => {
    set("checking");
    try {
      set((await invoke<boolean>(command)) ? "accepted" : null);
    } catch (e) {
      set({ refused: e });
    }
  };
  const keyNote = (state: KeyState, source: string) =>
    state === "checking" ? (
      <p className="muted" role="status">
        {t("settings.keyChecking", { source })}
      </p>
    ) : state === "accepted" ? (
      <p className="banner banner-ok" role="status">
        {t("settings.keyAccepted", { source })}
      </p>
    ) : state ? (
      <p className="banner banner-error" role="alert">
        {errorMessage(state.refused)}
      </p>
    ) : null;
  const [googleKey, setGoogleKey] = useState("");

  const saveGoogle = async (value: string | null) => {
    try {
      setError(null);
      setGoogleState(null);
      onChange(await invoke<Settings>("set_google_books_key", { key: value }));
      setGoogleKey("");
    } catch (e) {
      setError(e);
      return;
    }
    if (value) await checkKey("check_google_books_key", setGoogleState);
  };
  const [error, setError] = useState<unknown>(null);

  const save = async (value: string | null) => {
    try {
      setError(null);
      setKeyState(null);
      onChange(await invoke<Settings>("set_hardcover_token", { token: value }));
      setToken("");
    } catch (e) {
      setError(e);
      return;
    }
    if (value) await checkKey("check_hardcover_token", setKeyState);
  };

  /** Signing in to Hardcover: waiting for the reader to come back from their browser. */
  const [signIn, setSignIn] = useState<{ url: string | null; copied: boolean } | null>(null);
  const startSignIn = async () => {
    setError(null);
    setSignIn({ url: null, copied: false });
    // the address of Hardcover's page, for a browser that did not open by itself
    const unlisten = await listen<string>("hardcover-sign-in", (e) => setSignIn((s) => (s ? { ...s, url: e.payload } : s)));
    try {
      onChange(await invoke<Settings>("hardcover_sign_in", { done: t("settings.signInDone"), failed: t("settings.signInFailed") }));
    } catch (e) {
      setError(e);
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
      setError(e);
    }
  };
  const signOut = async () => {
    try {
      setError(null);
      onChange(await invoke<Settings>("hardcover_sign_out"));
    } catch (e) {
      setError(e);
    }
  };

  const setStore = async (store: StoreId | null) => {
    try {
      setError(null);
      onChange(await invoke<Settings>("set_preferred_store", { store }));
    } catch (e) {
      setError(e);
    }
  };

  /** Each one in the family picks the colour of their own reader (null: the one the app gives). */
  const setReaderColor = async (key: string, color: string | null) => {
    try {
      setError(null);
      await invoke("reader_set_color", { key, color });
      onReadersChanged();
    } catch (e) {
      setError(e);
    }
  };

  /** Whose reader it is: a first name, saved when the field is left. */
  const setReaderOwner = async (key: string, owner: string) => {
    try {
      setError(null);
      await invoke("reader_set_owner", { key, owner });
      onReadersChanged();
    } catch (e) {
      setError(e);
    }
  };

  const setFrequency = async (frequency: WatchFrequency) => {
    try {
      setError(null);
      onChange(await invoke<Settings>("set_watch_frequency", { frequency }));
    } catch (e) {
      setError(e);
    }
  };

  return (
    <>
      <header className="page-head">
        <h1>{t("settings.title")}</h1>
      </header>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}

      <section className="panel settings" aria-labelledby="t-design">
        <h2 id="t-design">{t("settings.design")}</h2>
        <h3 id="t-theme" className="settings-sub">{t("settings.theme")}</h3>
        <div className="chips" role="radiogroup" aria-labelledby="t-theme">
          {THEMES.map(([value, label]) => (
            <button key={value} type="button" role="radio" className="chip" aria-checked={theme === value} aria-pressed={theme === value} onClick={() => onTheme(value)}>
              {t(label)}
            </button>
          ))}
        </div>

        <h3 id="t-accent" className="settings-sub">{t("settings.accent")}</h3>
        <div className="swatches" role="radiogroup" aria-labelledby="t-accent">
          {ACCENTS.map((accent) => (
            <button
              key={accent}
              type="button"
              role="radio"
              className="swatch"
              style={{ background: ACCENT_SWATCH[accent] }}
              aria-checked={design.accent === accent}
              aria-label={t(`settings.accents.${accent}`)}
              title={t(`settings.accents.${accent}`)}
              onClick={() => onDesign({ ...design, accent })}
            />
          ))}
        </div>

        <h3 id="t-covers" className="settings-sub">{t("settings.covers")}</h3>
        <div className="chips" role="radiogroup" aria-labelledby="t-covers">
          {DENSITIES.map((density) => (
            <button key={density} type="button" role="radio" className="chip" aria-checked={design.density === density} aria-pressed={design.density === density} onClick={() => onDesign({ ...design, density })}>
              {t(`settings.density.${density}`)}
            </button>
          ))}
        </div>
        <label className="check">
          <input type="checkbox" checked={design.shelves} onChange={(e) => onDesign({ ...design, shelves: e.currentTarget.checked })} /> {t("settings.shelves")}
        </label>
        <p className="muted small">{t("settings.coversHint")}</p>

        <h3 id="t-evening" className="settings-sub">{t("settings.evening")}</h3>
        <p className="muted">{t("settings.eveningHint")}</p>
        <div className="chips" role="radiogroup" aria-labelledby="t-evening">
          {EVENING_MODES.map((mode) => (
            <button
              key={mode}
              type="button"
              role="radio"
              className="chip"
              aria-checked={design.evening.mode === mode}
              aria-pressed={design.evening.mode === mode}
              onClick={() => onDesign({ ...design, evening: { ...design.evening, mode } })}
            >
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

        <h3 id="t-access" className="settings-sub">{t("settings.access")}</h3>
        <div className="chips" role="radiogroup" aria-label={t("settings.size")}>
          <span className="muted small">{t("settings.size")}</span>
          {UI_SIZES.map((size) => (
            <button key={size} type="button" role="radio" className="chip" aria-checked={design.size === size} aria-pressed={design.size === size} onClick={() => onDesign({ ...design, size })}>
              {t("settings.sizePercent", { size })}
            </button>
          ))}
        </div>
        <label className="check">
          <input type="checkbox" checked={design.highContrast} onChange={(e) => onDesign({ ...design, highContrast: e.currentTarget.checked })} /> {t("settings.contrast")}
        </label>

        <h3 id="t-reader-colors" className="settings-sub">{t("settings.readerColors")}</h3>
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
                    <span className={reader.owner ? "reader-dot reader-dot-initial" : "reader-dot reader-dot-big"} style={{ background: current }} aria-hidden="true">
                      {readerInitial(reader.owner)}
                    </span>{" "}
                    <bdi id={nameId}>{reader.name || t("reader.familyOther")}</bdi>
                    <OwnerField owner={reader.owner ?? ""} onSave={(owner) => setReaderOwner(reader.key, owner)} />
                  </span>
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
                    <button
                      type="button"
                      role="radio"
                      className="chip chip-small"
                      aria-checked={!reader.color}
                      aria-pressed={!reader.color}
                      onClick={() => setReaderColor(reader.key, null)}
                    >
                      <span className="reader-dot" style={{ background: autoReaderColor(readers, reader.key) }} aria-hidden="true" />
                      {t("settings.readerColorAuto")}
                    </button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}

        <h3 className="settings-sub">{t("settings.comingSoon")}</h3>
        <ul className="coming-soon" aria-disabled="true">
          <li>{t("settings.comingFont")}</li>
          <li>{t("settings.comingThemes")}</li>
          <li>{t("settings.comingSeasons")}</li>
        </ul>
      </section>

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
      </section>

      <LibraryFolder lib={lib} adoption={adoption} onAdopt={onAdopt} onStop={onStop} rescan={rescan} />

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
                <button type="button" className="secondary" onClick={() => invoke("cancel_hardcover_sign_in")}>
                  {t("settings.signInCancel")}
                </button>
              </div>
            </>
          ) : settings.hardcoverSignedIn ? (
            <div className="key-form">
              <p>{settings.hardcoverAccount ? t("settings.signedInAs", { name: settings.hardcoverAccount }) : t("settings.signedIn")}</p>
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
          ) : null}
        </section>
      ) : (
      <section className="panel settings" aria-labelledby="t-hardcover">
        <h2 id="t-hardcover">{t("settings.hardcover")}</h2>
        <p className="muted">{t("settings.hardcoverHint")}</p>
        {settings ? <p className="muted">{settings.keysInVault ? t("settings.keysVault") : t("settings.keysFile")}</p> : null}
        <p>
          {settings?.hardcoverTokenFromEnv
            ? t("settings.keyFromEnv")
            : settings?.hasHardcoverToken
              ? t("settings.keySaved")
              : t("settings.noKey")}{" "}
          <button type="button" className="link" onClick={() => openUrl("https://hardcover.app/account/api")}>
            {t("settings.getKey")}
          </button>
        </p>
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
          <input
            id="hardcover-key"
            type="password"
            autoComplete="off"
            spellCheck={false}
            placeholder={t("settings.placeholder")}
            value={token}
            onChange={(e) => setToken(e.currentTarget.value)}
          />
          <button type="submit" className="primary" disabled={!token.trim()}>
            {t("settings.save")}
          </button>
          {settings?.hasHardcoverToken && !settings.hardcoverTokenFromEnv ? (
            <button type="button" className="secondary" onClick={() => save(null)}>
              {t("settings.remove")}
            </button>
          ) : null}
        </form>
        {keyNote(keyState, "Hardcover")}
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
          <input id="gbooks-key" type="password" autoComplete="off" spellCheck={false} placeholder={t("settings.placeholder")} value={googleKey} onChange={(e) => setGoogleKey(e.currentTarget.value)} />
          <button type="submit" className="primary" disabled={!googleKey.trim()}>
            {t("settings.save")}
          </button>
          {settings?.hasGoogleBooksKey ? (
            <button type="button" className="secondary" onClick={() => saveGoogle(null)}>
              {t("settings.remove")}
            </button>
          ) : null}
        </form>
        {keyNote(googleState, "Google Books")}
      </section>

      <section className="panel settings" aria-labelledby="t-store">
        <h2 id="t-store">{t("settings.store")}</h2>
        <p className="muted">{t("settings.storeHint")}</p>
        <div className="chips" role="radiogroup" aria-labelledby="t-store">
          {[null, ...STORE_IDS].map((id) => (
            <button
              key={id ?? "none"}
              type="button"
              role="radio"
              className="chip"
              aria-checked={(settings?.preferredStore ?? null) === id}
              aria-pressed={(settings?.preferredStore ?? null) === id}
              onClick={() => setStore(id)}
            >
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
            <button key={f} type="button" role="radio" className="chip" aria-checked={settings?.watchFrequency === f} aria-pressed={settings?.watchFrequency === f} onClick={() => setFrequency(f)}>
              {t(`settings.freq.${f}`)}
            </button>
          ))}
        </div>
      </section>

      <UpdateSettings updates={updates} />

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
              void navigator.clipboard.writeText(CONTACT).then(() => setCopied(true));
            }}
          >
            {copied ? t("settings.reportCopied") : t("settings.reportCopy")}
          </button>
        </div>
      </section>
      {openMs !== null && lib ? <p className="muted small">{t("foot.openedIn", { ms: openMs })}</p> : null}
    </>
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
