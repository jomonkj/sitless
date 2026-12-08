import { invoke } from "@tauri-apps/api/core";

/** A first-run schedule, from sitless-core's `settings::PRESETS`. */
export interface Preset {
  sitting_time: number;
  break_time: number;
  recommended: boolean;
}

export interface FirstRunView {
  presets: Preset[];
  /** Index of the preset selected at the start. */
  selected: number;
  startAtLogin: boolean;
}

const NOTES: Record<string, string> = {
  "30/2": "Recommended for long sitting days",
  "45/5": "Fewer, longer breaks",
  "60/5": "Lightest schedule",
};

export function presetLabel(p: Preset): string {
  return `Every ${p.sitting_time} min, ${p.break_time}-min break`;
}

export function presetNote(p: Preset): string {
  return NOTES[`${p.sitting_time}/${p.break_time}`] ?? (p.recommended ? "Recommended" : "");
}

export function firstBreakMessage(minutes: number): string {
  return `Sitless is on. Your first break is in ${minutes} min.`;
}

export function getFirstRun(): Promise<FirstRunView> {
  return invoke<FirstRunView>("get_first_run");
}

/** Saves the choices, starts Sitless; resolves to minutes to the first break. */
export function finishFirstRun(preset: number, startAtLogin: boolean): Promise<number> {
  return invoke<number>("finish_first_run", { choice: { preset, startAtLogin } });
}
