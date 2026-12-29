import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { errorMessage } from "../library";
import { noteType } from "./beside";
import { DEFINE, languageOf, showDictionarySetting, type Definition } from "./wordAsked";
import { NoteBeside } from "./NoteBeside";
import type { Passage, Reader } from "./reader";

type Answer = { found: Definition[] } | { failed: unknown };

const codeOf = (error: unknown) => (error && typeof error === "object" && "code" in error ? String((error as { code: unknown }).code) : "");

/** The meanings of the word selected, once "Define" is pressed. */
export default function Define({ reader }: { reader: Reader }) {
  const passage = reader.kept[DEFINE] as Passage | null | undefined;
  // (another word asked while one is shown is drawn anew)
  return passage ? <Meanings key={`${passage.index} ${passage.box.left} ${passage.box.top} ${passage.text}`} passage={passage} reader={reader} /> : null;
}

function Meanings({ passage, reader }: { passage: Passage; reader: Reader }) {
  const { t, i18n } = useTranslation();
  const { view, book, look, panel, keep } = reader;
  const word = passage.text.trim().replace(/\s+/g, " ");
  const [language] = useState(() => languageOf(passage, book, i18n.language));
  const [tries, setTries] = useState(1);
  const [answer, setAnswer] = useState<Answer | null>(null);

  useEffect(() => {
    let over = false;
    invoke<Definition[]>("define", { word, language }).then(
      (found) => !over && setAnswer({ found }),
      (failed: unknown) => !over && setAnswer({ failed }),
    );
    return () => {
      over = true;
    };
  }, [word, language, tries]);

  // another page, another panel, another look, another size of the window: it is closed
  const [was] = useState({ panel, look, cfi: view?.lastLocation?.cfi });
  const leave = useCallback(() => keep(DEFINE, null), [keep]);
  const left = was.panel !== panel || was.look !== look;
  useEffect(() => {
    if (left) leave();
  }, [left, leave]);
  useEffect(() => {
    const turned = (e: CustomEvent<{ cfi?: string }>) => e.detail.cfi !== was.cfi && leave();
    view?.addEventListener("relocate", turned);
    window.addEventListener("resize", leave);
    return () => {
      view?.removeEventListener("relocate", turned);
      window.removeEventListener("resize", leave);
    };
  }, [view, was, leave]);
  const close = useCallback(() => {
    leave();
    passage.doc.defaultView?.focus();
  }, [leave, passage]);

  if (left) return null;
  const found = answer && "found" in answer ? answer.found : [];
  const code = answer && "failed" in answer ? codeOf(answer.failed) : null;
  const off = code === "dictionaryOff";
  const sources = [...new Set(found.map(({ source }) => source))];
  return (
    <NoteBeside
      view={view}
      box={passage.box}
      label={t("reader.define.label")}
      close="add.close"
      className="reading-define"
      onClose={close}
      end={
        off ? (
          <button type="button" className="secondary" onClick={showDictionarySetting}>
            {t("nav.settings")} › {t("settings.parts.sources")}
          </button>
        ) : code !== null && code !== "dictionaryNothing" ? (
          <button
            type="button"
            className="secondary"
            onClick={() => {
              setAnswer(null);
              setTries(tries + 1);
            }}
          >
            {t("reader.define.again")}
          </button>
        ) : sources.length ? (
          <p className="reading-define-source small">
            {sources.map((source) => (
              <button key={source} type="button" className="link" onClick={() => void openUrl(source)}>
                {new URL(source).hostname}: {decodeURIComponent(source.split("/").pop() ?? "").replace(/_/g, " ")}
              </button>
            ))}
            <span className="muted">CC BY-SA 4.0</span>
          </p>
        ) : null
      }
    >
      <div className="reading-footnote-text" role="status" style={noteType(look)}>
        {!answer ? <p>{t("reader.define.asking", { word })}</p> : null}
        {answer && "failed" in answer ? <p>{errorMessage(answer.failed)}</p> : null}
        {found.map(({ word: named, language: of, saidIn, kind, meanings }, n) => (
          <section key={n} lang={saidIn} dir="auto">
            <h3>
              <span lang={of}>{named}</span>
              {kind ? <small className="muted">{kind}</small> : null}
            </h3>
            <ol>
              {meanings.map((meaning, m) => (
                <li key={m}>{meaning}</li>
              ))}
            </ol>
          </section>
        ))}
      </div>
    </NoteBeside>
  );
}
