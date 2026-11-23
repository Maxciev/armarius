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
}

const FREQUENCIES: WatchFrequency[] = ["daily", "weekly", "monthly", "off"];

export function SettingsPage({ settings, onChange, lib, updates, adoption, onAdopt, onStop, rescan }: Props) {
  const { t } = useTranslation();
  const [token, setToken] = useState("");
  const [googleKey, setGoogleKey] = useState("");

  const saveGoogle = async (value: string | null) => {
    try {
      setError(null);
      onChange(await invoke<Settings>("set_google_books_key", { key: value }));
      setGoogleKey("");
    } catch (e) {
      setError(e);
    }
  };
  const [error, setError] = useState<unknown>(null);

  const save = async (value: string | null) => {
    try {
      setError(null);
      onChange(await invoke<Settings>("set_hardcover_token", { token: value }));
      setToken("");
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
    </>
  );
}
