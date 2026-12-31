// Settings › Sharing: the library given to the other devices of the house (docs/NETWORK.md). What it
// is and what it is not, its switch, the password, who can reach it and what is given; the addresses
// to type in a reading application; who called today. The password goes to the Rust side and never
// comes back: a field left empty keeps the one saved.

import { useCallback, useId, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Settings } from "../types";
import { LEAST_PASSWORD, PORTS, REACHES, SERVED_AT, SERVED_OFF, SERVED_THINGS, isPort, useServedState, type Served, type ServedCaller, type ServedState } from "../served";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { Field } from "./CopyField";

interface Props {
  settings: Settings | null;
  onChange: (settings: Settings) => void;
}

export function SharingPart({ settings, onChange }: Props) {
  const { t } = useTranslation();
  const known = settings?.served ?? null;
  const served = known ?? SERVED_OFF;
  const hasPassword = !!settings?.hasServedPassword;
  const notRead = useCallback((e: unknown) => sayFailed(t("served.notRead"), e, { once: "served" }), [t]);
  const now = useServedState(known, notRead);
  /** What was asked for last and is not saved yet: a second switch pressed meanwhile adds to it. */
  const wanted = useRef<Served | null>(null);
  const id = useId();

  /** Whether it was saved. */
  const save = async (change: Partial<Served>, password: string | null = null): Promise<boolean> => {
    const next = { ...(wanted.current ?? served), ...change };
    wanted.current = next;
    try {
      onChange(await invoke<Settings>("set_served", { served: next, password }));
      return true;
    } catch (e) {
      sayFailed(t("said.settingNotSaved"), e);
      return false;
    } finally {
      if (wanted.current === next) wanted.current = null;
    }
  };

  const { on } = served;
  return (
    <>
      <section className="panel settings" aria-labelledby="t-sharing">
        <h2 id="t-sharing">{t("settings.parts.sharing")}</h2>
        <p>{t("served.what")}</p>
        <p>{t("served.open")}</p>
        <p className="banner banner-warn" role="note">
          {t("served.plain")}
        </p>
        <label className="check connector-switch">
          <input
            type="checkbox"
            checked={on}
            // (no server without a password; one that is on can always be turned off)
            disabled={!known || (!on && !hasPassword)}
            aria-describedby={hasPassword ? undefined : `${id}-first`}
            onChange={(e) => void save({ on: e.currentTarget.checked })}
          />{" "}
          {t("served.on")}
        </label>
        {known && !hasPassword ? (
          <p id={`${id}-first`} className="muted">
            {t("served.passwordFirst")}
          </p>
        ) : null}
        {on && now && !now.listening ? <NotListening failed={now.failed} /> : null}

        <h3 className="settings-sub">{t("mail.password")}</h3>
        <PasswordForm ready={!!known} hasPassword={hasPassword} inVault={!!settings?.keysInVault} onSave={(password) => save({}, password)} />

        <h3 id={`${id}-reach`} className="settings-sub">
          {t("served.reach")}
        </h3>
        <ul className="connector-areas" role="radiogroup" aria-labelledby={`${id}-reach`}>
          {REACHES.map((reach) => (
            <li key={reach} role="presentation">
              <label className="check">
                <input type="radio" name={`${id}-reach`} checked={served.reach === reach} disabled={!known} aria-describedby={`${id}-${reach}`} onChange={() => void save({ reach })} />{" "}
                {t(`served.reaches.${reach}`)}
              </label>
              <p id={`${id}-${reach}`} className="muted">
                {t(`served.reachHints.${reach}`)}
              </p>
            </li>
          ))}
        </ul>
        {/* (its key: a port saved by another road is shown, what is being typed is not lost) */}
        <PortField key={served.port} port={served.port} disabled={!known} onSave={(port) => save({ port })} />

        <h3 id={`${id}-given`} className="settings-sub">
          {t("served.given")}
        </h3>
        <ul className="connector-areas" aria-labelledby={`${id}-given`}>
          {SERVED_THINGS.map((thing) => (
            <li key={thing}>
              <label className="check">
                <input type="checkbox" checked={served[thing]} disabled={!known} aria-describedby={`${id}-${thing}`} onChange={(e) => void save({ [thing]: e.currentTarget.checked })} />{" "}
                {t(`served.things.${thing}`)}
              </label>
              <p id={`${id}-${thing}`} className="muted">
                {t(`served.thingHints.${thing}`)}
              </p>
            </li>
          ))}
        </ul>
      </section>
      {on && now?.listening && now.addresses.length ? <Addresses served={served} addresses={now.addresses} /> : null}
      {on || now?.today.length || now?.waited.length ? <CalledToday state={now} /> : null}
    </>
  );
}

