// The library's own fields in the panel of the filters (`FindControls.tsx`): a part for each, by its
// kind. A file of its own, read when the panel is first opened on a library that has some.

import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { toggled, type Facets, type Filters } from "../finding";
import { isDay, useFields, withFieldFilter, type Field, type FieldFilter } from "../ownFields";
import { PickList } from "./FindControls";

interface Props {
  facets: Facets;
  filters: Filters;
  onChange: (fields: Filters["fields"]) => void;
}

export default function FieldFilters({ facets, filters, onChange }: Props) {
  const fields = useFields();
  return (
    <>
      {fields.map((field) => (
        <OneField key={field.id} field={field} facets={facets} filter={filters.fields?.[field.id]} onChange={(filter) => onChange(withFieldFilter(filters.fields, field.id, filter))} />
      ))}
    </>
  );
}

function OneField({ field, facets, filter, onChange }: { field: Field; facets: Facets; filter: FieldFilter | undefined; onChange: (filter: FieldFilter | undefined) => void }) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  const counts = facets.fields?.[field.id] ?? [];
  const is = filter && "is" in filter ? filter.is : [];
  const filled = filter && "filled" in filter ? filter.filled : undefined;
  const chip = (label: ReactNode, set: FieldFilter, pressed: boolean) => (
    <button type="button" className="chip chip-small" aria-pressed={pressed} onClick={() => onChange(pressed ? undefined : set)}>
      {label}
    </button>
  );
  const either = (
    <div className="chips">
      {chip(t("fields.filled"), { filled: true }, filled === true)}
      {chip(t("fields.notFilled"), { filled: false }, filled === false)}
    </div>
  );

  if (field.kind === "yesNo") {
    const yes = filter && "yes" in filter ? filter.yes : undefined;
    const count = (value: string) => {
      const found = counts.find((c) => c.value === value);
      return found ? <span className="muted">{nf.format(found.books)}</span> : null;
    };
    return (
      <section>
        <h3 dir="auto">{field.name}</h3>
        <div className="chips">
          {chip(
            <>
              {t("readerBooks.yes")} {count("yes")}
            </>,
            { yes: true },
            yes === true,
          )}
          {chip(
            <>
              {t("readerBooks.no")} {count("no")}
            </>,
            { yes: false },
            yes === false,
          )}
          {chip(t("fields.notFilled"), { filled: false }, filled === false)}
        </div>
      </section>
    );
  }

  if (field.kind === "number" || field.kind === "date") {
    const bounds = filter && ("from" in filter || "to" in filter) ? filter : {};
    const bound = (text: string): number | string | undefined => {
      if (field.kind === "date") return isDay(text) ? text : undefined;
      const number = Number(text);
      return text.trim() && Number.isFinite(number) ? number : undefined;
    };
    const box = (side: "from" | "to", label: string) => (
      <label>
        <span>{label}</span>
        <input
          type={field.kind}
          step={field.kind === "number" ? "any" : undefined}
          value={bounds[side] ?? ""}
          onChange={(e) => {
            const { [side]: _, ...other } = bounds;
            const value = bound(e.currentTarget.value);
            onChange(value === undefined ? other : { ...other, [side]: value });
          }}
        />
      </label>
    );
    return (
      <section role="group" aria-label={field.name}>
        <h3 dir="auto">{field.name}</h3>
        <div className="filter-years">
          {box("from", t("find.yearFrom"))}
          {box("to", t("find.yearTo"))}
        </div>
        {either}
      </section>
    );
  }

  // (nothing to choose among: no part, but for a filter set already)
  if (!counts.length && !filter) return null;
  return (
    <PickList label={field.name} placeholder={t("fields.search", { name: field.name })} counts={counts} chosen={is} onToggle={(value) => onChange({ is: toggled(is, value) })}>
      {either}
    </PickList>
  );
}
