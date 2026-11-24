import { useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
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
  /** How long the library took to open, shown at the bottom. */
  openMs: number | null;
}

const THEMES: [Theme, string][] = [
  ["light", "theme.toLight"],
  ["dark", "theme.toDark"],
  ["system", "theme.system"],
];

const FREQUENCIES: WatchFrequency[] = ["daily", "weekly", "monthly", "off"];

export function SettingsPage({ settings, onChange, lib, updates, adoption, onAdopt, onStop, rescan, theme, onTheme, openMs }: Props) {
  const { t, i18n } = useTranslation();
  const [token, setToken] = useState("");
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

  const setStore = async (store: StoreId | null) => {
    try {
      setError(null);
      onChange(await invoke<Settings>("set_preferred_store", { store }));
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

      <section className="panel settings" aria-labelledby="t-display">
        <h2 id="t-display">{t("settings.display")}</h2>
        <div className="chips" role="radiogroup" aria-labelledby="t-display">
          {THEMES.map(([value, label]) => (
            <button key={value} type="button" role="radio" className="chip" aria-checked={theme === value} aria-pressed={theme === value} onClick={() => onTheme(value)}>
              {t(label)}
            </button>
          ))}
        </div>
        <label className="language">
          <span className="foot-label">{t("foot.language")}</span>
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
      {openMs !== null && lib ? <p className="muted small">{t("foot.openedIn", { ms: openMs })}</p> : null}
    </>
  );
}
