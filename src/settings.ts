import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Same names as the keys in config.toml. Times are minutes. */
export interface Settings {
  breaks: {
    sitting_time: number;
    break_time: number;
    idle_time: number;
  };
  general: {
    check_for_updates: boolean;
    start_at_login: boolean;
  };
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
}

export interface Limits {
  min: number;
  max: number;
  step: number;
}

/** Same limits as sitless-core's settings module. */
export const SITTING_TIME: Limits = { min: 15, max: 90, step: 5 };
export const BREAK_TIME: Limits = { min: 1, max: 10, step: 1 };
export const IDLE_TIME: Limits = { min: 1, max: 10, step: 1 };

export function stepValue(value: number, limits: Limits, direction: 1 | -1): number {
  const next = value + direction * limits.step;
  return Math.min(limits.max, Math.max(limits.min, next));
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
