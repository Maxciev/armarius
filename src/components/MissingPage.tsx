import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { ReleaseStore, Settings, UnitResult, Volume } from "../types";
import { byReleaseDate, isRecent, releasesBySeries, sourceLabel } from "../releases";
import { VolumeRow } from "./VolumeRow";
import { WatchBar, type WatchProgress } from "./WatchBar";

type Entry = { unit: UnitResult; volume: Volume };

interface Props {
  store: ReleaseStore | null;
  settings: Settings | null;
  progress: WatchProgress | null;
  running: boolean;
  onCheck: () => void;
  onStop: () => void;
  onOpenSettings: () => void;
  onOpenSeries: (series: string) => void;
}

export function MissingPage(props: Props) {
  const { t, i18n } = useTranslation();
  const { store, onOpenSeries } = props;

  const { recent, upcoming, groups } = useMemo(() => {
    const bySeries = releasesBySeries(store);
    const recent: Entry[] = [];
    const upcoming: Entry[] = [];
    const groups: { series: string; units: UnitResult[]; owned: number; total: number; main: Entry[]; extras: Entry[] }[] = [];
    for (const series of bySeries.values()) {
      const main = series.volumes.filter((v) => v.volume.status === "missing" && !v.volume.extra && !isRecent(v.volume));
      const extras = series.volumes.filter((v) => v.volume.status === "missing" && v.volume.extra);
      const counted = series.volumes.filter((v) => !v.volume.extra && v.volume.status !== "upcoming");
      if (main.length || extras.length) {
        groups.push({
          series: series.series,
          units: series.units,
          owned: counted.filter((v) => v.volume.status === "owned").length,
          total: counted.length,
          main,
          extras,
        });
      }
      for (const entry of series.volumes) {
        if (entry.volume.status === "upcoming") upcoming.push(entry);
        else if (entry.volume.status === "missing" && !entry.volume.extra && isRecent(entry.volume)) recent.push(entry);
      }
    }
    const collator = new Intl.Collator(i18n.language, { sensitivity: "base", numeric: true });
    recent.sort((a, b) => byReleaseDate(b.volume, a.volume));
    upcoming.sort((a, b) => byReleaseDate(a.volume, b.volume));
    groups.sort((a, b) => b.main.length - a.main.length || collator.compare(a.series, b.series));
    return { recent, upcoming, groups };
  }, [store, i18n.language]);

  // The numbers are the source's, not the library's, and the source's list may have places
  // that are not shown (little-known editions): say whose numbers they are.
  const numbering = (units: UnitResult[]) => {
    const lists = units.filter((u) => u.source);
    if (lists.length === 1 && lists[0].sourceName) {
      return t("missing.numbersFromList", { name: lists[0].sourceName, source: sourceLabel(lists[0].source) });
    }
    const sources = [...new Set(lists.map((u) => sourceLabel(u.source)))];
    return sources.length ? t("missing.numbersFromSource", { source: sources.join(", ") }) : "";
  };

  const checkedAnything = !!store && Object.keys(store.units).length > 0;

  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("missing.title")}</h1>
          <p className="muted">{t("missing.intro")}</p>
        </div>
      </header>
      <WatchBar {...props} />

      {!checkedAnything ? (
        <p className="muted">{t("missing.notChecked")}</p>
      ) : (
        <>
          {recent.length ? (
            <section className="panel" aria-labelledby="t-recent">
              <h2 id="t-recent">{t("missing.newReleases")}</h2>
              <p className="muted">{t("missing.newHint")}</p>
              <ul className="volumes">
                {recent.map(({ unit, volume }) => (
                  <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} series={unit.series} onOpenSeries={onOpenSeries} />
                ))}
              </ul>
            </section>
          ) : null}

          {upcoming.length ? (
            <section className="panel" aria-labelledby="t-upcoming">
              <h2 id="t-upcoming">{t("missing.upcoming")}</h2>
              <ul className="volumes">
                {upcoming.map(({ unit, volume }) => (
                  <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} series={unit.series} onOpenSeries={onOpenSeries} />
                ))}
              </ul>
            </section>
          ) : null}

          <section className="panel" aria-labelledby="t-series">
            <h2 id="t-series">{t("missing.fromSeries")}</h2>
            {groups.length === 0 ? <p className="muted">{t("missing.none")}</p> : null}
            {groups.map((group) => (
              <div key={group.series} className="missing-group">
                <div className="missing-group-head">
                  <button type="button" className="link series-link" onClick={() => onOpenSeries(group.series)}>
                    <bdi>{group.series}</bdi>
                  </button>
                  <span className="muted">
                    {t("missing.ownedOf", { owned: group.owned, total: group.total })}
                    {numbering(group.units) ? ` · ${numbering(group.units)}` : null}
                  </span>
                </div>
                {group.main.length ? (
                  <ul className="volumes">
                    {group.main.map(({ unit, volume }) => (
                      <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} />
                    ))}
                  </ul>
                ) : null}
                {group.extras.length ? (
                  <details className="extras">
                    <summary>
                      {t("missing.extras")} · {group.extras.length}
                    </summary>
                    <ul className="volumes">
                      {group.extras.map(({ unit, volume }) => (
                        <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} />
                      ))}
                    </ul>
                  </details>
                ) : null}
              </div>
            ))}
          </section>
        </>
      )}
    </>
  );
}
