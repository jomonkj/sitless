/** One exercise, as in `[[exercises.list]]` in config.toml. */
export interface Exercise {
  name: string;
  /** One sentence on why it helps. */
  why: string;
  steps: string[];
  /** Breaks use it. */
  on: boolean;
}

/** What the edit form holds; steps may be blank until saved. */
export type ExerciseDraft = Pick<Exercise, "name" | "why" | "steps">;

/** Same limits as sitless-core's settings module. */
export const MAX_EXERCISES = 50;
export const MAX_STEPS = 5;
export const MAX_EXERCISE_NAME = 60;
export const MAX_EXERCISE_TEXT = 200;

const chars = (t: string) => [...t].length;

/** The list with exercise `index` switched, or why it cannot be. */
export function toggleExercise(list: Exercise[], index: number): { list: Exercise[] } | { error: string } {
  const turningOff = list[index].on;
  if (turningOff && list.filter((e) => e.on).length <= 1) {
    return { error: "Keep at least 1 exercise on. Each break shows one." };
  }
  return { list: list.map((e, i) => (i === index ? { ...e, on: !e.on } : e)) };
}

/**
 * The list with `draft` saved: in place of exercise `index`, or added at
 * the end (on) when `index` is null. Text is trimmed and blank steps are
 * dropped. On a problem, names the form field to fix.
 */
export function saveExercise(
  list: Exercise[],
  draft: ExerciseDraft,
  index: number | null,
): { list: Exercise[] } | { error: string; field: "name" | "why" | "steps" } {
  const name = draft.name.trim();
  const why = draft.why.trim();
  const steps = draft.steps.map((s) => s.trim()).filter((s) => s !== "");
  if (index === null && list.length >= MAX_EXERCISES) {
    return { field: "name", error: `The list can hold ${MAX_EXERCISES} exercises.` };
  }
  if (name === "") return { field: "name", error: "Type a name." };
  if (chars(name) > MAX_EXERCISE_NAME) {
    return { field: "name", error: `Use ${MAX_EXERCISE_NAME} characters or fewer.` };
  }
  const same = list.find((e, i) => i !== index && e.name.toLowerCase() === name.toLowerCase());
  if (same) return { field: "name", error: `${same.name} is already on the list.` };
  if (chars(why) > MAX_EXERCISE_TEXT) {
    return { field: "why", error: `Use ${MAX_EXERCISE_TEXT} characters or fewer.` };
  }
  if (steps.length === 0) return { field: "steps", error: "Write at least 1 step." };
  if (steps.length > MAX_STEPS) return { field: "steps", error: `Use ${MAX_STEPS} steps or fewer.` };
  if (steps.some((s) => chars(s) > MAX_EXERCISE_TEXT)) {
    return { field: "steps", error: `Keep each step to ${MAX_EXERCISE_TEXT} characters or fewer.` };
  }
  const saved = { name, why, steps };
  if (index === null) return { list: [...list, { ...saved, on: true }] };
  return { list: list.map((e, i) => (i === index ? { ...saved, on: e.on } : e)) };
}

export function countLine(list: Exercise[]): string {
  const on = list.filter((e) => e.on).length;
  return `${on} of ${list.length} exercises on. Breaks use them in turn.`;
}
