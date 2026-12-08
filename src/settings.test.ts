import { describe, expect, it } from "vitest";
import { addApp, formatShortcut, removeApp, shortcutFromKey } from "./settings";

const press = (code: string, mods: Partial<Record<"metaKey" | "ctrlKey" | "altKey" | "shiftKey", boolean>> = {}) => ({
  code,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe("shortcutFromKey", () => {
  it("writes Cmd on a Mac and Ctrl elsewhere as CmdOrCtrl, so the file works on both", () => {
    expect(shortcutFromKey(press("KeyB", { metaKey: true, shiftKey: true }), true)).toBe("CmdOrCtrl+Shift+B");
    expect(shortcutFromKey(press("KeyB", { ctrlKey: true, shiftKey: true }), false)).toBe("CmdOrCtrl+Shift+B");
  });

  it("keeps Control on a Mac and the Windows key elsewhere apart", () => {
    expect(shortcutFromKey(press("Digit1", { ctrlKey: true, altKey: true }), true)).toBe("Ctrl+Alt+1");
    expect(shortcutFromKey(press("F5", { metaKey: true }), false)).toBe("Super+F5");
  });

  it("uses the key's place, not the letter Option makes", () => {
    expect(shortcutFromKey(press("KeyP", { altKey: true, shiftKey: true }), true)).toBe("Alt+Shift+P");
  });

  it("waits while only modifiers are held, and refuses keys without one or keys it cannot use", () => {
    expect(shortcutFromKey(press("ShiftLeft", { shiftKey: true }), true)).toBeNull();
    expect(shortcutFromKey(press("KeyB"), true)).toBeNull();
    expect(shortcutFromKey(press("Enter", { metaKey: true }), true)).toBeNull();
    expect(shortcutFromKey(press("F25", { metaKey: true }), true)).toBeNull();
  });
});

describe("formatShortcut", () => {
  it("shows Mac symbols on a Mac", () => {
    expect(formatShortcut("CmdOrCtrl+Shift+B", true)).toBe("⌘ ⇧ B");
    expect(formatShortcut("Ctrl+Alt+Super+F2", true)).toBe("⌃ ⌥ ⌘ F2");
  });

  it("shows key names elsewhere", () => {
    expect(formatShortcut("CmdOrCtrl+Shift+B", false)).toBe("Ctrl+Shift+B");
    expect(formatShortcut("Alt+Super+9", false)).toBe("Alt+Win+9");
  });
});

const DEFAULTS = ["Zoom", "Microsoft Teams", "Google Meet", "FaceTime", "Slack huddle"];

describe("addApp", () => {
  it("adds a trimmed name at the end", () => {
    expect(addApp(DEFAULTS, "  Webex ")).toEqual({ apps: [...DEFAULTS, "Webex"] });
  });

  it("refuses a blank name", () => {
    expect(addApp(DEFAULTS, "   ")).toEqual({ error: "Type the app's name." });
  });

  it("refuses a name already on the list, whatever its case", () => {
    expect(addApp(DEFAULTS, "zoom")).toEqual({ error: "Zoom is already on the list." });
  });

  it("refuses a name over 80 characters", () => {
    expect(addApp([], "x".repeat(81))).toEqual({ error: "Use 80 characters or fewer." });
    expect(addApp([], "x".repeat(80))).toEqual({ apps: ["x".repeat(80)] });
  });

  it("refuses a 51st app", () => {
    const fifty = Array.from({ length: 50 }, (_, i) => `App ${i}`);
    expect(addApp(fifty, "One more")).toEqual({ error: "The list can hold 50 apps." });
  });
});

describe("removeApp", () => {
  it("removes only that app", () => {
    expect(removeApp(DEFAULTS, "FaceTime")).toEqual([
      "Zoom",
      "Microsoft Teams",
      "Google Meet",
      "Slack huddle",
    ]);
  });
});
