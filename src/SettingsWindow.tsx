import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCloseOnEscape } from "./closeOnEscape";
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
  type ShortcutErrors,
  type Theme,
  VOLUME,
  addApp,
  describeError,
  endTimeLimits,
  formatShortcut,
  formatTime,
  isMac,
  startTimeLimits,
  removeApp,
  shortcutFromKey,
  stepValue,
  useSettings,
} from "./settings";
import {
  type Exercise,
  type ExerciseDraft,
  MAX_EXERCISE_NAME,
  MAX_EXERCISE_TEXT,
  MAX_STEPS,
  countLine,
  saveExercise,
  toggleExercise,
} from "./exercises";

type Tab =
  | "breaks"
  | "active-hours"
  | "exercises"
  | "meetings"
  | "sound"
  | "general"
  | "data";

const TABS: [Tab, string][] = [
  ["breaks", "Breaks"],
  ["active-hours", "Active hours"],
  ["exercises", "Exercises"],
  ["meetings", "Meetings"],
  ["sound", "Sound and keys"],
  ["general", "General"],
  ["data", "Data and config"],
];

const THEMES: [Theme, string][] = [
  ["system", "System"],
  ["light", "Light"],
  ["dark", "Dark"],
];

type ShortcutKey = "take_break_shortcut" | "pause_shortcut";

const SHORTCUTS: [ShortcutKey, keyof ShortcutErrors, string][] = [
  ["take_break_shortcut", "take_break", "Take a break now"],
  ["pause_shortcut", "pause", "Pause for 1 hour"],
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
        label="Warn before a break"
        help="A notice 1 minute before each break, with Start now and OK."
        on={s.breaks.warn_before_break}
        onChange={set("warn_before_break")}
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

type Field = "name" | "why" | "steps";

/** Edit form for one exercise; adding your own uses it too. */
function ExerciseForm(props: {
  start: ExerciseDraft;
  adding: boolean;
  onSave: (draft: ExerciseDraft) => { error: string; field: Field } | null;
  onCancel: () => void;
}) {
  const { start, adding, onSave, onCancel } = props;
  const [draft, setDraft] = useState<ExerciseDraft>(() => ({
    ...start,
    steps: start.steps.length > 0 ? start.steps : [""],
  }));
  const [problem, setProblem] = useState<{ error: string; field: Field } | null>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const id = adding ? "new-exercise" : "edit-exercise";

  useEffect(() => nameInput.current?.focus(), []);

  const set = (patch: Partial<ExerciseDraft>) => {
    setDraft((d) => ({ ...d, ...patch }));
    setProblem(null);
  };
  const setStep = (i: number, text: string) =>
    set({ steps: draft.steps.map((s, j) => (j === i ? text : s)) });
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    setProblem(onSave(draft));
  };
  const errorFor = (field: Field) =>
    problem?.field === field ? (
      <div id={`${id}-${field}-error`} className="field-error" role="alert">
        {problem.error}
      </div>
    ) : null;
  const describedBy = (field: Field) => (problem?.field === field ? `${id}-${field}-error` : undefined);

  return (
    <form
      className="exercise-form"
      aria-label={adding ? "Add your own exercise" : `Edit ${start.name}`}
      onSubmit={submit}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onCancel();
        }
      }}
    >
      <label className="field">
        <span className="row-label">Name</span>
        <input
          ref={nameInput}
          value={draft.name}
          maxLength={MAX_EXERCISE_NAME * 2}
          autoComplete="off"
          aria-invalid={problem?.field === "name"}
          aria-describedby={describedBy("name")}
          onChange={(e) => set({ name: e.target.value })}
        />
      </label>
      {errorFor("name")}
      <label className="field">
        <span className="row-label">Why it helps</span>
        <span className="row-help">One short sentence, shown under the name.</span>
        <input
          value={draft.why}
          maxLength={MAX_EXERCISE_TEXT * 2}
          autoComplete="off"
          aria-invalid={problem?.field === "why"}
          aria-describedby={describedBy("why")}
          onChange={(e) => set({ why: e.target.value })}
        />
      </label>
      {errorFor("why")}
      <fieldset className="field" aria-describedby={describedBy("steps")}>
        <legend className="row-label">Steps</legend>
        <span className="row-help">Up to {MAX_STEPS}, in order.</span>
        <ol className="steps">
          {draft.steps.map((step, i) => (
            <li key={i}>
              <span className="step-num num" aria-hidden="true">
                {i + 1}.
              </span>
              <input
                value={step}
                maxLength={MAX_EXERCISE_TEXT * 2}
                autoComplete="off"
                aria-label={`Step ${i + 1}`}
                aria-invalid={problem?.field === "steps"}
                onChange={(e) => setStep(i, e.target.value)}
              />
              {draft.steps.length > 1 && (
                <button
                  type="button"
                  className="remove-step"
                  aria-label={`Remove step ${i + 1}`}
                  onClick={() => set({ steps: draft.steps.filter((_, j) => j !== i) })}
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" aria-hidden="true">
                    <line x1="6" y1="6" x2="18" y2="18" />
                    <line x1="18" y1="6" x2="6" y2="18" />
                  </svg>
                </button>
              )}
            </li>
          ))}
        </ol>
        {draft.steps.length < MAX_STEPS && (
          <button
            type="button"
            className="chip-add"
            onClick={(e) => {
              const form = e.currentTarget.form;
              set({ steps: [...draft.steps, ""] });
              window.setTimeout(() => {
                const inputs = form?.querySelectorAll<HTMLInputElement>(".steps input");
                inputs?.[inputs.length - 1]?.focus();
              }, 0);
            }}
          >
            + Add step
          </button>
        )}
      </fieldset>
      {errorFor("steps")}
      <div className="buttons">
        <button type="submit" className="primary-small">
          {adding ? "Add exercise" : "Save"}
        </button>
        <button type="button" className="secondary" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}