/** Why no device can reach it: a fault, or a network where the user did not allow it. */
function NotListening({ failed }: { failed: string | null }) {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(false);
  const paused = failed === "servedOtherNetwork" || failed === "servedNoNetwork";
  const allow = async () => {
    setAsking(true);
    try {
      // (what the server becomes is said by its event)
      await invoke("served_here");
    } catch (e) {
      sayFailed(t("said.settingNotSaved"), e);
    } finally {
      setAsking(false);
    }
  };
  return (
    <>
      <p className={`banner ${paused ? "banner-warn" : "banner-error"}`} role="status">
        {failed ? errorMessage({ code: failed, detail: "" }) : t("served.notListening")}
      </p>
      {failed === "servedOtherNetwork" ? (
        <p>
          <button type="button" className="secondary" disabled={asking} onClick={() => void allow()}>
            {t("served.here")}
          </button>
        </p>
      ) : null}
    </>
  );
}

/** The password, never shown back: the field says whether there is one. */
function PasswordForm({ ready, hasPassword, inVault, onSave }: { ready: boolean; hasPassword: boolean; inVault: boolean; onSave: (password: string) => Promise<boolean> }) {
  const { t } = useTranslation();
  const [password, setPassword] = useState("");
  const [saving, setSaving] = useState(false);
  const id = useId();
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!password.trim() || saving) return;
    setSaving(true);
    try {
      if (await onSave(password)) {
        // (once saved, it is no longer held here)
        setPassword("");
        say(t("served.passwordSaved"));
      }
    } finally {
      setSaving(false);
    }
  };
  return (
    <>
      <p id={id} className="muted">
        {t("served.passwordHint", { least: String(LEAST_PASSWORD) })} {t(inVault ? "served.vault" : "served.file")}
      </p>
      <form className="key-form" onSubmit={(e) => void submit(e)}>
        <input
          type="password"
          dir="ltr"
          autoComplete="new-password"
          spellCheck={false}
          aria-label={t("mail.password")}
          aria-describedby={hasPassword ? `${id} ${id}-kept` : id}
          disabled={!ready}
          value={password}
          onChange={(e) => setPassword(e.currentTarget.value)}
        />
        <button type="submit" className="secondary" disabled={!ready || saving || !password.trim()}>
          {t("settings.save")}
        </button>
      </form>
      {/* (under the field and not in it: the sentence is longer than the field of a narrow window) */}
      {hasPassword ? (
        <>
          <p id={`${id}-kept`} className="muted">
            {t("mail.keep")}
          </p>
          <p className="muted">{t("served.koboAddress")}</p>
        </>
      ) : null}
    </>
  );
}

