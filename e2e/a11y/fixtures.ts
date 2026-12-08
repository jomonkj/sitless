// What the Rust side would answer, per screen state, for the accessibility
// tests. Shapes match src/viewState.ts, src/settings.ts, src/firstRun.ts
// and src/history.ts.

import type { Settings, SettingsView } from "../../src/settings";
import type { DayRecord } from "../../src/history";
import type { FirstRunView } from "../../src/firstRun";
import type { ViewState } from "../../src/viewState";

const SAFETY = "Move gently. Stop if you feel sharp pain, numbness or pain down your leg.";

const BREAK: ViewState = {
  minutesToBreak: null,
  secondsToBreak: null,
  breakSecondsLeft: 95,
  breakSecondsTotal: 120,
  breakKind: "short",
  exercise: {
    name: "Standing back extension",
    why: "A gentle backward bend reverses the forward curve of sitting.",
    steps: [
      "Stand tall with your feet hip-width apart.",
      "Put your hands on your lower back.",
      "Lean back a little and hold for 2 seconds. Repeat 5 times.",
    ],
    safety: SAFETY,
  },
  nextExercise: "Hip flexor stretch",
  paused: false,
  quiet: false,
  breaksUntilLong: 2,
  afterMeeting: false,
  snoozeUsed: false,
  skipArmed: false,
};

export function viewState(state: string): ViewState {
  switch (state) {
    case "long":
      return {
        ...BREAK,
        breakKind: "long",
        breakSecondsLeft: 540,
        breakSecondsTotal: 600,
        exercise: { ...BREAK.exercise!, name: "Walking break", steps: ["Walk for the whole break."] },
      };
    case "spent":
      return { ...BREAK, snoozeUsed: true, skipArmed: true };
    case "warning":
      return { ...BREAK, breakSecondsLeft: null, breakSecondsTotal: null, breakKind: null, exercise: null, secondsToBreak: 42 };
    default:
      return BREAK;
  }
}

const SETTINGS: Settings = {
  breaks: {
    sitting_time: 30,
    break_time: 2,
    idle_time: 5,
    long_breaks: true,
    warn_before_break: true,
    long_break_after: 4,
    long_break_time: 10,
  },
  active_hours: {
    start_time: 9 * 60,
    end_time: 18 * 60,
    active_days: [true, true, true, true, true, false, false],
  },
  exercises: {
    list: [
      { name: "Stand and walk", why: "Walking takes the load off your lower back.", steps: ["Stand up slowly.", "Walk at an easy pace."], on: true },
      { name: "Standing back extension", why: "A gentle backward bend reverses the forward curve of sitting.", steps: ["Stand tall.", "Lean back a little."], on: true },
      { name: "Chest opener", why: "Opens the front of your shoulders.", steps: ["Clasp your hands behind you.", "Lift your chest."], on: false },
    ],
  },
  meetings: {
    wait_during_fullscreen: true,
    apps: ["zoom.us", "Microsoft Teams", "FaceTime"],
  },
  sound_and_keys: {
    sound: true,
    volume: 60,
    take_break_shortcut: "CmdOrCtrl+Shift+B",
    pause_shortcut: "CmdOrCtrl+Shift+P",
  },
  general: { check_for_updates: true, start_at_login: true, theme: "system" },
};

export function settingsView(state: string): SettingsView {
  return {
    settings: SETTINGS,
    path: "/Users/me/Library/Application Support/app.sitless.desktop/config.toml",
    error: state === "config-error" ? { line: 3, column: 16, message: "sitting_time must be 15 to 90 minutes" } : null,
    shortcut_errors:
      state === "config-error"
        ? { take_break: "Another app already uses this shortcut.", pause: null }
        : { take_break: null, pause: null },
  };
}

export const FIRST_RUN: FirstRunView = {
  presets: [
    { sitting_time: 30, break_time: 2, recommended: true },
    { sitting_time: 45, break_time: 5, recommended: false },
    { sitting_time: 60, break_time: 5, recommended: false },
  ],
  selected: 0,
  startAtLogin: true,
};

/** `days` records ending today; empty ones when `state` is "empty". */
export function history(days: number, state: string): DayRecord[] {
  const today = new Date(2026, 11, 8);
  return Array.from({ length: days }, (_, i) => {
    const d = new Date(today);
    d.setDate(today.getDate() - (days - 1 - i));
    const date = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    if (state === "empty") return { date, sittingSecs: 0, breaksTaken: 0, breaksSkipped: 0, pain: null };
    return {
      date,
      sittingSecs: (5 + (i % 5)) * 3600,
      breaksTaken: 8 + (i % 3),
      breaksSkipped: i % 2,
      pain: i % 4 === 3 ? null : Math.max(0, 6 - Math.floor(i / 3)),
    };
  });
}
