import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Snapshot sent by the Rust scheduler. The UI never keeps time itself. */
export interface ViewState {
  minutesToBreak: number | null;
  /** Seconds until the next break, for the warning; null on a break or paused. */
  secondsToBreak: number | null;
  breakSecondsLeft: number | null;
  breakSecondsTotal: number | null;
  /** Kind of the break in progress; null while sitting. */
  breakKind: "short" | "long" | null;
  /** Exercise for the current break; null while sitting. */
  exercise: ExerciseView | null;
  /** Name of the exercise the next break will use. */
  nextExercise: string;
  paused: boolean;
  /** Outside active hours or days. */
  quiet: boolean;
  /** Short breaks before the long one; 0 when the next is long, null when off. */
  breaksUntilLong: number | null;
  /** The break is due and waits for a meeting or full-screen app to leave the front. */
  afterMeeting: boolean;
  /** This break was snoozed once already, so Snooze is spent. */
  snoozeUsed: boolean;
  /** Skip break was pressed once; the next press skips. */
  skipArmed: boolean;
}

/** Buttons the screens can press. Rust decides what each one does. */
export type UserAction = "dismissWarning" | "takeBreakNow" | "snooze" | "skip";

export function sendAction(action: UserAction): Promise<void> {
  return invoke("user_action", { action });
}

export interface ExerciseView {
  name: string;
  why: string;
  steps: string[];
  /** When to stop: sharp pain, numbness, pain down the leg. */
  safety: string;
}

export function useViewState(): ViewState | null {
  const [view, setView] = useState<ViewState | null>(null);
  useEffect(() => {
    let active = true;
    // A new window misses events sent before it loaded, so ask once first.
    invoke<ViewState>("get_view_state").then((v) => active && setView(v));
    const unlisten = listen<ViewState>("view-state", (e) => setView(e.payload));
    return () => {
      active = false;
      unlisten.then((f) => f());
    };
  }, []);
  return view;
}

export function formatCountdown(seconds: number): string {
  const m = Math.floor(seconds / 60);
  const s = seconds % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}
