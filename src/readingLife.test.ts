// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from "vitest";
import { Reading, dayText, daysWith, kindly, periodOf, timeText, type Stretch } from "./readingLife";

const MINUTE = 60_000;

/** A book of 300 pages read from its page 30, and what is noted of it. */
function book() {
  const noted: Stretch[] = [];
  const reading = new Reading((stretch) => noted.push(stretch));
  return { noted, reading, at: (page: number) => page / 300 };
}

describe("the time and the pages read", () => {
  it("are those between the pages turned, while the book is shown", () => {
    const { noted, reading, at } = book();
    reading.shown(at(30), 300, 0);
    reading.moved(at(31), 300, MINUTE);
    reading.moved(at(32), 300, 2 * MINUTE);
    reading.hidden(2.5 * MINUTE);
    expect(noted).toEqual([{ from: at(30), to: at(32), seconds: 150, pages: 2 }]);
  });

  it("are nothing for a book opened and left, or leafed through for less than twenty seconds", () => {
    const { noted, reading, at } = book();
    reading.shown(at(30), 300, 0);
    reading.hidden(5 * MINUTE);
    reading.shown(at(30), 300, 6 * MINUTE);
    reading.moved(at(31), 300, 6 * MINUTE + 9_000);
    reading.hidden(6 * MINUTE + 18_000);
    expect(noted).toEqual([]);
  });

  it("stop two minutes after the last page turned", () => {
    const { noted, reading, at } = book();
    reading.shown(at(30), 300, 0);
    reading.moved(at(31), 300, MINUTE);
    // the evening goes by, the book open
    reading.rested(3 * MINUTE);
    expect(noted).toEqual([{ from: at(30), to: at(31), seconds: 180, pages: 1 }]);
    reading.moved(at(32), 300, 90 * MINUTE);
    reading.moved(at(33), 300, 91 * MINUTE);
    reading.hidden(91 * MINUTE);
    expect(noted).toHaveLength(2);
    expect(noted[1]).toEqual({ from: at(31), to: at(33), seconds: 60, pages: 2 });
  });

  it("count no page gone over by a jump", () => {
    const { noted, reading, at } = book();
    reading.shown(at(30), 300, 0);
    reading.moved(at(31), 300, MINUTE);
    reading.moved(at(200), 300, 2 * MINUTE);
    reading.moved(at(201), 300, 3 * MINUTE);
    reading.hidden(3 * MINUTE);
    expect(noted.map(({ pages, seconds }) => [pages, seconds])).toEqual([
      [1, 120],
      [1, 60],
    ]);
  });

  it("count a page read again as time, not as pages", () => {
    const { noted, reading, at } = book();
    reading.shown(at(30), 300, 0);
    reading.moved(at(31), 300, MINUTE);
    reading.moved(at(30), 300, 2 * MINUTE);
    reading.moved(at(31), 300, 3 * MINUTE);
    reading.hidden(3 * MINUTE);
    expect(noted).toEqual([{ from: at(30), to: at(31), seconds: 180, pages: 1 }]);
  });

  it("are noted every ten minutes, nothing lost between two pieces", () => {
    const { noted, reading, at } = book();
    reading.shown(at(0), 300, 0);
    for (let n = 1; n <= 25; n++) reading.moved(at(n), 300, n * MINUTE);
    reading.hidden(25 * MINUTE);
    expect(noted.map((s) => s.seconds)).toEqual([600, 600, 300]);
    expect(noted.reduce((sum, s) => sum + s.pages, 0)).toBe(25);
  });
});

describe("the days a book was finished", () => {
  it("the day noted by itself gives way to the one said, and the others stay", () => {
    expect(daysWith(["2024-05-01", "2026-12-29"], "2026-12-29", "2026-12-20")).toEqual(["2024-05-01", "2026-12-20"]);
    expect(daysWith(["2024-05-01", "2026-12-29"], "2026-12-29", null)).toEqual(["2024-05-01"]);
    expect(daysWith(["2024-05-01"], null, "2023-01-02")).toEqual(["2023-01-02", "2024-05-01"]);
    expect(daysWith(["2024-05-01"], null, "2024-05-01")).toEqual(["2024-05-01"]);
  });
  it("are said as the day they are, wherever the computer is", () => {
    expect(dayText("2026-03-01", "en")).toBe("March 1, 2026");
    expect(dayText("some day", "en")).toBe("some day");
  });
});

it("a time is said in hours and minutes", () => {
  expect(timeText(12_000, "en")).toBe("3 hr 20 min");
  expect(timeText(7_200, "en")).toBe("2 hr");
  expect(timeText(0, "en")).toBe("0 min");
});

describe("a goal met", () => {
  beforeEach(() => localStorage.clear());
  it("is counted from the first of January, or from Monday", () => {
    expect(periodOf("Books", new Date(2026, 11, 29))).toBe("2026");
    expect(periodOf("Pages", new Date(2026, 11, 28))).toBe("2026-12-28");
    expect(periodOf("Minutes", new Date(2027, 0, 3))).toBe("2026-12-28");
  });
  it("is said once: not again in a window opened later in the same week, and again the week after", () => {
    const day = new Date(2026, 11, 29);
    expect(kindly("Pages", 150, day)).toBe(true);
    // (the page drawn again keeps its sentence)
    expect(kindly("Pages", 150, day)).toBe(true);
    // said by a window closed since
    localStorage.setItem("armarius.goals.said", JSON.stringify(["Pages:2026-12-28:99"]));
    expect(kindly("Pages", 99, day)).toBe(false);
    expect(kindly("Pages", 99, new Date(2027, 0, 4))).toBe(true);
  });
});
