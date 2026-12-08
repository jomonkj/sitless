import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Exercise } from "./exercises";

/** Same names as the keys in config.toml. Times are minutes. */
export interface Settings {
  breaks: {
    sitting_time: number;
    break_time: number;
    idle_time: number;
    long_breaks: boolean;
    /** Short breaks before a long one. */
    long_break_after: number;
    long_break_time: number;
    /** A notice 60 s before each break. */
    warn_before_break: boolean;
  };
  /** Times are minutes after local midnight; "HH:MM" in config.toml. */
  active_hours: {
    start_time: number;
    end_time: number;
    /** Monday first. */
    active_days: boolean[];
  };
  exercises: {
    /** Built-in ones (maybe edited) and the user's own, in break order. */
    list: Exercise[];
  };
  meetings: {
    /** No break while a video, slide show or game fills the screen. */
    wait_during_fullscreen: boolean;
    /** No break while one of these apps is in front. */
    apps: string[];
  };
  sound_and_keys: {
    /** A soft sound at the start and end of a break. */
    sound: boolean;
    /** Percent, 0 to 100. */
    volume: number;
    /** Such as "CmdOrCtrl+Shift+B"; see `shortcutFromKey`. */
    take_break_shortcut: string;
    pause_shortcut: string;
  };
  general: {
    check_for_updates: boolean;
    start_at_login: boolean;
    theme: Theme;
  };
}

export type Theme = "system" | "light" | "dark";

/** Shortcuts that could not be registered, with the reason. */
export interface ShortcutErrors {
  take_break: string | null;
  pause: string | null;
}

/** Why config.toml is not in use; line and column start at 1. */
export interface ConfigError {
  line: number | null;
  column: number | null;
  message: string;
}

export interface SettingsView {
  settings: Settings;
  error: ConfigError | null;
  /** Full path of config.toml. */
  path: string;
  shortcut_errors: ShortcutErrors;
}

export interface Limits {
  min: number;
  max: number;
  step: number;
}

/** Same limits as sitless-core's settings module (src-tauri/tests/ui_limits.rs fails on drift). */
export const SITTING_TIME: Limits = { min: 15, max: 90, step: 5 };
export const BREAK_TIME: Limits = { min: 1, max: 10, step: 1 };
export const IDLE_TIME: Limits = { min: 1, max: 10, step: 1 };
export const LONG_BREAK_AFTER: Limits = { min: 2, max: 8, step: 1 };
export const LONG_BREAK_TIME: Limits = { min: 5, max: 20, step: 1 };

const HOUR = 60;
const DAY = 24 * HOUR;

/** Active days, Monday first, as the Settings window labels them. */
export const DAY_LABELS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** "HH:MM" for minutes after midnight. */
export function formatTime(minutes: number): string {
  const h = Math.floor(minutes / HOUR);
  const m = minutes % HOUR;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

/** Start time moves by an hour and stays at least an hour before `end`. */
export function startTimeLimits(end: number): Limits {
  return { min: 0, max: Math.min(end, DAY) - HOUR, step: HOUR };
}

/** End time moves by an hour and stays at least an hour after `start`. */
export function endTimeLimits(start: number): Limits {
  return { min: start + HOUR, max: DAY, step: HOUR };
}

/** Same limits as sitless-core's settings module (src-tauri/tests/ui_limits.rs fails on drift). */
export const MAX_APPS = 50;
export const MAX_APP_NAME = 80;

/** The meeting list with `name` added, or why it cannot be. */
export function addApp(apps: string[], name: string): { apps: string[] } | { error: string } {
  const trimmed = name.trim();
  if (trimmed === "") return { error: "Type the app's name." };
  if ([...trimmed].length > MAX_APP_NAME) return { error: `Use ${MAX_APP_NAME} characters or fewer.` };
  const same = apps.find((a) => a.toLowerCase() === trimmed.toLowerCase());
  if (same !== undefined) return { error: `${same} is already on the list.` };
  if (apps.length >= MAX_APPS) return { error: `The list can hold ${MAX_APPS} apps.` };
  return { apps: [...apps, trimmed] };
}

export function removeApp(apps: string[], name: string): string[] {
  return apps.filter((a) => a !== name);
}

export function stepValue(value: number, limits: Limits, direction: 1 | -1): number {
  const next = value + direction * limits.step;
  return Math.min(limits.max, Math.max(limits.min, next));
}

/** Same limits as sitless-core's settings module, in percent. */
export const VOLUME: Limits = { min: 0, max: 100, step: 1 };

/** The keys of a key press that `shortcutFromKey` reads. */
export interface KeyPress {
  code: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export function isMac(): boolean {
  return /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
}

/**
 * The shortcut a key press makes, written as config.toml writes it, or
 * null while only modifiers are held or for a key Sitless cannot use.
 * Cmd on a Mac and Ctrl elsewhere are written CmdOrCtrl so the file works
 * on both. The key comes from its place on the keyboard (`code`), so
 * Option+P is P, not the letter Option types.
 */
export function shortcutFromKey(e: KeyPress, mac: boolean): string | null {
  const m = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-9]|2[0-4])))$/.exec(e.code);
  if (!m) return null;
  const key = m[1] ?? m[2] ?? m[3];
  const mods = [
    (mac ? e.metaKey : e.ctrlKey) && "CmdOrCtrl",
    mac && e.ctrlKey && "Ctrl",
    e.altKey && "Alt",
    e.shiftKey && "Shift",
    !mac && e.metaKey && "Super",
  ].filter((x): x is string => typeof x === "string");
  return mods.length === 0 ? null : [...mods, key].join("+");
}

const MAC_SYMBOLS: Record<string, string> = {
  CmdOrCtrl: "⌘",
  Ctrl: "⌃",
  Alt: "⌥",
  Shift: "⇧",
  Super: "⌘",
};
const PC_NAMES: Record<string, string> = { CmdOrCtrl: "Ctrl", Super: "Win" };

/** A shortcut as people read it: "⌘ ⇧ B" on a Mac, "Ctrl+Shift+B" elsewhere. */
export function formatShortcut(shortcut: string, mac: boolean): string {
  const parts = shortcut.split("+");
  return mac
    ? parts.map((p) => MAC_SYMBOLS[p] ?? p).join(" ")
    : parts.map((p) => PC_NAMES[p] ?? p).join("+");
}

export function describeError(e: ConfigError): string {
  return e.line === null ? e.message : `Line ${e.line}: ${e.message}`;
}

/**
 * Settings from the Rust side, kept current when config.toml changes.
 * `save` sends new settings; on failure it returns the error text and the
 * view goes back to what Rust has.
 */
export function useSettings() {
  const [view, setView] = useState<SettingsView | null>(null);

  useEffect(() => {
    let active = true;
    invoke<SettingsView>("get_settings").then((v) => active && setView(v));
    const unlisten = listen<SettingsView>("settings-changed", (e) => setView(e.payload));
    return () => {
      active = false;
      unlisten.then((f) => f());
    };
  }, []);

  const save = useCallback(async (settings: Settings): Promise<string | null> => {
    setView((v) => (v ? { ...v, settings } : v));
    try {
      setView(await invoke<SettingsView>("save_settings", { settings }));
      return null;
    } catch (e) {
      setView(await invoke<SettingsView>("get_settings"));
      return String(e);
    }
  }, []);

  return { view, setView, save };
}
