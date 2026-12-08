import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Snapshot sent by the Rust scheduler. The UI never keeps time itself. */
export interface ViewState {
  minutesToBreak: number | null;
  breakSecondsLeft: number | null;
  breakSecondsTotal: number | null;
  /** Exercise for the current break; null while sitting. */
  exercise: ExerciseView | null;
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