const BLANK: ExerciseDraft = { name: "", why: "", steps: [] };

function ExercisesSection(props: {
  s: Settings;
  update: (s: Settings) => void;
  toast: (msg: string) => void;
}) {
  const { s, update, toast } = props;
  const list = s.exercises.list;
  /** The exercise being edited: its index, "new", or none. */
  const [editing, setEditing] = useState<number | "new" | null>(null);
  const section = useRef<HTMLDivElement>(null);
  const setList = (next: Exercise[]) => update({ ...s, exercises: { ...s.exercises, list: next } });

  const close = () => {
    const opener = editing === "new" ? "[data-add]" : `[data-edit="${editing}"]`;
    setEditing(null);
    // Back to the button that opened the form, for keyboard users. The
    // form replaced it, so find it again once it is back.
    window.setTimeout(() => section.current?.querySelector<HTMLElement>(opener)?.focus(), 0);
  };
  const save = (draft: ExerciseDraft) => {
    const result = saveExercise(list, draft, editing === "new" ? null : editing);
    if ("error" in result) return result;
    setList(result.list);
    close();
    return null;
  };
  const toggle = (i: number) => {
    const result = toggleExercise(list, i);
    if ("error" in result) toast(result.error);
    else setList(result.list);
  };

  return (
    <div ref={section}>
      <div className="exercises-head">
        <div className="row-help" aria-live="polite">
          {countLine(list)}
        </div>
        {editing !== "new" && (
          <button type="button" className="secondary" data-add onClick={() => setEditing("new")}>
            + Add your own
          </button>
        )}
      </div>
      {editing === "new" && (
        <div className="exercise-edit">
          <ExerciseForm start={BLANK} adding onSave={save} onCancel={close} />
        </div>
      )}
      <ul className="exercise-list" aria-label="Exercises">
        {list.map((ex, i) => (
          <li key={`${i}-${ex.name}`} className="exercise-row">
            {editing === i ? (
              <ExerciseForm start={ex} adding={false} onSave={save} onCancel={close} />
            ) : (
              <div className="row">
                <div className="row-text">
                  <div className="row-label">{ex.name}</div>
                  {ex.why && <div className="row-help ellipsis">{ex.why}</div>}
                </div>
                <div className="row-actions">
                  <button
                    type="button"
                    className="text-link"
                    aria-label={`Edit ${ex.name}`}
                    data-edit={i}
                    onClick={() => setEditing(i)}
                  >
                    Edit
                  </button>
                  <button
                    type="button"
                    role="switch"
                    className="switch"
                    aria-checked={ex.on}
                    aria-label={`Use ${ex.name}`}
                    onClick={() => toggle(i)}
                  >
                    <span className="knob" />
                  </button>
                </div>
              </div>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}

function MeetingsSection({ s, update }: { s: Settings; update: (s: Settings) => void }) {
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const apps = s.meetings.apps;
  const setApps = (list: string[]) => update({ ...s, meetings: { ...s.meetings, apps: list } });

  useEffect(() => {
    if (adding) input.current?.focus();
  }, [adding]);

  const close = () => {
    setAdding(false);
    setName("");
    setError("");
    // Back to the button that opened the field, for keyboard users.
    window.setTimeout(() => addButton.current?.focus(), 0);
  };
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const result = addApp(apps, name);
    if ("error" in result) {
      setError(result.error);
      return;
    }
    setApps(result.apps);
    close();
  };

  return (
    <>
      <Switch
        label="Wait during full-screen apps"
        help="No break while a video, slide show or game fills the screen."
        on={s.meetings.wait_during_fullscreen}
        onChange={(on) =>
          update({ ...s, meetings: { ...s.meetings, wait_during_fullscreen: on } })
        }
      />
      <div className="block apps-block">
        <div className="row-label" id="apps-label">
          Wait while these apps are in front
        </div>
        <ul className="chips" aria-labelledby="apps-label">
          {apps.map((a) => (
            <li key={a} className="chip">
              {a}
              <button
                type="button"
                aria-label={`Remove ${a}`}
                onClick={() => setApps(removeApp(apps, a))}
              >
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" aria-hidden="true">
                  <line x1="6" y1="6" x2="18" y2="18" />
                  <line x1="18" y1="6" x2="6" y2="18" />
                </svg>
              </button>
            </li>
          ))}
          {!adding && (
            <li>
              <button
                ref={addButton}
                type="button"
                className="chip-add"
                onClick={() => setAdding(true)}
              >
                + Add app
              </button>
            </li>
          )}
        </ul>
        {adding && (
          <form className="add-app" onSubmit={submit}>
            <label htmlFor="app-name" className="row-help">
              The app's name as macOS shows it, such as Webex
            </label>
            <div className="add-app-row">
              <input
                id="app-name"
                ref={input}
                value={name}
                maxLength={200}
                autoComplete="off"
                spellCheck={false}
                aria-invalid={error !== ""}
                aria-describedby={error ? "app-name-error" : undefined}
                onChange={(e) => {
                  setName(e.target.value);
                  setError("");
                }}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    close();
                  }
                }}
              />
              <button type="submit" className="secondary">
                Add
              </button>
              <button type="button" className="secondary" onClick={close}>
                Cancel
              </button>
            </div>
            {error && (
              <div id="app-name-error" className="field-error" role="alert">
                {error}
              </div>
            )}
          </form>
        )}
        <div className="row-help">
          The break waits until you leave the app. Sitless does not use your camera or microphone.
        </div>
      </div>
    </>
  );
}

const MODIFIER_KEYS = ["Shift", "Control", "Alt", "Meta", "OS"];

function ShortcutRow(props: {
  id: string;
  label: string;
  value: string;
  other: string;
  error: string | null;
  onChange: (shortcut: string) => void;
}) {
  const { id, label, value, other, error, onChange } = props;
  const mac = isMac();
  const [recording, setRecording] = useState(false);
  const [problem, setProblem] = useState("");
  const stop = () => {
    setRecording(false);
    setProblem("");
  };
  const onKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (!recording || e.key === "Tab") return;
    e.preventDefault();
    if (e.key === "Escape") return stop();
    if (MODIFIER_KEYS.includes(e.key)) return;
    const shortcut = shortcutFromKey(e, mac);
    if (shortcut === null) {
      setProblem(
        mac
          ? "Hold ⌘, ⌃, ⌥ or ⇧ and press a letter, a number or an F key."
          : "Hold Ctrl, Alt, Shift or Win and press a letter, a number or an F key.",
      );
    } else if (shortcut === other) {
      setProblem(`${formatShortcut(shortcut, mac)} is already the other shortcut.`);
    } else {
      stop();
      if (shortcut !== value) onChange(shortcut);
    }
  };
  const message = problem || error;
  return (
    <div className="row shortcut-row">
      <div className="row-text">
        <div id={`${id}-label`}>{label}</div>
        {message && (
          <div id={`${id}-error`} className="field-error" role="alert">
            {message}
          </div>
        )}
      </div>
      <div className="shortcut">
        <kbd aria-label={`Shortcut: ${formatShortcut(value, mac)}`}>{formatShortcut(value, mac)}</kbd>
        <button
          type="button"
          className={recording ? "link recording" : "link"}
          aria-describedby={message ? `${id}-error` : undefined}
          aria-label={recording ? `Press the new keys for ${label}, or Escape to cancel` : `Change the shortcut for ${label}`}
          onClick={(e) => {
            // WebKit does not focus a clicked button; key presses must reach it.
            e.currentTarget.focus();
            if (recording) stop();
            else setRecording(true);
          }}
          onKeyDown={onKeyDown}
          onBlur={stop}
        >
          {recording ? "Press the new keys…" : "Change"}
        </button>
      </div>
    </div>
  );
}

function SoundSection({
  s,
  errors,
  update,
}: {
  s: Settings;
  errors: ShortcutErrors;
  update: (s: Settings) => void;
}) {
  const k = s.sound_and_keys;
  const set = (patch: Partial<Settings["sound_and_keys"]>) =>
    update({ ...s, sound_and_keys: { ...k, ...patch } });
  // The slider moves at once; the file is written when it stops moving.
  const [volume, setVolume] = useState(k.volume);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => setVolume(k.volume), [k.volume]);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const moveVolume = (v: number) => {
    setVolume(v);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => set({ volume: v }), 300);
  };
  return (
    <>
      <Switch
        label="Sound"
        help="A soft sound at the start and end of a break."
        on={k.sound}
        onChange={(on) => set({ sound: on })}
      />
      <div className="row">
        <label htmlFor="volume" className="row-label">
          Volume
        </label>
        <div className="volume">
          <input
            id="volume"
            type="range"
            min={VOLUME.min}
            max={VOLUME.max}
            step={VOLUME.step}
            value={volume}
            disabled={!k.sound}
            aria-valuetext={`${volume}%`}
            onChange={(e) => moveVolume(Number(e.target.value))}
          />
          <span className="num" aria-hidden="true">
            {volume}%
          </span>
        </div>
      </div>
      <h2 className="subhead">Keyboard shortcuts</h2>
      <p className="row-help">They work in every app while Sitless runs.</p>
      {SHORTCUTS.map(([key, errorKey, label]) => (
        <ShortcutRow
          key={key}
          id={key}
          label={label}
          value={k[key]}
          other={key === "take_break_shortcut" ? k.pause_shortcut : k.take_break_shortcut}
          error={errors[errorKey]}
          onChange={(shortcut) => set({ [key]: shortcut })}
        />
      ))}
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
      <div className="row">
        <div className="row-text">
          <div className="row-label" id="theme-label">
            Theme
          </div>
          <div className="row-help">System follows your computer's light or dark mode.</div>
        </div>
        <div className="segmented" role="group" aria-labelledby="theme-label">
          {THEMES.map(([id, label]) => (
            <button
              key={id}
              type="button"
              aria-pressed={s.general.theme === id}
              onClick={() => update({ ...s, general: { ...s.general, theme: id } })}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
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
  // Delete all data needs a second click; leaving the section resets it.
  const [confirmDelete, setConfirmDelete] = useState(false);
  const deleteData = async () => {
    if (!confirmDelete) {
      setConfirmDelete(true);
      return;
    }
    setConfirmDelete(false);
    try {
      await invoke("delete_all_data");
      toast("All history and pain scores deleted.");
    } catch (e) {
      toast(String(e));
    }
  };
  const openCfg = async () => {
    try {
      await invoke("open_config_file");
    } catch (e) {
      toast(String(e));
    }
  };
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
          <button type="button" className="secondary" onClick={openCfg}>
            Open config file
          </button>
          <button type="button" className="secondary" onClick={exportCfg}>
            Export settings
          </button>
          <button type="button" className="secondary" onClick={importCfg}>
            Import settings
          </button>
        </div>
      </div>
      <div className="row delete-row">
        <div className="row-text">
          <div className="row-label">Delete all data</div>
          <div className="row-help" id="delete-help">
            Deletes your break history and pain scores. Your settings stay.
          </div>
        </div>
        <button
          type="button"
          className={confirmDelete ? "danger confirm" : "danger"}
          aria-describedby="delete-help"
          onClick={deleteData}
          onBlur={() => setConfirmDelete(false)}
        >
          {confirmDelete ? "Click again to delete" : "Delete all data"}
        </button>
      </div>
    </>
  );
}

export default function SettingsWindow() {
  const { view, setView, save } = useSettings();
  const [tab, setTab] = useState<Tab>("breaks");
  const [message, setMessage] = useState("");
  const timer = useRef<number | undefined>(undefined);
  useCloseOnEscape();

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
          {view && tab === "exercises" && (
            <ExercisesSection s={view.settings} update={update} toast={toast} />
          )}
          {view && tab === "meetings" && <MeetingsSection s={view.settings} update={update} />}
          {view && tab === "sound" && (
            <SoundSection s={view.settings} errors={view.shortcut_errors} update={update} />
          )}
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
