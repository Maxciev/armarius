// @vitest-environment jsdom
// The state of the release watch on the Series page: the last check and what it found, and never
// a check that checked nothing (session 29: versions up to 0.7 kept one at every start, and the
// page said "0 checked" of it; the Rust side now forgets it, and the page falls back on the date
// the series were last checked).
import "../testing/window";
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import "../i18n";
import { WatchBar } from "./WatchBar";
import type { ReleaseStore, UnitResult } from "../types";

const unit = (key: string, checkedAt: number): UnitResult => ({
  key,
  series: key,
  cycle: null,
  status: "ok",
  source: "isfdb",
  sourceName: key,
  sourceUrl: null,
  error: null,
  checkedAt,
  firstCheckedAt: checkedAt,
  byCycle: false,
  volumes: [],
});

function draw(store: ReleaseStore | null) {
  return render(<WatchBar store={store} settings={null} running={false} onCheck={() => {}} onOpenSettings={() => {}} />);
}

describe("the release watch's state", () => {
  it("says the last check and what it counted", () => {
    draw({ units: {}, lastRun: { startedAt: 1_700_000_000, finishedAt: 1_700_000_060, checked: 4, notFound: 1, errors: 0, cancelled: false } });
    expect(screen.getByText(/^Last check: /)).toBeTruthy();
    // ("1 errors" until session 75g: a count said as a label, right for one as for many)
    expect(screen.getByText("4 checked · 1 not found · 0 failed")).toBeTruthy();
  });

  it("without a last check kept, says when the series were last checked, and counts nothing", () => {
    const { container } = draw({ units: { a: unit("a", 1_700_000_000), b: unit("b", 1_700_086_400) }, lastRun: null });
    expect(screen.getByText(/^Last check: /)).toBeTruthy();
    expect(container.textContent).not.toMatch(/checked ·/);
    expect(screen.queryByText(/have not been checked yet/)).toBeNull();
  });

  it("says when the series were never checked", () => {
    draw({ units: {}, lastRun: null });
    expect(screen.getByText("Your series have not been checked yet.")).toBeTruthy();
  });
});
