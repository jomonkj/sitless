import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  BREAK_TIME,
  IDLE_TIME,
  type Limits,
  SITTING_TIME,
  type Settings,
  type SettingsView,
  describeError,
  stepValue,
  useSettings,
} from "./settings";

type Tab = "breaks" | "general" | "data";

const TABS: [Tab, string][] = [
  ["breaks", "Breaks"],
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
}) {
  const { id, label, help, value, limits, onChange } = props;
  const lower = label.toLowerCase();
  return (
    <div className="row">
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
        <output className="num" aria-live="polite" aria-label={`${label}: ${value} minutes`}>
          {value} min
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
  const set = (key: keyof Settings["breaks"]) => (v: number) =>
    update({ ...s, breaks: { ...s.breaks, [key]: v } });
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
        label="Start at login"
        help="Open Sitless when you sign in to this computer."
        on={s.general.start_at_login}
        onChange={(on) => update({ ...s, general: { ...s.general, start_at_login: on } })}
      />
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
