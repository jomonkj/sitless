import { describe, expect, it } from "vitest";
import {
  type DayRecord,
  chartData,
  formatHours,
  painTrend,
  summarize,
  weekdayLabel,
} from "./history";

function day(date: string, over: Partial<DayRecord> = {}): DayRecord {
  return { date, sittingSecs: 0, breaksTaken: 0, breaksSkipped: 0, pain: null, ...over };
}

const H = 3600;

describe("formatHours", () => {
  it("shows seconds as hours with one decimal", () => {
    expect(formatHours(0)).toBe("0.0");
    expect(formatHours(9.5 * H)).toBe("9.5");
    expect(formatHours(12 * H + 179)).toBe("12.0");
    expect(formatHours(12 * H + 181)).toBe("12.1");
  });
});

describe("weekdayLabel", () => {
  it("names the local weekday of a YYYY-MM-DD date", () => {
    expect(weekdayLabel("2026-12-07")).toBe("Mon");
    expect(weekdayLabel("2026-12-13")).toBe("Sun");
    expect(weekdayLabel("2024-02-29")).toBe("Thu");
  });
});

describe("summarize", () => {
  it("averages sitting and pain over the days that have them", () => {
    const tiles = summarize([
      day("2026-12-06"),
      day("2026-12-07", { sittingSecs: 10 * H, breaksTaken: 3, breaksSkipped: 1, pain: 6 }),
      day("2026-12-08", { sittingSecs: 13 * H, breaksTaken: 6, breaksSkipped: 0 }),
    ]);
    expect(tiles.map((t) => [t.label, t.value, t.sub])).toEqual([
      ["Average sitting", "11.5 h", "per day"],
      ["Breaks taken", "90%", "9 of 10"],
      ["Average pain", "6.0", "out of 10"],
      ["Pain trend", "—", "needs 2 or more scores"],
    ]);
  });

  it("shows a dash, not zero or NaN, when there is no data yet", () => {
    const tiles = summarize([day("2026-12-08"), day("2026-12-09")]);
    expect(tiles.map((t) => [t.value, t.sub])).toEqual([
      ["—", "no sitting time yet"],
      ["—", "no breaks yet"],
      ["—", "no scores yet"],
      ["—", "needs 2 or more scores"],
    ]);
  });

  it("rounds the break percentage", () => {
    const tiles = summarize([day("2026-12-08", { breaksTaken: 2, breaksSkipped: 1 })]);
    expect(tiles[1].value).toBe("67%");
  });
});

describe("painTrend", () => {
  it("compares the first and last third of the scored days", () => {
    // Scores 8, 7, 6, 5, 4, 3: first third avg 7.5, last third avg 3.5.
    const days = [8, 7, 6, 5, 4, 3].map((p, i) => day(`2026-12-0${i + 1}`, { pain: p }));
    expect(painTrend(days)).toEqual({ value: "↓ 4.0", label: "Pain down 4.0 points" });
  });

  it("skips days with no score", () => {
    const days = [day("2026-12-01", { pain: 2 }), day("2026-12-02"), day("2026-12-03", { pain: 5 })];
    expect(painTrend(days)).toEqual({ value: "↑ 3.0", label: "Pain up 3.0 points" });
  });

  it("calls an unchanged score flat", () => {
    const days = [day("2026-12-01", { pain: 4 }), day("2026-12-02", { pain: 4 })];
    expect(painTrend(days)).toEqual({ value: "→ 0.0", label: "Pain unchanged" });
  });

  it("needs two scores", () => {
    expect(painTrend([day("2026-12-01", { pain: 4 })])).toBeNull();
  });
});

describe("chartData", () => {
  const week = [
    day("2026-12-02", { sittingSecs: 9.5 * H, pain: 5 }),
    day("2026-12-03"),
    day("2026-12-04", { sittingSecs: 14 * H, pain: 0 }),
    day("2026-12-05"),
    day("2026-12-06"),
    day("2026-12-07"),
    day("2026-12-08", { sittingSecs: 12 * H }),
  ];

  it("puts the 12 h goal line on the same scale as the bars", () => {
    const c = chartData(week);
    expect(c.scaleMaxHours).toBe(19);
    expect(c.goalPercent).toBeCloseTo((12 / 19) * 100);
    expect(c.bars[0].sitPercent).toBeCloseTo((9.5 / 19) * 100);
  });

  it("marks only days above the goal", () => {
    expect(chartData(week).bars.map((b) => b.overGoal)).toEqual([
      false, false, true, false, false, false, false,
    ]);
  });

  it("labels 7 days by weekday and shows values", () => {
    const c = chartData(week);
    expect(c.showValues).toBe(true);
    expect(c.bars.map((b) => b.label)).toEqual(["Wed", "Thu", "Fri", "Sat", "Sun", "Mon", "Tue"]);
    expect(c.bars[0]).toMatchObject({ sitLabel: "9.5", painLabel: "5", painPercent: 50 });
  });

  it("keeps a missing pain score apart from a score of 0", () => {
    const c = chartData(week);
    expect(c.bars[1]).toMatchObject({ painLabel: "–", painPercent: 0, hasPain: false });
    expect(c.bars[2]).toMatchObject({ painLabel: "0", painPercent: 0, hasPain: true });
    expect(c.bars[1].ariaLabel).toBe("Thu 3 Dec: 0.0 h sitting, no pain score");
    expect(c.bars[2].ariaLabel).toBe("Fri 4 Dec: 14.0 h sitting, pain 0 of 10");
  });

  it("labels 30 days by day of month, every 5th day and the last", () => {
    const month = Array.from({ length: 30 }, (_, i) => {
      const d = new Date(2026, 10, 9 + i);
      const iso = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
      return day(iso);
    });
    const c = chartData(month);
    expect(c.showValues).toBe(false);
    const shown = c.bars.map((b) => b.label).filter((l) => l !== "");
    expect(shown).toEqual(["9", "14", "19", "24", "29", "4", "8"]);
  });

  it("grows the scale for a day over 19 hours", () => {
    expect(chartData([day("2026-12-08", { sittingSecs: 20.2 * H })]).scaleMaxHours).toBe(21);
  });
});
