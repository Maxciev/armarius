import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { ReleaseStore, Settings, UnitResult, Volume } from "../types";
import { normalize } from "../library";
import { onPhone } from "../phone";
import { byReleaseDate, isRecent, releasesByList, sourceLabel } from "../releases";
import { Discover } from "./Discover";
import { VolumeRow } from "./VolumeRow";
import { WatchBar } from "./WatchBar";

type Entry = { unit: UnitResult; volume: Volume };

interface Props {
  store: ReleaseStore | null;
  /** The search of the column: only the volumes it names are shown. */
  query: string;
  settings: Settings | null;
  running: boolean;
  onCheck: () => void;
  onOpenSettings: () => void;
  onOpenSeries: (series: string) => void;
  /** Settings, at the assistant's part ("You might like"). */
  onOpenAssistant: () => void;
  onOpenBook: (id: number) => void;
}

/** A list's title, and what the edge round its numbers means: brown for a volume that is out, green for one announced. */
function ListHead({ id, title, hint, sign }: { id: string; title: string; hint?: string; sign?: "out" | "soon" }) {
  const { t } = useTranslation();
  return (
    <div className="panel-head">
      <h2 id={id}>{title}</h2>
      {hint ? <span className="muted small">{hint}</span> : null}
      {sign ? (
        <span className={sign === "soon" ? "number-key upcoming" : "number-key"}>
          <span className="number-key-sign" aria-hidden="true" />
          {t(sign === "soon" ? "missing.keySoon" : "missing.keyOut")}
        </span>
      ) : null}
    </div>
  );
}

export function MissingPage(props: Props) {
  const { t, i18n } = useTranslation();
  const { store, query, onOpenSeries } = props;
  const words = useMemo(() => normalize(query).split(" ").filter(Boolean), [query]);

  const { recent, upcoming, groups } = useMemo(() => {
    const recent: Entry[] = [];
    const upcoming: Entry[] = [];
    const groups: { series: string; names: string[]; units: UnitResult[]; owned: number; total: number; main: Entry[]; extras: Entry[] }[] = [];
    for (const list of releasesByList(store)) {
      // A volume is shown when every word of the search is in its title, its authors, or the
      // names of its series (the library's, the cycle's, the source's).
      const around = [...list.names, ...list.units.flatMap((u) => [u.cycle ?? "", u.sourceName ?? ""])].join(" ");
      const named = (entry: Entry) => {
        if (!words.length) return true;
        const hay = normalize([around, entry.volume.title, ...(entry.volume.authors ?? [])].join(" "));
        return words.every((w) => hay.includes(w));
      };
      const shown = list.volumes.filter(named);
      const main = shown.filter((v) => v.volume.status === "missing" && !v.volume.extra && !isRecent(v.volume));
      const extras = shown.filter((v) => v.volume.status === "missing" && v.volume.extra);
      const counted = list.volumes.filter((v) => !v.volume.extra && v.volume.status !== "upcoming");
      if (main.length || extras.length) {
        groups.push({
          series: list.series,
          names: list.names,
          units: list.units,
          owned: counted.filter((v) => v.volume.status === "owned").length,
          total: counted.length,
          main,
          extras,
        });
      }
      for (const entry of shown) {
        if (entry.volume.status === "upcoming") upcoming.push(entry);
        else if (entry.volume.status === "missing" && !entry.volume.extra && isRecent(entry.volume)) recent.push(entry);
      }
    }
    const collator = new Intl.Collator(i18n.language, { sensitivity: "base", numeric: true });
    recent.sort((a, b) => byReleaseDate(b.volume, a.volume));
    upcoming.sort((a, b) => byReleaseDate(a.volume, b.volume));
    groups.sort((a, b) => b.main.length - a.main.length || collator.compare(a.series, b.series));
    return { recent, upcoming, groups };
  }, [store, words, i18n.language]);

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
          {words.length ? (
            <p className="muted" aria-live="polite">
              {t("missing.filtered", { query: query.trim() })}
            </p>
          ) : null}
        </div>
      </header>
      <WatchBar {...props} />

      {/* (nothing checked yet: the bar above says so, once) */}
      {!checkedAnything ? null : (
        <>
          {recent.length ? (
            <section className="panel working" aria-labelledby="t-recent">
              <ListHead id="t-recent" title={t("missing.newReleases")} hint={t("missing.newHint")} sign="out" />
              <ul className="volumes">
                {recent.map(({ unit, volume }) => (
                  <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} series={unit.series} onOpenSeries={onOpenSeries} />
                ))}
              </ul>
            </section>
          ) : null}

          {upcoming.length ? (
            <section className="panel working" aria-labelledby="t-upcoming">
              <ListHead id="t-upcoming" title={t("missing.upcoming")} sign="soon" />
              <ul className="volumes">
                {upcoming.map(({ unit, volume }) => (
                  <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} series={unit.series} onOpenSeries={onOpenSeries} />
                ))}
              </ul>
            </section>
          ) : null}

          <section className="panel working" aria-labelledby="t-series">
            <ListHead id="t-series" title={t("missing.fromSeries")} sign={groups.length ? "out" : undefined} />
            {groups.length === 0 ? <p className="muted">{words.length ? t("missing.noMatch", { query: query.trim() }) : t("missing.none")}</p> : null}
            <div className="missing-groups">
              {groups.map((group) => (
                <div key={group.series} className="missing-group">
                  <div className="missing-group-head">
                    <span>
                      {group.names.map((name, i) => (
                        <span key={name}>
                          {i ? <span className="muted"> / </span> : null}
                          <button type="button" className="link series-link" onClick={() => onOpenSeries(name)}>
                            <bdi>{name}</bdi>
                          </button>
                        </span>
                      ))}
                    </span>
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
            </div>
          </section>
        </>
      )}
      {/* (filled by an assistant, for whom a phone has no door) */}
      {onPhone() ? null : <Discover settings={props.settings} words={words} onOpenAssistant={props.onOpenAssistant} onOpenBook={props.onOpenBook} />}
    </>
  );
}
