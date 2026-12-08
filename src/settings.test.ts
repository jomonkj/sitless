import { describe, expect, it } from "vitest";
import { addApp, removeApp } from "./settings";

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
