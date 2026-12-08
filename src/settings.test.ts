import { describe, expect, it } from "vitest";
import { endTimeLimits, formatTime, startTimeLimits, stepValue } from "./settings";

describe("formatTime", () => {
  it("writes minutes after midnight as HH:MM", () => {
    expect(formatTime(0)).toBe("00:00");
    expect(formatTime(8 * 60)).toBe("08:00");
    expect(formatTime(9 * 60 + 5)).toBe("09:05");
    expect(formatTime(24 * 60)).toBe("24:00");
  });
});

describe("active hours steppers", () => {
  it("move by one hour and keep start before end", () => {
    // 08:00 to 18:00
    expect(stepValue(480, startTimeLimits(1080), 1)).toBe(540);
    expect(stepValue(1080, endTimeLimits(480), -1)).toBe(1020);
    // 17:00 to 18:00: start cannot move up, end cannot move down.
    expect(stepValue(1020, startTimeLimits(1080), 1)).toBe(1020);
    expect(stepValue(1080, endTimeLimits(1020), -1)).toBe(1080);
  });

  it("stop at midnight on both ends", () => {
    expect(stepValue(0, startTimeLimits(1440), -1)).toBe(0);
    expect(stepValue(1440, endTimeLimits(0), 1)).toBe(1440);
    expect(startTimeLimits(1440).max).toBe(23 * 60);
    expect(endTimeLimits(0).min).toBe(60);
  });

  it("keep a half-hour time from the file on its half hour", () => {
    expect(stepValue(7 * 60 + 30, startTimeLimits(1080), 1)).toBe(8 * 60 + 30);
  });
});
