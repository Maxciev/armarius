import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import type { CalibreColumn } from "../types";

/**
 * Coming from calibre, said (session 63 of the audit): one sentence naming the custom columns of
 * calibre's that are not taken in, and saying they stay, untouched, in calibre's own file. In the
 * plan of the first opening and in Settings › My library; nothing when there is none.
 */
export function CalibreColumnsSaid({ columns }: { columns: CalibreColumn[] | null | undefined }) {
  const { t, i18n } = useTranslation();
  if (!columns?.length) return null;
  const names = new Intl.ListFormat(i18n.language, { type: "conjunction" }).format(columns.map((c) => t("welcome.calibreColumnName", { name: c.name })));
  return <p className="calibre-columns">{t("welcome.calibreColumns", { count: columns.length, names })}</p>;
}

/** Settings › My library: the same, asked of the library's folder for as long as calibre's database is in it. */
export function CalibreColumnsKept({ folder }: { folder: string }) {
  const [columns, setColumns] = useState<CalibreColumn[] | null>(null);
  useEffect(() => {
    let current = true;
    invoke<CalibreColumn[] | null>("calibre_columns").then(
      (said) => current && setColumns(said),
      // (a sentence that cannot be said is not a fault: the library is read as it is)
      () => current && setColumns(null),
    );
    return () => {
      current = false;
    };
  }, [folder]);
  return <CalibreColumnsSaid columns={columns} />;
}
