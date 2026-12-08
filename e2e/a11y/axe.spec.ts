import { expect, test } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { SCREENS, open } from "./screens";

// Spec target 13: axe-core finds 0 serious or critical problems on every
// window, in the light and the dark theme. Counts per window go to the log.

for (const scheme of ["light", "dark"] as const) {
  for (const screen of SCREENS) {
    test(`axe: ${screen.name} (${scheme})`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await open(page, screen);
      const result = await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"])
        .analyze();
      const serious = result.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
      console.log(
        `axe ${screen.name} (${scheme}): ${serious.length} serious/critical, ${result.violations.length} in all${result.violations.length ? ` (${result.violations.map((v) => `${v.id}:${v.impact}`).join(", ")})` : ""}`,
      );
      expect(
        serious.map((v) => `${v.id}: ${v.help} -> ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`),
      ).toEqual([]);
    });
  }
}
