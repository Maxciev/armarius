// A library taken from a computer (`taking.ts`): what a phone shows where a computer has its folder
// to choose, at the first opening and in Settings › My library. First where the address and the
// password are, and the two to type; then what that computer has, and what to take of it. Once books
// were taken: where they come from, bringing them up to date, another choice, forgetting the computer.

import { useEffect, useId, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import type { LibraryView } from "../types";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { takeBooks, type Taking as Asked, type TakingOffer, type TakingState } from "../taking";
import { useJobs } from "../underWay";

interface Props {
  /** The library the books come into, before they come. */
  onLibrary: (view: LibraryView) => void;
}

export function Taking({ onLibrary }: Props) {
  const { t, i18n } = useTranslation();
  const [state, setState] = useState<TakingState | null>(null);
  const [choosing, setChoosing] = useState(false);
  const running = useJobs().some((job) => job.work.kind === "taking");

  // (asked again once a taking ends, whoever began it)
  useEffect(() => {
    if (running) return;
    let over = false;
    invoke<TakingState>("taking_state").then(
      (found) => {
        if (!over) setState(found);
      },
      (e) => sayFailed(errorMessage(e)),
    );
    return () => {
      over = true;
    };
  }, [running]);

  const take = async (asked: Asked) => {
    if (await takeBooks(asked, onLibrary)) setChoosing(false);
  };
  const forget = async () => {
    try {
      setState(await invoke<TakingState>("taking_forget"));
      say(t("taking.forgotten"));
    } catch (e) {
      sayFailed(errorMessage(e));
    }
  };

  if (!state) return null;
  if (!state.possible) return <p className="muted">{errorMessage({ code: "takingOther", detail: "" })}</p>;
  if (!state.from || choosing) return <Choosing state={state} running={running} onTake={take} />;
  const { address, name, last, shelves } = state.from;
  return (
    <div className="taking">
      <p>
        {t("taking.from")} {name ? <bdi>{name}</bdi> : null} <bdi dir="ltr">{address}</bdi>
      </p>
      {last ? <p className="muted">{t("taking.last", { date: new Intl.DateTimeFormat(i18n.language, { dateStyle: "long", timeStyle: "short" }).format(new Date(last)) })}</p> : null}
      <p className="muted">{t("taking.here")}</p>
      {running ? <p className="muted">{t("work.seeBelow")}</p> : null}
      <div className="folder-actions">
        <button type="button" className="primary" disabled={running} onClick={() => (state.hasPassword ? void take({ address, password: null, shelves }) : setChoosing(true))}>
          {t("taking.again")}
        </button>
        <button type="button" className="secondary" disabled={running} onClick={() => setChoosing(true)}>
          {t("taking.others")}
        </button>
        <button type="button" className="secondary" disabled={running} onClick={() => void forget()}>
          {t("taking.forget")}
        </button>
      </div>
    </div>
  );
}

/** The address and the password, then what to take. */
function Choosing({ state, running, onTake }: { state: TakingState; running: boolean; onTake: (asked: Asked) => Promise<void> }) {
  const { t, i18n } = useTranslation();
  const [address, setAddress] = useState(state.from?.address ?? "");
  const [password, setPassword] = useState("");
  const [looking, setLooking] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const [offer, setOffer] = useState<TakingOffer | null>(null);
  const [whole, setWhole] = useState(!state.from?.shelves);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set(state.from?.shelves));
  const id = useId();
  const nf = new Intl.NumberFormat(i18n.language);
  // (the password saved is the one of the computer known: another address asks for its own)
  const kept = state.hasPassword && address.trim() === state.from?.address;

  const look = async (e: FormEvent) => {
    e.preventDefault();
    if (looking || !address.trim() || (!password.trim() && !kept)) return;
    setLooking(true);
    setFailed(null);
    setOffer(null);
    try {
      setOffer(await invoke<TakingOffer>("taking_look", { address, password: password.trim() ? password : null }));
    } catch (e) {
      setFailed(errorMessage(e));
    } finally {
      setLooking(false);
    }
  };
  // (what was found is of the address and the password it was found with)
  const typed = (set: (value: string) => void) => (e: { currentTarget: { value: string } }) => {
    set(e.currentTarget.value);
    setOffer(null);
    setFailed(null);
  };
  const shelves = offer?.shelves.filter((shelf) => chosen.has(shelf.id)).map((shelf) => shelf.id) ?? [];
  const all = whole || !offer?.shelves.length;

  return (
    <div className="taking">
      <p id={`${id}-where`} className="muted">
        {t("taking.where")}
      </p>
      <form className="taking-form" onSubmit={(e) => void look(e)} aria-describedby={`${id}-where`}>
        <label>
          {t("taking.address")}
          {/* (no correction, no capital: an address typed on a phone's keyboard stays as it is typed) */}
          <input
            type="text"
            dir="ltr"
            inputMode="url"
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            placeholder="192.168.1.20:8380"
            value={address}
            disabled={running}
            onChange={typed(setAddress)}
          />
        </label>
        <label>
          {t("mail.password")}
          <input type="password" dir="ltr" autoComplete="off" aria-describedby={`${id}-kept`} value={password} disabled={running} onChange={typed(setPassword)} />
        </label>
        <p id={`${id}-kept`} className="muted">
          {kept ? `${t("mail.keep")} ` : null}
          {t(state.keysInVault ? "served.vault" : "served.file")}
        </p>
        <button type="submit" className={offer ? "secondary" : "primary"} disabled={looking || running || !address.trim() || (!password.trim() && !kept)}>
          {t(looking ? "taking.looking" : "taking.look")}
        </button>
      </form>
      <div role="status">
        {failed ? <p className="banner banner-error">{failed}</p> : null}
        {offer ? (
          <p>
            {offer.name ? (
              <>
                <strong>
                  <bdi>{offer.name}</bdi>
                </strong>{" "}
                ·{" "}
              </>
            ) : null}
            {offer.books ? t("taking.books", { n: nf.format(offer.books) }) : t("served.web.empty")}
          </p>
        ) : null}
      </div>
      {offer?.books ? (
        <>
          {offer.shelves.length ? (
            <fieldset className="taking-what">
              <legend>{t("taking.which")}</legend>
              <label className="check">
                <input type="radio" name={`${id}-what`} checked={whole} onChange={() => setWhole(true)} /> {t("taking.whole")}
              </label>
              <label className="check">
                <input type="radio" name={`${id}-what`} checked={!whole} onChange={() => setWhole(false)} /> {t("taking.some")}
              </label>
              {whole ? null : (
                <ul className="taking-shelves" aria-label={t("taking.some")}>
                  {offer.shelves.map((shelf) => (
                    <li key={shelf.id}>
                      <label className="check">
                        <input
                          type="checkbox"
                          checked={chosen.has(shelf.id)}
                          onChange={(e) => {
                            const next = new Set(chosen);
                            if (e.currentTarget.checked) next.add(shelf.id);
                            else next.delete(shelf.id);
                            setChosen(next);
                          }}
                        />{" "}
                        <bdi>{shelf.kind === "toRead" ? t("readingLife.toRead") : shelf.name}</bdi> <span className="muted">{nf.format(shelf.books)}</span>
                      </label>
                    </li>
                  ))}
                </ul>
              )}
            </fieldset>
          ) : null}
          <p className="muted">{t("taking.here")}</p>
          <button
            type="button"
            className="primary"
            disabled={running || (!all && !shelves.length)}
            onClick={() => void onTake({ address: offer.address, password: password.trim() ? password : null, shelves: all ? null : shelves })}
          >
            {t("taking.start")}
          </button>
        </>
      ) : null}
    </div>
  );
}
