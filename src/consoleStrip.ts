// What the dresses say over the page (`components/ConsoleStrip.tsx` in "grid", `stamp.ts` in "street",
// `components/TileBar.tsx` in "tiles"): a version and a day, short.

/** "1.0.0" as "V1.0", "0.9.1" as "V0.9.1": a last number that is nought is left out. */
export function sayingVersion(version: string): string {
  return `V${version.replace(/^(\d+\.\d+)\.0$/, "$1")}`;
}

/** A day in figures, in the language's own order, a dash between them: "21-12-2026" in French. */
export function sayingDay(day: Date, language: string): string {
  return new Intl.DateTimeFormat(language, { day: "2-digit", month: "2-digit", year: "numeric", numberingSystem: "latn", calendar: "gregory" })
    .formatToParts(day)
    .filter((part) => part.type === "day" || part.type === "month" || part.type === "year")
    .map((part) => part.value)
    .join("-");
}

/** The day of the week and the time, as the language writes them: "mardi 14:32" in French, "Tuesday 2:32 PM" in English. */
export function sayingClock(day: Date, language: string): string {
  return new Intl.DateTimeFormat(language, { weekday: "long", hour: "numeric", minute: "2-digit", numberingSystem: "latn", calendar: "gregory" }).format(day);
}
