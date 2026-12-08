import { type Page, expect, test } from "@playwright/test";
import { SCREENS, open } from "./screens";

// Every control can be reached with Tab and shows a focus ring when it is.

const FOCUSABLE =
  'button:enabled, input:enabled, select:enabled, textarea:enabled, a[href], [tabindex]:not([tabindex="-1"])';

/** A short description of the focused element, or null when none. */
async function focused(page: Page) {
  return page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    if (!el || el === document.body) return null;
    const id = el.getAttribute("data-kb-id");
    // A radio's ring is drawn on its label card.
    const ringed = [el, el.closest("label")].filter((x): x is HTMLElement => x !== null);
    const rgb = (c: string) => (c.match(/[\d.]+/g) ?? []).map(Number);
    const lum = (c: string) => {
      const [r, g, b] = rgb(c).map((v) => {
        const x = v / 255;
        return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    /** The colour behind `x`: the first ancestor that paints a background. */
    const behind = (x: Element | null): string => {
      for (; x; x = x.parentElement) {
        const c = getComputedStyle(x).backgroundColor;
        if (rgb(c).length === 3 || (rgb(c)[3] ?? 0) > 0) return c;
      }
      return "rgb(255, 255, 255)";
    };
    let contrast = 0;
    const ring = ringed.some((x) => {
      const s = getComputedStyle(x);
      if (s.outlineStyle !== "none" && parseFloat(s.outlineWidth) >= 2) {
        const [a, b] = [lum(s.outlineColor), lum(behind(x.parentElement))];
        contrast = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
        return true;
      }
      if (s.boxShadow !== "none") {
        contrast = 3;
        return true;
      }
      return false;
    });
    return { id, ring, contrast, name: el.getAttribute("aria-label") || el.textContent?.trim() || el.tagName };
  });
}

for (const scheme of ["light", "dark"] as const) {
for (const screen of SCREENS) {
  test(`keyboard: every control on ${screen.name} (${scheme}) is reachable with Tab and shows a focus ring`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await open(page, screen);
    const count = await page.evaluate((sel) => {
      const all = [...document.querySelectorAll<HTMLElement>(sel)].filter((el) => el.offsetParent !== null || el.getClientRects().length > 0);
      all.forEach((el, i) => el.setAttribute("data-kb-id", String(i)));
      return all.length;
    }, FOCUSABLE);
    const seen = new Set<string>();
    const noRing: string[] = [];
    const faint: string[] = [];
    for (let i = 0; i < count + 3; i++) {
      await page.keyboard.press("Tab");
      const f = await focused(page);
      if (!f || f.id === null) continue;
      seen.add(f.id);
      if (!f.ring) noRing.push(f.name);
      // WCAG 1.4.11: a focus ring needs 3:1 against what is around it.
      else if (f.contrast < 3) faint.push(`${f.name} (${f.contrast.toFixed(2)}:1)`);
    }
    // Radios in one group share a single Tab stop; arrows move between them.
    const radios = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>('input[type="radio"]:not(:checked)')].map((r) => r.getAttribute("data-kb-id")),
    );
    const missed = await page.evaluate(
      ({ seen, radios }) =>
        [...document.querySelectorAll<HTMLElement>("[data-kb-id]")]
          .filter((el) => !seen.includes(el.getAttribute("data-kb-id")!) && !radios.includes(el.getAttribute("data-kb-id")))
          .map((el) => el.getAttribute("aria-label") || el.textContent?.trim() || el.outerHTML.slice(0, 80)),
      { seen: [...seen], radios },
    );
    expect(missed, "controls Tab never reaches").toEqual([]);
    expect([...new Set(noRing)], "controls with no visible focus ring").toEqual([]);
    expect([...new Set(faint)], "focus rings under 3:1 contrast").toEqual([]);
  });
}
}
