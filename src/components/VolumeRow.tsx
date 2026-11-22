import { useState } from "react";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { UnitResult, Volume } from "../types";
import { fmtIndex } from "../library";
import { fmtReleaseDate, isNew, sourceLabel } from "../releases";
import { BuyPanel } from "./BuyPanel";

interface Props {
  unit: UnitResult;
  volume: Volume;
  /** Series name to show before the number (on the Missing books page). */
  series?: string;
  onOpenSeries?: (series: string) => void;
}

/** One missing or announced volume: number, title, date, where to buy, link to the source. */
export function VolumeRow({ unit, volume, series, onOpenSeries }: Props) {
  const { t } = useTranslation();
  const [buying, setBuying] = useState(false);
  const date = fmtReleaseDate(volume);
  const when =
    volume.status === "upcoming"
      ? date
        ? t("missing.expected", { date })
        : t("missing.dateUnknown")
      : date
        ? t("missing.released", { date })
        : null;
  return (
    <li className={volume.status === "upcoming" ? "volume upcoming" : "volume"}>
      <div className="volume-line">
        <span className="volume-number" aria-hidden="true">
          {fmtIndex(volume.position)}
        </span>
        <span className="volume-main">
          <span className="volume-title" dir="auto">
            {volume.title}
            {isNew(unit, volume) ? <span className="tag-new">{t("missing.newTag")}</span> : null}
          </span>
          <span className="volume-meta">
            {series ? (
              <>
                <button type="button" className="link" onClick={() => onOpenSeries?.(unit.series)}>
                  <bdi>{series}</bdi>
                </button>
                {unit.cycle ? (
                  <>
                    {" › "}
                    <bdi>{unit.cycle}</bdi>
                  </>
                ) : null}
                {" · "}
              </>
            ) : null}
            {when}
            {volume.publisher ? (
              <>
                {" · "}
                <bdi>{volume.publisher}</bdi>
              </>
            ) : null}
          </span>
        </span>
        <span className="volume-actions">
          {date || volume.status === "missing" ? (
            <button type="button" className="secondary" aria-expanded={buying} onClick={() => setBuying(!buying)}>
              {buying ? t("buy.close") : t("buy.open")}
            </button>
          ) : null}
          {volume.url ? (
            <button type="button" className="link small" onClick={() => openUrl(volume.url!)}>
              {t("missing.openSource", { source: sourceLabel(unit.source) })}
            </button>
          ) : null}
        </span>
      </div>
      {buying ? <BuyPanel unit={unit} volume={volume} /> : null}
    </li>
  );
}
