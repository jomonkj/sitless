import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  BREAK_TIME,
  DAY_LABELS,
  IDLE_TIME,
  LONG_BREAK_AFTER,
  LONG_BREAK_TIME,
  type Limits,
  SITTING_TIME,
  type Settings,
  type SettingsView,
  describeError,
  endTimeLimits,
  formatTime,
  startTimeLimits,
  stepValue,
  useSettings,
} from "./settings";

type Tab = "breaks" | "active-hours" | "general" | "data";

const TABS: [Tab, string][] = [
  ["breaks", "Breaks"],
  ["active-hours", "Active hours"],
  ["general", "General"],
  ["data", "Data and config"],
];

function Stepper(props: {
  id: string;
  label: string;
  help: string;
  value: number;
  limits: Limits;
  onChange: (v: number) => void;
  /** Shown in the box; minutes by default. */
  format?: (v: number) => string;
  /** Read by screen readers; minutes by default. */
  spoken?: (v: number) => string;
  /** Indented under the switch it belongs to. */
  sub?: boolean;
}) {
  const { id, label, help, value, limits, onChange, sub } = props;
  const format = props.format ?? ((v: number) => `${v} min`);
  const spoken = props.spoken ?? ((v: number) => `${v} minutes`);
  const lower = label.toLowerCase();
  return (
    <div className={sub ? "row sub" : "row"}>
      <div className="row-text">
        <div className="row-label" id={`${id}-label`}>
          {label}
        </div>
        <div className="row-help" id={`${id}-help`}>
          {help}
        </div>
      </div>
      <div
        className="stepper"
        role="group"
        aria-labelledby={`${id}-label`}
        aria-describedby={`${id}-help`}
      >
        <button
          type="button"
          aria-label={`Decrease ${lower}`}
          disabled={value <= limits.min}
          onClick={() => onChange(stepValue(value, limits, -1))}
        >
          −
        </button>
        <output className="num" aria-live="polite" aria-label={`${label}: ${spoken(value)}`}>
          {format(value)}
        </output>
        <button
          type="button"
          aria-label={`Increase ${lower}`}
          disabled={value >= limits.max}
          onClick={() => onChange(stepValue(value, limits, 1))}
        >
          +
        </button>
      </div>
    </div>
  );
}

function Switch(props: { label: string; help: string; on: boolean; onChange: (on: boolean) => void }) {
  const { label, help, on, onChange } = props;
  return (
    <div className="row">
      <div className="row-text">
        <div className="row-label">{label}</div>
        <div className="row-help">{help}</div>
      </div>
      <button
        type="button"
        role="switch"
        className="switch"
        aria-checked={on}
        aria-label={label}
        onClick={() => onChange(!on)}
      >
        <span className="knob" />
      </button>
    </div>
  );
}

function BreaksSection({ s, update }: { s: Settings; update: (s: Settings) => void }) {
  const set = (key: keyof Settings["breaks"]) => (v: number | boolean) =>
    update({ ...s, breaks: { ...s.breaks, [key]: v } });
  const breaks = (v: number) => `${v} breaks`;
  return (
    <>
      <Stepper
        id="sitting-time"
        label="Sitting time"
        help="How long you sit before a break."
        value={s.breaks.sitting_time}
        limits={SITTING_TIME}
        onChange={set("sitting_time")}
      />
      <Stepper
        id="break-time"
        label="Break time"
        help="How long each short break lasts."
        value={s.breaks.break_time}
        limits={BREAK_TIME}
        onChange={set("break_time")}
      />
      <Stepper
        id="idle-time"
        label="Idle time"
        help="Away this long? It counts as a break."
        value={s.breaks.idle_time}
        limits={IDLE_TIME}
        onChange={set("idle_time")}
      />
      <Switch
        label="Long breaks"
        help="A longer walking break after some short breaks."
        on={s.breaks.long_breaks}
        onChange={set("long_breaks")}
      />
      {s.breaks.long_breaks && (
        <>
          <Stepper
            id="long-break-after"
            label="Long break after"
            help="Number of short breaks before a long one."
            value={s.breaks.long_break_after}
            limits={LONG_BREAK_AFTER}
            onChange={set("long_break_after")}
            format={breaks}
            spoken={breaks}
            sub
          />
          <Stepper
            id="long-break-time"
            label="Long break time"
            help="How long each long break lasts."
            value={s.breaks.long_break_time}
            limits={LONG_BREAK_TIME}
            onChange={set("long_break_time")}
            sub
          />
        </>
      )}
    </>
  );
}