/** The port, saved when the field is left or Enter is pressed. */
function PortField({ port, disabled, onSave }: { port: number; disabled: boolean; onSave: (port: number) => Promise<boolean> }) {
  const { t } = useTranslation();
  const [value, setValue] = useState(String(port));
  const id = useId();
  const typed = Number(value);
  const wrong = value !== "" && !isPort(typed);
  const leave = async () => {
    // (left empty, it is as it was)
    if (value === "") return setValue(String(port));
    if (typed === port) return;
    // (a number has no thousands separator here: it is a port, not a quantity)
    if (wrong) return sayFailed(t("served.badPort", { least: String(PORTS.least), most: String(PORTS.most) }));
    if (!(await onSave(typed))) setValue(String(port));
  };
  return (
    <div className="served-port">
      <label>
        {t("mail.port")}{" "}
        <input
          type="text"
          dir="ltr"
          inputMode="numeric"
          autoComplete="off"
          maxLength={5}
          aria-invalid={wrong || undefined}
          aria-describedby={id}
          disabled={disabled}
          value={value}
          onChange={(e) => setValue(e.currentTarget.value.replace(/\D/g, ""))}
          onBlur={() => void leave()}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
        />
      </label>
      <p id={id} className="muted">
        {t("served.portHint")}
      </p>
    </div>
  );
}

/** What is typed on the other device, for each thing given. */
function Addresses({ served, addresses }: { served: Served; addresses: readonly string[] }) {
  const { t } = useTranslation();
  const [first, ...others] = addresses;
  const given = SERVED_THINGS.filter((thing) => served[thing]);
  return (
    <section className="panel settings" aria-labelledby="t-addresses">
      <h2 id="t-addresses">{t("served.addresses")}</h2>
      {given.length ? (
        <>
          <p>{t("served.signIn")}</p>
          <dl className="connector-fields">
            {given.map((thing) => (
              <Field key={thing} label={t(`served.typeIn.${thing}`)} value={first + SERVED_AT[thing]} />
            ))}
          </dl>
          {others.length ? (
            <p className="muted">
              {t("served.others")}{" "}
              {others.map((address, n) => (
                <span key={address}>
                  {n ? " · " : ""}
                  <bdi dir="ltr" className="connector-path">
                    {address}
                  </bdi>
                </span>
              ))}
            </p>
          ) : null}
          {served.reach === "network" ? <p className="muted">{t("served.mayChange")}</p> : null}
        </>
      ) : (
        <p className="banner" role="status">
          {t("served.nothingGiven")}
        </p>
      )}
    </section>
  );
}

/** The devices that called today, the last one first. */
function CalledToday({ state }: { state: ServedState | null }) {
  const { t, i18n } = useTranslation();
  const clock = new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" });
  const time = (caller: ServedCaller) => Date.parse(caller.last) || 0;
  const what = (caller: ServedCaller) => (caller.what === "kobo" ? "Kobo" : t(`served.things.${caller.what}`));
  const callers = [...(state?.today ?? [])].sort((a, b) => time(b) - time(a));
  return (
    <section className="panel settings" aria-labelledby="t-called">
      <h2 id="t-called">{t("served.today")}</h2>
      {state?.waited.length ? (
        <p className="banner banner-warn" role="note">
          {t("served.waited", { addresses: state.waited.join(" · ") })}
        </p>
      ) : null}
      {callers.length ? (
        <ol className="connector-calls" aria-labelledby="t-called">
          {callers.map((caller) => (
            <li key={`${caller.address} ${caller.what} ${caller.name ?? ""}`}>
              <time className="muted">{time(caller) ? clock.format(time(caller)) : null}</time>
              <span className="connector-call">
                {caller.name ? (
                  <>
                    <bdi>{caller.name}</bdi>{" "}
                  </>
                ) : null}
                <bdi dir="ltr" className={caller.name ? "muted" : undefined}>
                  {caller.address}
                </bdi>{" "}
                <span className="served-what">{what(caller)}</span>
                {caller.books ? <span className="served-what">{t("served.books", { n: caller.books })}</span> : null}
              </span>
              <span className="muted">{t("served.calls", { count: caller.calls })}</span>
            </li>
          ))}
        </ol>
      ) : state ? (
        <p className="muted">{t("served.nobody")}</p>
      ) : null}
    </section>
  );
}
