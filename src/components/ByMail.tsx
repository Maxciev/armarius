// Settings › E-readers, what books sent by mail need (docs/MAIL.md): the user's mail account, the
// address of a reader, and a reader added by hand, that was never plugged in. The account's
// password goes to the Rust side and never comes back: a field left empty keeps the one saved. An
// account signed in to at Google or at Microsoft has none (`mailSignIn.ts`).

import { useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { MailAccount, MailSignIn, ReaderProfile, Settings } from "../types";
import type { KnownReader } from "../readers";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { codeOf, openApproved } from "../sending";
import { signInAt, signOut, stopSigningIn, useSigningIn, useSigningOut, type SigningIn } from "../mailSignIn";
import { PrivacyLink } from "./Privacy";
import { SignInButton } from "./SignInButton";
import { OTHER, PROVIDERS, SIGN_IN_NAMES, accountAt, isAddress, providerAt, providerOf, sentThroughMicrosoft } from "../mailProviders";

interface AccountProps {
  settings: Settings | null;
  onChange: (settings: Settings) => void;
  /** The provider no longer takes the leave given by signing in. */
  onLost: () => void;
}

/** The mail account books are sent from: what is saved of it, or the form that sets it up. */
export function MailAccountPart({ settings, onChange, onLost }: AccountProps) {
  const { t } = useTranslation();
  const [editing, setEditing] = useState(false);
  const [checking, setChecking] = useState(false);
  const signingIn = useSigningIn();
  const signingOut = useSigningOut();
  const saved = settings?.mail ?? null;
  // (none said: a build whose Rust side does not know the sign-in)
  const offered = settings?.mailSignIns ?? [];
  const signedIn = saved?.signIn ?? null;
  // (the leave is no longer taken: the way back is the sign-in)
  const lost = !!signedIn && !settings?.hasMailSession && offered.includes(signedIn);
  const ready = !!saved && !signedIn && !!settings?.hasMailPassword;

  /** A message from the account to its own address: the server's answer, in plain words. */
  const check = async (account: MailAccount) => {
    setChecking(true);
    try {
      await invoke("check_mail_account");
      // (the server took it: whether it arrives is another matter for an address of another house)
      say(t(sentThroughMicrosoft(account) ? "mail.worksThroughMicrosoft" : "mail.works", { address: account.address }), { about: account.address });
    } catch (e) {
      // (said here, in the account's place, beside the button that signs in again)
      const isLost = codeOf(e) === "mailSignInLost";
      if (isLost) onLost();
      if (isLost && account.signIn && offered.includes(account.signIn)) return;
      sayFailed(errorMessage(e), undefined, { about: account.address });
      // (what was typed is saved: it is there to be put right)
      if (!account.signIn) setEditing(true);
    } finally {
      setChecking(false);
    }
  };

  /** Whether it was saved. */
  const save = async (account: MailAccount | null, password: string | null): Promise<boolean> => {
    try {
      onChange(await invoke<Settings>("set_mail_account", { account, password }));
    } catch (e) {
      sayFailed(t("said.settingNotSaved"), e);
      return false;
    }
    setEditing(false);
    if (account) await check(account);
    return true;
  };

  const signIn = async (provider: MailSignIn) => {
    if (await signInAt(provider, onChange)) setEditing(false);
  };
  const out = (
    <button type="button" className="secondary" onClick={() => void signOut(onChange).then(() => setEditing(false))}>
      {t("settings.signOut")}
    </button>
  );
  // (a leave that is over is kept nowhere: the form asks for a password again)
  const kept = signedIn && settings?.hasMailSession ? (settings?.keysInVault ? "mail.vaultSignIn" : "mail.fileSignIn") : settings?.keysInVault ? "mail.vault" : "mail.file";

  return (
    <section className="panel settings" aria-labelledby="t-mail">
      <h2 id="t-mail">{t("mail.title")}</h2>
      {settings && !lost ? <p className="muted">{t(kept)}</p> : null}
      {signingIn ? <Waiting signingIn={signingIn} /> : null}
      {signingOut ? (
        <p className="muted" role="status">
          {t("mail.signingOut")}
        </p>
      ) : checking && saved ? (
        <p className="muted" role="status">
          {t("mail.checking", { address: saved.address })}
        </p>
      ) : saved && signedIn && settings?.hasMailSession ? (
        signingIn ? null : (
          <>
            <div className="key-form">
              <p>
                <bdi>{saved.address}</bdi>
              </p>
              <p className="muted">{t("mail.signedInWith", { provider: SIGN_IN_NAMES[signedIn] })}</p>
              <button type="button" className="secondary" onClick={() => void check(saved)}>
                {t("mail.check")}
              </button>
              {out}
            </div>
            {sentThroughMicrosoft(saved) ? (
              <p className="banner banner-warn" role="note">
                {t("mail.throughMicrosoft")}
              </p>
            ) : null}
          </>
        )
      ) : saved && signedIn && lost ? (
        signingIn ? null : (
          <>
            <p className="banner banner-error" role="status">
              {t("mail.signInEnded", { provider: SIGN_IN_NAMES[signedIn], address: saved.address })}
            </p>
            <div className="key-form">
              <SignInButton provider={signedIn} onClick={() => void signIn(signedIn)} />
              {out}
            </div>
            {signedIn === "google" ? <TickAtGoogle /> : null}
          </>
        )
      ) : saved && ready && !editing ? (
        <div className="key-form">
          <p>
            <bdi>{saved.address}</bdi>
          </p>
          <button type="button" className="secondary" onClick={() => void check(saved)}>
            {t("mail.check")}
          </button>
          <button type="button" className="secondary" onClick={() => setEditing(true)}>
            {t("mail.change")}
          </button>
          <button type="button" className="secondary" onClick={() => void save(null, null)}>
            {t("settings.remove")}
          </button>
        </div>
      ) : settings ? (
        // (kept while the user is in their browser: what they typed is there if they come back without)
        <div hidden={!!signingIn}>
          <AccountForm
            saved={saved}
            hasPassword={settings.hasMailPassword}
            offered={offered}
            onSignIn={(provider) => void signIn(provider)}
            onSave={save}
            onCancel={editing && ready ? () => setEditing(false) : undefined}
          />
        </div>
      ) : null}
    </section>
  );
}

/** While the user is in their browser: what they are waited for, the address if it did not open, and Stop. */
/**
 * Google's page leaves the box that lets Armarius send unticked (seen by the maintainer on
 * 2026-12-24): whoever goes on without it has signed in for nothing. Said before they go there.
 */
function TickAtGoogle() {
  const { t } = useTranslation();
  return <p>{t("mail.signInTick")}</p>;
}

function Waiting({ signingIn }: { signingIn: SigningIn }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  const { url, stopping } = signingIn;
  const copy = async (address: string) => {
    try {
      await navigator.clipboard.writeText(address);
      setCopied(true);
    } catch (e) {
      sayFailed(t("said.notCopied"), e);
    }
  };
  return (
    <>
      <p role="status">{t("settings.signInWaiting")}</p>
      <div className="key-form">
        {url ? (
          <button type="button" className="link" onClick={() => void copy(url)}>
            {t(copied ? "settings.signInCopied" : "settings.signInCopy")}
          </button>
        ) : null}
        <button type="button" className="secondary" disabled={stopping} onClick={stopSigningIn}>
          {t(stopping ? "folder.stopping" : "folder.stop")}
        </button>
      </div>
    </>
  );
}

/** The account's form: the address first, whose provider is found by itself where it is known. */
function AccountForm({
  saved,
  hasPassword,
  offered,
  onSignIn,
  onSave,
  onCancel,
}: {
  saved: MailAccount | null;
  hasPassword: boolean;
  /** The providers this build can sign in at. */
  offered: readonly MailSignIn[];
  onSignIn: (provider: MailSignIn) => void;
  onSave: (account: MailAccount, password: string | null) => Promise<boolean>;
  onCancel?: () => void;
}) {
  const { t } = useTranslation();
  const [address, setAddress] = useState(saved?.address ?? "");
  const [chosen, setChosen] = useState(saved ? providerOf(saved).id : "");
  // (a server typed by hand)
  const [host, setHost] = useState(saved?.host ?? "");
  const [security, setSecurity] = useState<MailAccount["security"]>(saved?.security ?? "tls");
  const [port, setPort] = useState(String(saved?.port ?? 465));
  const [username, setUsername] = useState(saved?.username ?? "");
  const [password, setPassword] = useState("");
  const [saving, setSaving] = useState(false);

  const provider = PROVIDERS.find((p) => p.id === chosen) ?? null;
  const typed = address.trim();
  const byHand: MailAccount = { address: typed, host: host.trim(), port: Number(port), security, username: username.trim() || typed, signIn: null };
  const account = !isAddress(typed) ? null : provider?.server ? accountAt(provider.server, typed) : chosen === OTHER && byHand.host && byHand.port > 0 && byHand.port < 65536 ? byHand : null;
  // the password saved is that of the account saved: another server or another name asks for its own
  const keeps = hasPassword && !!saved && !!account && account.host === saved.host && account.username === saved.username;

  // the sign-in of the provider chosen; before one is, each there is
  const signIns = offered.filter((at) => !chosen || provider?.signIn === at);

  const typeAddress = (value: string) => {
    setAddress(value);
    const known = providerAt(value.trim());
    if (known) setChosen(known.id);
  };
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!account || saving || !(password || keeps)) return;
    setSaving(true);
    try {
      // (once saved, it is no longer held here)
      if (await onSave(account, password || null)) setPassword("");
    } finally {
      setSaving(false);
    }
  };

  const cancel = onCancel ? (
    <button type="button" className="secondary" onClick={onCancel}>
      {t("book.cancel")}
    </button>
  ) : null;

  return (
    <form className="mail-form" onSubmit={(e) => void submit(e)}>
      <label className="book-field">
        <span>{t("mail.address")}</span>
        <input
          type="email"
          dir="ltr"
          autoComplete="off"
          spellCheck={false}
          placeholder="someone@example.com"
          value={address}
          onChange={(e) => typeAddress(e.currentTarget.value)}
          // (an address of no provider known: its server is typed by hand)
          onBlur={() => {
            if (!chosen && isAddress(typed)) setChosen(OTHER);
          }}
        />
      </label>
      <label className="book-field">
        <span>{t("mail.provider")}</span>
        <select value={chosen} onChange={(e) => setChosen(e.currentTarget.value)}>
          {chosen ? null : <option value="">{t("mail.choose")}</option>}
          {PROVIDERS.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
          <option value={OTHER}>{t("mail.other")}</option>
        </select>
      </label>
      {signIns.length ? (
        <div className="mail-wide sign-in-ways">
          <div className="key-form">
            {signIns.map((at) => (
              <SignInButton key={at} provider={at} onClick={() => onSignIn(at)} />
            ))}
            {onCancel && !provider?.server && chosen ? cancel : null}
          </div>
          <p className="muted">
            {t("mail.signInLeave")} <PrivacyLink />
          </p>
          {signIns.includes("google") ? <TickAtGoogle /> : null}
        </div>
      ) : null}
      {provider && !provider.server ? (
        signIns.length ? null : (
          <p className="mail-wide" role="status">
            {t("mail.notPossible", { provider: provider.name })}
          </p>
        )
      ) : (
        <>
          {signIns.length ? <p className="mail-wide">{t("mail.orPassword")}</p> : null}
          {chosen === OTHER ? (
            <>
              <label className="book-field">
                <span>{t("mail.server")}</span>
                <input type="text" dir="ltr" autoComplete="off" spellCheck={false} placeholder="smtp.example.com" value={host} onChange={(e) => setHost(e.currentTarget.value)} />
              </label>
              <label className="book-field">
                <span>{t("mail.username")}</span>
                <input type="text" dir="ltr" autoComplete="off" spellCheck={false} placeholder={typed} value={username} onChange={(e) => setUsername(e.currentTarget.value)} />
              </label>
              <label className="book-field">
                <span>{t("mail.security")}</span>
                <select
                  value={security}
                  onChange={(e) => {
                    const next = e.currentTarget.value as MailAccount["security"];
                    setSecurity(next);
                    // (each way has its usual port)
                    setPort(next === "tls" ? "465" : "587");
                  }}
                >
                  <option value="tls">TLS</option>
                  <option value="starttls">STARTTLS</option>
                </select>
              </label>
              <label className="book-field">
                <span>{t("mail.port")}</span>
                <input type="text" dir="ltr" inputMode="numeric" autoComplete="off" value={port} onChange={(e) => setPort(e.currentTarget.value.replace(/\D/g, ""))} />
              </label>
            </>
          ) : null}
          <label className="book-field mail-wide">
            <span>{t(provider?.appPassword ? "mail.appPassword" : "mail.password")}</span>
            <input
              type="password"
              // (empty, it says a sentence in the window's language)
              dir={password ? "ltr" : undefined}
              autoComplete="off"
              spellCheck={false}
              placeholder={keeps ? t("mail.keep") : undefined}
              value={password}
              onChange={(e) => setPassword(e.currentTarget.value)}
            />
          </label>
          {provider?.appPassword ? (
            <p className="muted mail-wide">
              {t("mail.appPasswordHint", { provider: provider.name })}{" "}
              <button type="button" className="link" onClick={() => void openUrl(provider.appPassword!)}>
                {t("mail.appPasswordMake")}
              </button>
            </p>
          ) : null}
          {provider?.switchedOn ? (
            <p className="muted mail-wide">
              {/* (GMX without the addresses that tell its two houses apart in the list) */}
              {t("mail.switchHint", { provider: provider.name.replace(/ \(.*/, "") })}{" "}
              <button type="button" className="link" onClick={() => void openUrl(provider.switchedOn!)}>
                {t("mail.switchHow")}
              </button>
            </p>
          ) : null}
          <div className="key-form mail-wide">
            <button type="submit" className="primary" disabled={saving || !account || !(password || keeps)}>
              {t("mail.save")}
            </button>
            {cancel}
          </div>
        </>
      )}
    </form>
  );
}

/** What an address looks like on a reader of this family. */
const addressLike = (profile: string) => (profile === "kindle" ? "someone@kindle.com" : "someone@example.com");

/** The address books are sent to, typed in place and saved when the field is left or Enter is pressed. */
export function AddressField({ reader, onSave }: { reader: KnownReader; onSave: (address: string | null) => void }) {
  const { t } = useTranslation();
  const kept = reader.address ?? "";
  const [value, setValue] = useState(kept);
  const typed = value.trim();
  const wrong = !!typed && !isAddress(typed);
  const save = () => {
    if (typed === kept) return;
    if (wrong) sayFailed(t("mail.badAddress", { address: typed }));
    else onSave(typed || null);
  };
  return (
    <label className="owner-field address-field">
      <span className="muted small">{t("mail.readerAddress")}</span>
      <input
        type="email"
        dir="ltr"
        value={value}
        autoComplete="off"
        spellCheck={false}
        aria-invalid={wrong || undefined}
        placeholder={addressLike(reader.profile)}
        onChange={(e) => setValue(e.currentTarget.value)}
        onBlur={save}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
      />
    </label>
  );
}

/** Where a Kindle's address is found, and where the account's own is to be approved. */
export function KindleNote() {
  const { t } = useTranslation();
  return (
    <p className="muted">
      {t("mail.kindle")}{" "}
      <button type="button" className="link" onClick={() => void openApproved()}>
        {t("mail.approved")}
      </button>
    </p>
  );
}

/** A reader never plugged in, added by its family, its address, and a name when it has one of its own. */
export function AddReader({ onAdded, onFamily }: { onAdded: () => void; onFamily: (profile: string | null) => void }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [profiles, setProfiles] = useState<ReaderProfile[]>([]);
  const [profile, setProfile] = useState("kindle");
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  useEffect(() => {
    if (!open) return;
    invoke<ReaderProfile[]>("device_profiles")
      .then(setProfiles)
      .catch((e) => sayFailed(t("said.profilesNotRead"), e));
  }, [open, t]);

  const show = (on: boolean) => {
    setOpen(on);
    setName("");
    setAddress("");
    setProfile("kindle");
    onFamily(on ? "kindle" : null);
  };
  // (its family's name when it has none of its own: "Kindle")
  const family = profiles.find((p) => p.id === profile)?.name ?? "";
  const called = name.trim() || family;
  const typed = address.trim();
  const add = async (e: FormEvent) => {
    e.preventDefault();
    if (!called || !isAddress(typed)) return;
    try {
      await invoke<KnownReader>("reader_add", { name: called, profile, address: typed });
      show(false);
      onAdded();
    } catch (err) {
      sayFailed(t("mail.notAdded"), err, { about: called });
    }
  };

  if (!open)
    return (
      <div className="key-form">
        <button type="button" className="secondary" onClick={() => show(true)}>
          {t("mail.addReader")}
        </button>
      </div>
    );
  return (
    <form className="mail-form" aria-label={t("mail.addReader")} onSubmit={(e) => void add(e)}>
      <label className="book-field">
        <span>{t("reader.family")}</span>
        <select
          value={profile}
          onChange={(e) => {
            setProfile(e.currentTarget.value);
            onFamily(e.currentTarget.value);
          }}
        >
          {profiles.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name || t("reader.familyOther")}
            </option>
          ))}
        </select>
      </label>
      <label className="book-field">
        <span>{t("mail.name")}</span>
        <input type="text" dir="auto" maxLength={60} autoComplete="off" placeholder={family} value={name} onChange={(e) => setName(e.currentTarget.value)} />
      </label>
      <label className="book-field mail-wide">
        <span>{t("mail.readerAddress")}</span>
        <input type="email" dir="ltr" autoComplete="off" spellCheck={false} placeholder={addressLike(profile)} value={address} onChange={(e) => setAddress(e.currentTarget.value)} />
      </label>
      <div className="key-form mail-wide">
        <button type="submit" className="primary" disabled={!called || !isAddress(typed)}>
          {t("mail.add")}
        </button>
        <button type="button" className="secondary" onClick={() => show(false)}>
          {t("book.cancel")}
        </button>
      </div>
    </form>
  );
}
