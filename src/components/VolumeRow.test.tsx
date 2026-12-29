// @vitest-environment jsdom
// The link of a missing volume names the source it leads to: that of the list followed, or the
// second source that added the volume the list lacks.
import "../testing/window";
import { expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import "../i18n";
import { VolumeRow } from "./VolumeRow";
import type { UnitResult, Volume } from "../types";

const volume = (title: string, addedBy?: string): Volume => ({
  position: 4,
  title,
  date: null,
  year: 2007,
  url: "https://example.org/a-book",
  status: "missing",
  ownedBookId: null,
  firstSeen: 1,
  extra: false,
  publisher: null,
  isbn: null,
  addedBy,
});

const unit: UnitResult = {
  key: "s:Lanterns",
  series: "Lanterns",
  cycle: null,
  status: "ok",
  source: "hardcover",
  sourceName: "Lanterns",
  sourceUrl: null,
  error: null,
  checkedAt: 1,
  firstCheckedAt: 1,
  byCycle: false,
  volumes: [],
};

it("names the source each volume comes from", () => {
  render(
    <ul>
      <VolumeRow unit={unit} volume={volume("The Fourth Lantern")} />
      <VolumeRow unit={unit} volume={volume("The Fifth Lantern", "isfdb")} />
    </ul>,
  );
  expect(screen.getAllByRole("button", { name: /Hardcover/ })).toHaveLength(1);
  expect(screen.getAllByRole("button", { name: /ISFDB/ })).toHaveLength(1);
});
