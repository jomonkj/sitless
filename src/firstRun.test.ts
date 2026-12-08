import { describe, expect, it } from "vitest";
import { firstBreakMessage, presetLabel, presetNote } from "./firstRun";

describe("first-run presets", () => {
  it("names each schedule as the prototype does", () => {
    expect(presetLabel({ sitting_time: 30, break_time: 2, recommended: true })).toBe(
      "Every 30 min, 2-min break",
    );
    expect(presetLabel({ sitting_time: 60, break_time: 5, recommended: false })).toBe(
      "Every 60 min, 5-min break",
    );
  });

  it("explains each schedule", () => {
    expect(presetNote({ sitting_time: 30, break_time: 2, recommended: true })).toBe(
      "Recommended for long sitting days",
    );
    expect(presetNote({ sitting_time: 45, break_time: 5, recommended: false })).toBe(
      "Fewer, longer breaks",
    );
    expect(presetNote({ sitting_time: 60, break_time: 5, recommended: false })).toBe(
      "Lightest schedule",
    );
  });
});

describe("confirmation", () => {
  it("says when the first break is", () => {
    expect(firstBreakMessage(30)).toBe("Sitless is on. Your first break is in 30 min.");
    expect(firstBreakMessage(1)).toBe("Sitless is on. Your first break is in 1 min.");
  });
});