function ActiveHoursSection({ s, update }: { s: Settings; update: (s: Settings) => void }) {
  const a = s.active_hours;
  const set = (patch: Partial<Settings["active_hours"]>) =>
    update({ ...s, active_hours: { ...a, ...patch } });
  const toggleDay = (i: number) =>
    set({ active_days: a.active_days.map((on, j) => (j === i ? !on : on)) });
  return (
    <>
      <Stepper
        id="start-time"
        label="Start time"
        help="Reminders start at this time."
        value={a.start_time}
        limits={startTimeLimits(a.end_time)}
        onChange={(v) => set({ start_time: v })}
        format={formatTime}
        spoken={formatTime}
      />
      <Stepper
        id="end-time"
        label="End time"
        help="Reminders stop at this time."
        value={a.end_time}
        limits={endTimeLimits(a.start_time)}
        onChange={(v) => set({ end_time: v })}
        format={formatTime}
        spoken={formatTime}
      />
      <div className="block days" role="group" aria-labelledby="active-days-label" aria-describedby="active-days-help">
        <div className="row-label" id="active-days-label">
          Active days
        </div>
        <div className="day-chips">
          {DAY_LABELS.map((day, i) => (
            <button
              key={day}
              type="button"
              className="day-chip"
              aria-pressed={a.active_days[i]}
              onClick={() => toggleDay(i)}
            >
              {day}
            </button>
          ))}
        </div>
        <div className="row-help" id="active-days-help">
          Outside active hours and days, Sitless stays quiet.
        </div>
      </div>
    </>
  );
}

function GeneralSection({ s, update }: { s: Settings; update: (s: Settings) => void }) {
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion().then(setVersion, () => {});
  }, []);
  return (
    <>
      <Switch
        label="Check for updates"
        help="Sitless asks before it installs a new version."
        on={s.general.check_for_updates}
        onChange={(on) => update({ ...s, general: { ...s.general, check_for_updates: on } })}
      />
      <p className="footnote">Sitless {version} · MIT license · Open source on GitHub</p>
    </>
  );
}

function DataSection({
  view,
  onImported,
  toast,
}: {
  view: SettingsView;
  onImported: (v: SettingsView) => void;
  toast: (msg: string) => void;
}) {
  const exportCfg = async () => {
    try {
      const path = await invoke<string | null>("export_settings");
      if (path) toast(`Saved ${path}.`);
    } catch (e) {
      toast(String(e));
    }
  };
  const importCfg = async () => {
    try {
      const v = await invoke<SettingsView | null>("import_settings");
      if (v) {
        onImported(v);
        toast("Settings imported.");
      }
    } catch (e) {
      toast(String(e));
    }
  };
  return (
    <>
      <div className="note">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
          <rect x="5" y="11" width="14" height="9" rx="2" />
          <path d="M8 11V8a4 4 0 0 1 8 0v3" />
        </svg>
        <div>All your data stays on this computer. Sitless has no account, no cloud and no analytics.</div>
      </div>
      <div className="block">
        <div className="row-label">Config file</div>
        <div className="row-help">Every setting here is also in this file. Edit it by hand and Sitless reloads it.</div>
        <code className="path">{view.path}</code>
        <div className="buttons">
          <button type="button" className="secondary" onClick={exportCfg}>
            Export settings
          </button>
          <button type="button" className="secondary" onClick={importCfg}>
            Import settings
          </button>
        </div>
      </div>
    </>
  );
}

export default function SettingsWindow() {
  const { view, setView, save } = useSettings();
  const [tab, setTab] = useState<Tab>("breaks");
  const [message, setMessage] = useState("");
  const timer = useRef<number | undefined>(undefined);

  const toast = (msg: string) => {
    window.clearTimeout(timer.current);
    setMessage(msg);
    timer.current = window.setTimeout(() => setMessage(""), 4000);
  };
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const update = async (s: Settings) => {
    const err = await save(s);
    if (err) toast(err);
  };

  return (
    <div className="settings">
      <header className="settings-head">
        <h1>Settings</h1>
        <button
          type="button"
          className="icon"
          aria-label="Close settings"
          onClick={() => getCurrentWindow().close()}
        >
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
            <line x1="6" y1="6" x2="18" y2="18" />
            <line x1="18" y1="6" x2="6" y2="18" />
          </svg>
        </button>
      </header>
      <div className="settings-body">
        <nav aria-label="Settings sections">
          {TABS.map(([id, label]) => (
            <button
              key={id}
              type="button"
              aria-current={tab === id ? "page" : undefined}
              onClick={() => setTab(id)}
            >
              {label}
            </button>
          ))}
        </nav>
        <main className="settings-content">
          {view?.error && (
            <div className="config-error" role="alert">
              <div className="row-label">config.toml was not loaded</div>
              <div>{describeError(view.error)}</div>
              <div className="row-help">Sitless keeps the last good settings until the file is fixed.</div>
            </div>
          )}
          {view && tab === "breaks" && <BreaksSection s={view.settings} update={update} />}
          {view && tab === "active-hours" && <ActiveHoursSection s={view.settings} update={update} />}
          {view && tab === "general" && <GeneralSection s={view.settings} update={update} />}
          {view && tab === "data" && <DataSection view={view} onImported={setView} toast={toast} />}
        </main>
      </div>
      <div className="toast" role="status" aria-live="polite">
        {message && <span>{message}</span>}
      </div>
    </div>
  );
}
