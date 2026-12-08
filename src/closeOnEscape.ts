import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * Escape closes this window, as it does a dialog. A control that uses
 * Escape itself (a form, a shortcut being recorded) calls
 * `preventDefault`, and then the window stays open.
 */
export function useCloseOnEscape() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) getCurrentWindow().close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}
