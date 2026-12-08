import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCloseOnEscape } from "./closeOnEscape";
import { type DayRecord, SITTING_GOAL_HOURS, chartData, summarize } from "./history";

type Range = 7 | 30;

const SIT_CHART_PX = 170;
const PAIN_CHART_PX = 70;

/** Stored days from Rust; reloads when history changes or the window gets focus. */
function useHistory(range: Range): { days: DayRecord[] | null; error: string | null } {
  const [days, setDays] = useState<DayRecord[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    invoke<DayRecord[]>("get_history", { days: range })
      .then((d) => {
        setDays(d);
        setError(null);
      })
      .catch((e) => setError(String(e)));
  }, [range]);
  useEffect(() => {
    load();
    const unlisten = listen("history-changed", load);
    window.addEventListener("focus", load);
    return () => {
      unlisten.then((f) => f());
      window.removeEventListener("focus", load);
    };
  }, [load]);
  return { days, error };
}

function RangeSwitch({ range, onChange }: { range: Range; onChange: (r: Range) => void }) {
  return (
    <div className="segmented" role="group" aria-label="Range">
      {([7, 30] as const).map((r) => (
        <button key={r} type="button" aria-pressed={range === r} onClick={() => onChange(r)}>
          {r} days
        </button>
      ))}
    </div>
  );
}

function Charts({ days }: { days: DayRecord[] }) {
  const chart = chartData(days);
  const gap = chart.showValues ? "28px" : "6px";
  return (
    <>
      <section aria-labelledby="sit-title">
        <div className="chart-head">
          <h2 id="sit-title">Sitting time per day</h2>
          <span className="muted-small">Hours · goal: fewer than {SITTING_GOAL_HOURS}</span>
        </div>
        <ul className="bars" style={{ height: SIT_CHART_PX, gap }}>
          <li className="goal-line" aria-hidden="true" style={{ bottom: `${chart.goalPercent}%` }}>
            <span>{SITTING_GOAL_HOURS} h</span>
          </li>
          {chart.bars.map((b) => (
            <li key={b.date} className="bar-col" aria-label={b.ariaLabel}>
              {chart.showValues && (
                <span className="bar-value num" aria-hidden="true">
                  {b.sitLabel}
                </span>
              )}
              <div
                className={b.overGoal ? "bar bar-sit over" : "bar bar-sit"}
                style={{ height: Math.round((b.sitPercent / 100) * SIT_CHART_PX) }}
              />
            </li>
          ))}
        </ul>
        <div className="bar-labels" style={{ gap }} aria-hidden="true">
          {chart.bars.map((b) => (
            <span key={b.date}>{b.label}</span>
          ))}
        </div>
      </section>
      <section aria-labelledby="pain-title">
        <div className="chart-head">
          <h2 id="pain-title">Back pain score</h2>
          <span className="muted-small">0 = no pain · 10 = worst pain</span>
        </div>
        <ul className="bars" style={{ height: PAIN_CHART_PX + 20, gap }} aria-hidden="true">
          {chart.bars.map((b) => (
            <li key={b.date} className="bar-col">
              {chart.showValues && <span className="bar-value num">{b.painLabel}</span>}
              {b.hasPain && (
                <div className="bar bar-pain" style={{ height: Math.max(2, Math.round((b.painPercent / 100) * PAIN_CHART_PX)) }} />
              )}
            </li>
          ))}
        </ul>
        <div className="bar-labels" style={{ gap }} aria-hidden="true">
          {chart.bars.map((b) => (
            <span key={b.date}>{b.label}</span>
          ))}
        </div>
      </section>
    </>
  );
}

export default function HistoryWindow() {
  const [range, setRange] = useState<Range>(7);
  const { days, error } = useHistory(range);
  useCloseOnEscape();
  const empty = days?.every((d) => d.sittingSecs === 0 && d.breaksTaken + d.breaksSkipped === 0 && d.pain === null);
  return (
    <main className="sheet history">
      <header className="history-head">
        <h1>History</h1>
        <RangeSwitch range={range} onChange={setRange} />
      </header>
      <div className="history-body">
        {error && (
          <p role="alert" className="pain-error">
            Could not load history: {error}
          </p>
        )}
        {days && (
          <>
            {empty && (
              <p className="note">
                Nothing recorded in the last {range} days yet. Sitless counts sitting time and breaks while it runs, and
                asks about your back after the first break of each day.
              </p>
            )}
            <ul className="tiles" aria-label={`Summary for the last ${range} days`}>
              {summarize(days).map((t) => (
                <li key={t.label} className="tile">
                  <div className="muted-small">{t.label}</div>
                  <div className="tile-value num" aria-label={t.ariaValue}>
                    {t.value}
                  </div>
                  <div className="muted-small">{t.sub}</div>
                </li>
              ))}
            </ul>
            <Charts days={days} />
          </>
        )}
      </div>
    </main>
  );
}
