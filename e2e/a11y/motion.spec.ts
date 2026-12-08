import { type Page, expect, test } from "@playwright/test";
import { SCREENS, open } from "./screens";

// With "reduce motion" on, nothing moves: no ring animation, no other
// animation, no transition except colour fades.

const STILL = new Set(["color", "background-color", "border-color", "opacity", "outline-color", "box-shadow"]);

/** Elements that animate or move with a transition. */
const moving = (page: Page) =>
  page.evaluate((still) => {
    const out: string[] = [];
    for (const el of document.querySelectorAll<Element>("*")) {
      const s = getComputedStyle(el);
      const durations = s.transitionDuration.split(",").map((d) => parseFloat(d));
      const props = s.transitionProperty.split(",").map((p) => p.trim());
      props.forEach((p, i) => {
        if ((durations[i] ?? durations[0]) > 0 && !still.includes(p)) out.push(`${el.getAttribute("class") ?? el.tagName}: transition ${p}`);
      });
      if (s.animationName !== "none" && parseFloat(s.animationDuration) > 0) out.push(`${el.getAttribute("class") ?? el.tagName}: animation ${s.animationName}`);
    }
    return out;
  }, [...STILL]);

test("the break ring animates when motion is allowed", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await open(page, SCREENS.find((s) => s.name === "pause (main)")!);
  expect(await moving(page)).toContain("ring-fill: transition stroke-dashoffset");
});

for (const screen of SCREENS) {
  test(`reduce motion: nothing moves on ${screen.name}`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await open(page, screen);
    expect(await moving(page)).toEqual([]);
  });
}
