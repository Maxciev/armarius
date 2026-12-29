import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import { sayFailed } from "../messages";
import { RATES } from "../reading";
import type { Reader } from "./reader";
import { Speaker } from "./speaker";
import { ALOUD, languageOf, voiceAmong, voiceName, VOICES, voicesFor } from "./voices";

/** "Read aloud": the strip under the page, as long as it is asked for. */
export default function Aloud({ reader }: { reader: Reader }) {
  return reader.kept[ALOUD] && reader.view ? <Strip reader={reader} view={reader.view} /> : null;
}

function Strip({ reader, view }: { reader: Reader; view: NonNullable<Reader["view"]> }) {
  const { t, i18n } = useTranslation();
  const { book, look, onLook, shown, keep } = reader;
  const [playing, setPlaying] = useState(false);
  const offered = voicesFor(book, reader.kept[VOICES]);
  const voice = voiceAmong(offered, look.voices);
  const rate = look.rate ?? 1;
  const button = useRef<HTMLButtonElement>(null);
  const latest = useLatest({
    playing: setPlaying,
    turn: () => reader.turn(1),
    failed: (what: "voice" | "page", error: unknown) => sayFailed(t(what === "voice" ? "reading.aloud.failed" : "said.pageNotTurned"), error, { about: book.title }),
  });
  const [speaker] = useState(
    () =>
      new Speaker(view, {
        playing: (on) => latest.current.playing(on),
        turn: () => latest.current.turn(),
        failed: (what, error) => latest.current.failed(what, error),
      }),
  );

  // (in this order: the voice is chosen before the first sentence is said)
  useEffect(() => {
    speaker.open();
    return () => speaker.close();
  }, [speaker]);
  useEffect(() => speaker.choose(voice, rate), [speaker, voice, rate]);
  // read as soon as asked; silent once the book is left for another tab, and until it is asked again
  useEffect(() => {
    if (!shown) speaker.pause();
  }, [speaker, shown]);
  useEffect(() => {
    speaker.play();
    button.current?.focus({ preventScroll: true });
  }, [speaker]);

  const speed = new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2 });
  return (
    <div className="reading-aloud" role="group" aria-label={t("reading.aloud.name")}>
      <button type="button" className="secondary" onClick={() => speaker.step(-1)} aria-label={t("reading.aloud.before")} title={t("reading.aloud.before")}>
        <span aria-hidden="true">‹</span>
      </button>
      <button ref={button} type="button" className="secondary reading-aloud-play" onClick={() => (playing ? speaker.pause() : speaker.play())}>
        {t(playing ? "reading.aloud.pause" : "reading.aloud.play")}
      </button>
      <button type="button" className="secondary" onClick={() => speaker.step(1)} aria-label={t("reading.aloud.after")} title={t("reading.aloud.after")}>
        <span aria-hidden="true">›</span>
      </button>
      <select
        className="reading-aloud-voice"
        aria-label={t("reading.aloud.voice")}
        value={voice?.voiceURI ?? ""}
        onChange={(e) => {
          const chosen = offered.find(({ voiceURI }) => voiceURI === e.target.value);
          if (chosen) onLook({ ...look, voices: { ...look.voices, [languageOf(chosen)]: chosen.voiceURI } });
        }}
      >
        {offered.map((one) => (
          <option key={one.voiceURI} value={one.voiceURI}>
            {voiceName(one, offered, i18n.language)}
          </option>
        ))}
      </select>
      <select aria-label={t("reading.aloud.speed")} value={rate} onChange={(e) => onLook({ ...look, rate: Number(e.target.value) })}>
        {RATES.map((one) => (
          <option key={one} value={one}>
            {`${speed.format(one)} ×`}
          </option>
        ))}
      </select>
      <button type="button" className="secondary" onClick={() => keep(ALOUD, false)} aria-label={t("reading.aloud.stop")} title={t("reading.aloud.stop")}>
        <span aria-hidden="true">×</span>
      </button>
    </div>
  );
}
