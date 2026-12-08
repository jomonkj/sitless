// Runs the real UI in a plain browser for the accessibility tests. Every
// Tauri call is answered from fixtures.ts, and each call is kept in
// `window.__calls` so a test can see what a key press did.
//
//   /e2e/a11y/?state=long#/pause?main=1

import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { FIRST_RUN, history, settingsView, viewState } from "./fixtures";

declare global {
  interface Window {
    __calls: { cmd: string; args: unknown }[];
  }
}

const state = new URLSearchParams(location.search).get("state") ?? "";
window.__calls = [];

mockWindows("main");
mockIPC(
  (cmd, args) => {
    window.__calls.push({ cmd, args });
    switch (cmd) {
      case "get_view_state":
        return viewState(location.hash.startsWith("#/warning") ? "warning" : state);
      case "get_settings":
        return settingsView(state);
      case "save_settings":
        return { ...settingsView(state), settings: (args as { settings: unknown }).settings };
      case "get_first_run":
        return FIRST_RUN;
      case "finish_first_run":
        return 30;
      case "get_history":
        return history((args as { days: number }).days, state);
      case "plugin:app|version":
        return "0.1.0";
      case "export_settings":
      case "import_settings":
        return null;
      default:
        return null;
    }
  },
  { shouldMockEvents: true },
);

await import("../../src/main.tsx");
