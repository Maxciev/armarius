import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ConvertDownload, ConvertEngine } from "../types";
import { errorMessage, fmtBytes } from "../library";

interface Props {
  /** The converter is here: Librarian's own, just downloaded, or calibre found once installed. */
  onEngine: (engine: ConvertEngine) => void;
  disabled?: boolean;
}

/**
 * What to do without calibre: download calibre's converter for Librarian (where Librarian can),
 * with what it weighs, or install calibre; then look for it again. Nothing is downloaded before
 * the user asks.
 */
export function ConverterDownload({ onEngine, disabled }: Props) {
  const { t } = useTranslation();
  const [offer, setOffer] = useState<ConvertDownload | null | undefined>(undefined);
  const [step, setStep] = useState<{ done: number; total: number } | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [looking, setLooking] = useState(false);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    invoke<ConvertDownload | null>("convert_download_info")
      .then((found) => alive.current && setOffer(found))
      .catch(() => alive.current && setOffer(null));
    return () => {
      alive.current = false;
    };
  }, []);

  const lookAgain = async () => {
    setLooking(true);
    setError(null);
    const found = await invoke<ConvertEngine | null>("convert_engine", { again: true }).catch(() => null);
    if (!alive.current) return;
    setLooking(false);
    if (found) onEngine(found);
    else setError({ code: "convertNoEngine" });
  };

  const download = async () => {
    if (!offer) return;
    setError(null);
    setStep({ done: 0, total: offer.bytes });
    const unlisten = await listen<[number, number]>("convert-download", (e) => alive.current && setStep({ done: e.payload[0], total: e.payload[1] }));
    try {
      const found = await invoke<ConvertEngine | null>("convert_download");
      if (alive.current && found) onEngine(found);
    } catch (e) {
      if (alive.current && (e as { code?: string })?.code !== "cancelled") setError(e);
    } finally {
      unlisten();
      if (alive.current) setStep(null);
    }
  };

  const unpacking = step && step.total > 0 && step.done >= step.total;
  return (
    <div className="converter-download">
      {step ? (
        <div className="folder-progress" role="status">
          <span>{unpacking ? t("convert.unpacking") : t("convert.downloading", { done: fmtBytes(step.done), total: fmtBytes(step.total) })}</span>
          {unpacking ? <progress /> : <progress max={step.total || 1} value={step.done} />}
          <button type="button" className="secondary" onClick={() => invoke("cancel_convert")}>
            {t("reader.stop")}
          </button>
        </div>
      ) : (
        <>
          <p className="muted small">{offer ? t("convert.downloadOffer", { size: fmtBytes(offer.bytes), disk: fmtBytes(offer.keptBytes) }) : t("convert.installOffer")}</p>
          <div className="pills">
            {offer ? (
              <button type="button" className="secondary" disabled={disabled} onClick={download}>
                {t("convert.download", { size: fmtBytes(offer.bytes) })}
              </button>
            ) : null}
            <button type="button" className="link small" disabled={disabled || looking} onClick={lookAgain}>
              {offer ? t("convert.alreadyInstalled") : t("convert.lookAgain")}
            </button>
          </div>
        </>
      )}
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
    </div>
  );
}
