/** Chart data and formatting for the History window. Pure functions. */

/** One local day from `data.json`, as sent by `get_history`. */
export interface DayRecord {
  /** Local date, `YYYY-MM-DD`. */
  date: string;
  sittingSecs: number;
  breaksTaken: number;
  breaksSkipped: number;
  /** 0..10, or null when there is no score for the day. */
  pain: number | null;
}

export interface Tile {
  label: string;
  value: string;
  sub: string;
  /** Spoken text when the value alone is unclear (arrows). */
  ariaValue?: string;
}

export interface Bar {
  date: string;
  /** Axis label; empty for unlabelled days in the 30-day view. */
  label: string;
  sitLabel: string;
  sitPercent: number;
  overGoal: boolean;
  hasPain: boolean;
  painLabel: string;
  painPercent: number;
  ariaLabel: string;
}

export interface Chart {
  scaleMaxHours: number;
  goalPercent: number;
  /** Numbers above bars only fit in the 7-day view. */
  showValues: boolean;
  bars: Bar[];
}

export const SITTING_GOAL_HOURS = 12;
const MIN_SCALE_HOURS = 19;
const MAX_PAIN = 10;
const DASH = "—";
const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function parseDate(date: string): Date {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(y, m - 1, d);
}

function hours(secs: number): number {
  return secs / 3600;
}

function mean(values: number[]): number {
  return values.reduce((a, v) => a + v, 0) / values.length;
}

/** Seconds as hours with one decimal: `9.5`. */
export function formatHours(secs: number): string {
  return hours(secs).toFixed(1);
}

/** `Mon` for a `YYYY-MM-DD` date. */
export function weekdayLabel(date: string): string {
  return WEEKDAYS[parseDate(date).getDay()];
}

function longLabel(date: string): string {
  const d = parseDate(date);
  return `${WEEKDAYS[d.getDay()]} ${d.getDate()} ${MONTHS[d.getMonth()]}`;
}

/**
 * Average of the first third of the scored days against the last third.
 * Null with fewer than two scores.
 */
export function painTrend(days: DayRecord[]): { value: string; label: string } | null {
  const scores = days.flatMap((d) => (d.pain === null ? [] : [d.pain]));
  if (scores.length < 2) return null;
  const third = Math.ceil(scores.length / 3);
  const change = mean(scores.slice(-third)) - mean(scores.slice(0, third));
  const size = Math.abs(change).toFixed(1);
  if (size === "0.0") return { value: `→ ${size}`, label: "Pain unchanged" };
  return change < 0
    ? { value: `↓ ${size}`, label: `Pain down ${size} points` }
    : { value: `↑ ${size}`, label: `Pain up ${size} points` };
}

/** The four tiles above the charts. Days with no data are left out of averages. */
export function summarize(days: DayRecord[]): Tile[] {
  const sat = days.filter((d) => d.sittingSecs > 0).map((d) => d.sittingSecs);
  const taken = days.reduce((a, d) => a + d.breaksTaken, 0);
  const all = taken + days.reduce((a, d) => a + d.breaksSkipped, 0);
  const scores = days.flatMap((d) => (d.pain === null ? [] : [d.pain]));
  const trend = painTrend(days);
  return [
    sat.length
      ? { label: "Average sitting", value: `${formatHours(mean(sat))} h`, sub: "per day" }
      : { label: "Average sitting", value: DASH, sub: "no sitting time yet" },
    all
      ? { label: "Breaks taken", value: `${Math.round((100 * taken) / all)}%`, sub: `${taken} of ${all}` }
      : { label: "Breaks taken", value: DASH, sub: "no breaks yet" },
    scores.length
      ? { label: "Average pain", value: mean(scores).toFixed(1), sub: "out of 10" }
      : { label: "Average pain", value: DASH, sub: "no scores yet" },
    trend
      ? { label: "Pain trend", value: trend.value, sub: "first vs last part of range", ariaValue: trend.label }
      : { label: "Pain trend", value: DASH, sub: "needs 2 or more scores" },
  ];
}

/** Bars for both charts, oldest day first. */
export function chartData(days: DayRecord[]): Chart {
  const week = days.length <= 7;
  const most = Math.max(0, ...days.map((d) => hours(d.sittingSecs)));
  const scaleMaxHours = Math.max(MIN_SCALE_HOURS, Math.ceil(most));
  const bars = days.map((d, i): Bar => {
    const sit = formatHours(d.sittingSecs);
    const hasPain = d.pain !== null;
    const label = week
      ? weekdayLabel(d.date)
      : i % 5 === 0 || i === days.length - 1
        ? String(parseDate(d.date).getDate())
        : "";
    return {
      date: d.date,
      label,
      sitLabel: sit,
      sitPercent: (hours(d.sittingSecs) / scaleMaxHours) * 100,
      overGoal: hours(d.sittingSecs) > SITTING_GOAL_HOURS,
      hasPain,
      painLabel: hasPain ? String(d.pain) : "–",
      painPercent: hasPain ? ((d.pain as number) / MAX_PAIN) * 100 : 0,
      ariaLabel: `${longLabel(d.date)}: ${sit} h sitting, ${hasPain ? `pain ${d.pain} of 10` : "no pain score"}`,
    };
  });
  return {
    scaleMaxHours,
    goalPercent: (SITTING_GOAL_HOURS / scaleMaxHours) * 100,
    showValues: week,
    bars,
  };
}
