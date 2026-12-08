import { describe, expect, it } from "vitest";
import {
  type Exercise,
  type ExerciseDraft,
  countLine,
  saveExercise,
  toggleExercise,
} from "./exercises";

const ex = (name: string, on = true): Exercise => ({
  name,
  why: `Why ${name}.`,
  steps: [`Do ${name}.`],
  on,
});

const LIST = [ex("Stand and walk"), ex("Calf raises"), ex("Chest opener", false)];

const draft = (over: Partial<ExerciseDraft> = {}): ExerciseDraft => ({
  name: "Pelvic tilt",
  why: "From my physio.",
  steps: ["Stand against a wall.", "Flatten your back."],
  ...over,
});

describe("toggleExercise", () => {
  it("turns one exercise off and leaves the rest", () => {
    expect(toggleExercise(LIST, 0)).toEqual({
      list: [ex("Stand and walk", false), ex("Calf raises"), ex("Chest opener", false)],
    });
  });

  it("turns an exercise back on", () => {
    const result = toggleExercise(LIST, 2);
    expect("list" in result && result.list[2].on).toBe(true);
  });

  it("refuses to turn off the last exercise on, and says why", () => {
    const one = [ex("A"), ex("B", false)];
    expect(toggleExercise(one, 0)).toEqual({
      error: "Keep at least 1 exercise on. Each break shows one.",
    });
  });
});

describe("saveExercise", () => {
  it("adds your own at the end, on, trimmed, without blank steps", () => {
    const result = saveExercise(LIST, draft({ name: "  Pelvic tilt ", steps: [" One. ", "", "  "] }), null);
    expect(result).toEqual({
      list: [...LIST, { name: "Pelvic tilt", why: "From my physio.", steps: ["One."], on: true }],
    });
  });

  it("edits an exercise in place and keeps its switch", () => {
    const result = saveExercise(LIST, draft({ name: "Chest stretch" }), 2);
    expect(result).toEqual({
      list: [
        LIST[0],
        LIST[1],
        { name: "Chest stretch", why: "From my physio.", steps: draft().steps, on: false },
      ],
    });
  });

  it("lets an exercise keep its own name", () => {
    expect("list" in saveExercise(LIST, draft({ name: "calf raises" }), 1)).toBe(true);
  });

  it("names the field that is wrong", () => {
    expect(saveExercise(LIST, draft({ name: " " }), null)).toEqual({
      field: "name",
      error: "Type a name.",
    });
    expect(saveExercise(LIST, draft({ name: "x".repeat(61) }), null)).toEqual({
      field: "name",
      error: "Use 60 characters or fewer.",
    });
    expect(saveExercise(LIST, draft({ name: "calf RAISES" }), null)).toEqual({
      field: "name",
      error: "Calf raises is already on the list.",
    });
    expect(saveExercise(LIST, draft({ why: "y".repeat(201) }), null)).toEqual({
      field: "why",
      error: "Use 200 characters or fewer.",
    });
    expect(saveExercise(LIST, draft({ steps: ["", " "] }), null)).toEqual({
      field: "steps",
      error: "Write at least 1 step.",
    });
    expect(saveExercise(LIST, draft({ steps: ["1", "2", "3", "4", "5", "6"] }), null)).toEqual({
      field: "steps",
      error: "Use 5 steps or fewer.",
    });
    expect(saveExercise(LIST, draft({ steps: ["z".repeat(201)] }), null)).toEqual({
      field: "steps",
      error: "Keep each step to 200 characters or fewer.",
    });
  });

  it("refuses a 51st exercise", () => {
    const fifty = Array.from({ length: 50 }, (_, i) => ex(`E${i}`));
    expect(saveExercise(fifty, draft(), null)).toEqual({
      field: "name",
      error: "The list can hold 50 exercises.",
    });
  });
});

describe("countLine", () => {
  it("says how many are on", () => {
    expect(countLine(LIST)).toBe("2 of 3 exercises on. Breaks use them in turn.");
  });
});
