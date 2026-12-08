import type { Page } from "@playwright/test";

/** A window as Rust opens it: its route and its size in CSS pixels. */
export interface Screen {
  name: string;
  /** Hash route plus an optional `?state=` fixture. */
  path: string;
  width: number;
  height: number;
  /** Clicks or keys that bring the window into the state to check. */
  setup?: (page: Page) => Promise<void>;
}

const url = (hash: string, state = "") => `/e2e/a11y/${state ? `?state=${state}` : ""}#/${hash}`;

const PAUSE = { width: 1440, height: 900 };
const WARNING = { width: 380, height: 150 };
const PAIN = { width: 640, height: 340 };
const HISTORY = { width: 960, height: 760 };
const SETTINGS = { width: 880, height: 640 };
const FIRST_RUN = { width: 920, height: 640 };

const tab = (label: string) => async (page: Page) => {
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: label }).click();
};

/** Every window and every state worth a separate look. */
export const SCREENS: Screen[] = [
  { name: "first-run", path: url("first-run"), ...FIRST_RUN },
  {
    name: "first-run (started)",
    path: url("first-run"),
    ...FIRST_RUN,
    setup: async (page) => {
      await page.getByRole("button", { name: "I understand, start" }).click();
      await page.getByRole("button", { name: "Close" }).waitFor();
    },
  },
  { name: "pause (main)", path: url("pause?main=1"), ...PAUSE },
  { name: "pause (long break)", path: url("pause?main=1", "long"), ...PAUSE },
  { name: "pause (snooze used, skip armed)", path: url("pause?main=1", "spent"), ...PAUSE },
  { name: "pause (other monitor)", path: url("pause?main=0"), ...PAUSE },
  { name: "warning", path: url("warning"), ...WARNING },
  { name: "pain check-in", path: url("pain"), ...PAIN },
  { name: "history (7 days)", path: url("history"), ...HISTORY },
  {
    name: "history (30 days)",
    path: url("history"),
    ...HISTORY,
    setup: async (page) => {
      await page.getByRole("button", { name: "30 days" }).click();
    },
  },
  { name: "history (empty)", path: url("history", "empty"), ...HISTORY },
  { name: "settings: breaks", path: url("settings"), ...SETTINGS },
  { name: "settings: breaks (config error)", path: url("settings", "config-error"), ...SETTINGS },
  { name: "settings: active hours", path: url("settings"), ...SETTINGS, setup: tab("Active hours") },
  { name: "settings: exercises", path: url("settings"), ...SETTINGS, setup: tab("Exercises") },
  {
    name: "settings: exercises (edit form)",
    path: url("settings"),
    ...SETTINGS,
    setup: async (page) => {
      await tab("Exercises")(page);
      await page.getByRole("button", { name: "Edit Stand and walk" }).click();
      await page.getByRole("button", { name: "Save" }).waitFor();
    },
  },
  {
    name: "settings: exercises (add your own, with an error)",
    path: url("settings"),
    ...SETTINGS,
    setup: async (page) => {
      await tab("Exercises")(page);
      await page.getByRole("button", { name: "+ Add your own" }).click();
      await page.getByRole("button", { name: "Add exercise" }).click();
      await page.getByRole("alert").first().waitFor();
    },
  },
  { name: "settings: meetings", path: url("settings"), ...SETTINGS, setup: tab("Meetings") },
  {
    name: "settings: meetings (add app, with an error)",
    path: url("settings"),
    ...SETTINGS,
    setup: async (page) => {
      await tab("Meetings")(page);
      await page.getByRole("button", { name: "+ Add app" }).click();
      await page.getByRole("button", { name: "Add", exact: true }).click();
      await page.getByRole("alert").first().waitFor();
    },
  },
  { name: "settings: sound and keys", path: url("settings"), ...SETTINGS, setup: tab("Sound and keys") },
  {
    name: "settings: sound and keys (recording a shortcut)",
    path: url("settings"),
    ...SETTINGS,
    setup: async (page) => {
      await tab("Sound and keys")(page);
      await page.getByRole("button", { name: "Change the shortcut for Take a break now" }).click();
    },
  },
  {
    name: "settings: sound and keys (shortcut error)",
    path: url("settings", "config-error"),
    ...SETTINGS,
    setup: tab("Sound and keys"),
  },
  { name: "settings: general", path: url("settings"), ...SETTINGS, setup: tab("General") },
  { name: "settings: data and config", path: url("settings"), ...SETTINGS, setup: tab("Data and config") },
  {
    name: "settings: data and config (confirm delete)",
    path: url("settings"),
    ...SETTINGS,
    setup: async (page) => {
      await tab("Data and config")(page);
      await page.getByRole("button", { name: "Delete all data" }).click();
    },
  },
];

/** Opens `screen` at its window size and waits for the UI to load. */
export async function open(page: Page, screen: Screen) {
  await page.setViewportSize({ width: screen.width, height: screen.height });
  await page.goto(screen.path);
  // Each window asks Rust for its data first; wait for real content.
  await page.locator("#root > *").first().waitFor();
  await page.waitForTimeout(100);
  await screen.setup?.(page);
}
