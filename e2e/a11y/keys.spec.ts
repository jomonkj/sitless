import { type Page, expect, test } from "@playwright/test";
import { SCREENS, open } from "./screens";

// Enter, Space and Escape do what a mouse click does, on every window.

const screen = (name: string) => {
  const s = SCREENS.find((x) => x.name === name);
  if (!s) throw new Error(`no screen ${name}`);
  return s;
};

/** Tauri calls made so far, as `cmd` or `cmd args-json`. */
const calls = (page: Page) =>
  page.evaluate(() => window.__calls.map((c) => (c.args && Object.keys(c.args).length ? `${c.cmd} ${JSON.stringify(c.args)}` : c.cmd)));

/** Presses Tab until the element named `name` has focus. */
async function tabTo(page: Page, name: string | RegExp) {
  for (let i = 0; i < 60; i++) {
    await page.keyboard.press("Tab");
    const label = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement;
      return el.getAttribute("aria-label") || document.getElementById(el.getAttribute("aria-labelledby") ?? "")?.textContent?.trim() || (el as HTMLInputElement).labels?.[0]?.textContent?.trim() || el.textContent?.trim() || "";
    });
    if (typeof name === "string" ? label === name : name.test(label)) return;
  }
  throw new Error(`Tab never reached ${name}`);
}

const focusedName = (page: Page) =>
  page.evaluate(() => {
    const el = document.activeElement as HTMLElement;
    return el.getAttribute("aria-label") || document.getElementById(el.getAttribute("aria-labelledby") ?? "")?.textContent?.trim() || (el as HTMLInputElement).labels?.[0]?.textContent?.trim() || el.textContent?.trim() || "";
  });

test("pause: Enter snoozes and Space skips", async ({ page }) => {
  await open(page, screen("pause (main)"));
  await tabTo(page, "Snooze 5 min");
  await page.keyboard.press("Enter");
  await tabTo(page, "Skip break");
  await page.keyboard.press("Space");
  expect(await calls(page)).toEqual(expect.arrayContaining(['user_action {"action":"snooze"}', 'user_action {"action":"skip"}']));
});

test("warning: Enter starts the break now", async ({ page }) => {
  await open(page, screen("warning"));
  await tabTo(page, "Start now");
  await page.keyboard.press("Enter");
  expect(await calls(page)).toContain('user_action {"action":"takeBreakNow"}');
});

test("pain check-in: Space picks a score and Escape is Not today", async ({ page }) => {
  await open(page, screen("pain check-in"));
  await tabTo(page, "Pain 3 of 10");
  await page.keyboard.press("Space");
  await page.keyboard.press("Escape");
  expect(await calls(page)).toEqual(['answer_pain {"score":3}', 'answer_pain {"score":null}']);
});

test("first run: arrows pick a schedule, Space flips Start at login, Enter starts and focus moves to Close", async ({ page }) => {
  await open(page, screen("first-run"));
  await tabTo(page, /^Every 30 min/);
  await page.keyboard.press("ArrowDown");
  await tabTo(page, "Start at login");
  await page.keyboard.press("Space");
  await expect(page.getByRole("switch", { name: "Start at login" })).toHaveAttribute("aria-checked", "false");
  await tabTo(page, "I understand, start");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Close" })).toBeFocused();
  expect(await calls(page)).toContain('finish_first_run {"choice":{"preset":1,"startAtLogin":false}}');
  await page.keyboard.press("Enter");
  expect(await calls(page)).toContain('plugin:window|close {"label":"main"}');
});

test("history: Space switches to 30 days, Escape closes the window", async ({ page }) => {
  await open(page, screen("history (7 days)"));
  await tabTo(page, "30 days");
  await page.keyboard.press("Space");
  await expect(page.getByRole("button", { name: "30 days" })).toHaveAttribute("aria-pressed", "true");
  expect(await calls(page)).toContain('get_history {"days":30}');
  await page.keyboard.press("Escape");
  expect(await calls(page)).toContain('plugin:window|close {"label":"main"}');
});

test("settings: Enter opens a section and Space steps a value", async ({ page }) => {
  await open(page, screen("settings: breaks"));
  await tabTo(page, "Increase sitting time");
  await page.keyboard.press("Space");
  expect((await calls(page)).some((c) => c.startsWith("save_settings") && c.includes('"sitting_time":35'))).toBe(true);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await tabTo(page, "Meetings");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("switch", { name: "Wait during full-screen apps" })).toBeVisible();
});

test("settings: Escape leaves the exercise form, back on its Edit button, and leaves the window open", async ({ page }) => {
  await open(page, screen("settings: exercises"));
  await tabTo(page, "Edit Stand and walk");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("textbox", { name: "Name", exact: true })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Edit Stand and walk" })).toBeFocused();
  expect(await calls(page)).not.toContain('plugin:window|close {"label":"main"}');
});

test("settings: Escape leaves the add-app field, back on + Add app", async ({ page }) => {
  await open(page, screen("settings: meetings"));
  await tabTo(page, "+ Add app");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Webex");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "+ Add app" })).toBeFocused();
  expect(await calls(page)).not.toContain('plugin:window|close {"label":"main"}');
});

test("settings: Enter records a shortcut and Escape cancels it without closing", async ({ page }) => {
  await open(page, screen("settings: sound and keys"));
  await tabTo(page, "Change the shortcut for Pause for 1 hour");
  await page.keyboard.press("Enter");
  expect(await focusedName(page)).toBe("Press the new keys for Pause for 1 hour, or Escape to cancel");
  await page.keyboard.press("Escape");
  expect(await focusedName(page)).toBe("Change the shortcut for Pause for 1 hour");
  expect(await calls(page)).not.toContain('plugin:window|close {"label":"main"}');
});

test("settings: arrow keys move the volume slider", async ({ page }) => {
  await open(page, screen("settings: sound and keys"));
  const slider = page.getByRole("slider", { name: "Volume" });
  await slider.focus();
  await page.keyboard.press("ArrowRight");
  await expect(slider).toHaveValue("61");
});

test("settings: Escape closes the window", async ({ page }) => {
  await open(page, screen("settings: general"));
  await tabTo(page, "Dark");
  await page.keyboard.press("Escape");
  expect(await calls(page)).toContain('plugin:window|close {"label":"main"}');
});
