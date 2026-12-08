import { expect, test } from "@playwright/test";
import { SCREENS, open } from "./screens";

// At 200% zoom a window has half as many CSS pixels. Nothing may need
// sideways scrolling, and every control must still be on screen (after
// scrolling down) and not covered or cut off.
//
// The break warning is left out: it is a fixed 380 × 150 notice that
// never takes focus, so it cannot be zoomed; the pause screen that follows
// it carries the same information and buttons.

for (const screen of SCREENS.filter((s) => s.name !== "warning")) {
  test(`200% zoom: ${screen.name} reflows with every control usable`, async ({ page }) => {
    await open(page, screen);
    await page.setViewportSize({ width: Math.round(screen.width / 2), height: Math.round(screen.height / 2) });
    await page.waitForTimeout(50);

    const sideways = await page.evaluate(() => {
      const doc = document.scrollingElement!;
      return doc.scrollWidth - doc.clientWidth;
    });
    expect(sideways, "pixels of sideways scrolling").toBeLessThanOrEqual(1);

    // Nor inside a scrolling part of the window.
    const innerSideways = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>("*")]
        .filter((el) => ["auto", "scroll"].includes(getComputedStyle(el).overflowX) && el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.className || el.tagName),
    );
    expect(innerSideways, "parts that scroll sideways").toEqual([]);

    const hidden = await page.evaluate(() => {
      const out: string[] = [];
      const controls = document.querySelectorAll<HTMLElement>("button, input, [role=switch], h1, h2, p, li, label");
      for (const el of controls) {
        if (el.getClientRects().length === 0 || el.closest("[aria-hidden=true]")) continue;
        // Containers taller than the window are checked through their parts.
        if (el.getBoundingClientRect().height > innerHeight / 2 && el.querySelector("button, input, p, li")) continue;
        el.scrollIntoView({ block: "center", inline: "center" });
        const r = el.getBoundingClientRect();
        if (r.width < 1 || r.height < 1) continue;
        const x = Math.min(Math.max(r.left + r.width / 2, 0), innerWidth - 1);
        const y = Math.min(Math.max(r.top + Math.min(r.height, 20) / 2, 0), innerHeight - 1);
        const hit = document.elementFromPoint(x, y);
        const inView = r.left >= -1 && r.right <= innerWidth + 1 && r.top < innerHeight && r.bottom > 0;
        if (!inView || !hit || !(el === hit || el.contains(hit) || hit.contains(el) || (el as HTMLInputElement).labels?.[0]?.contains(hit))) {
          out.push(`${el.tagName.toLowerCase()} "${(el.getAttribute("aria-label") || el.textContent || "").trim().slice(0, 40)}"`);
        }
      }
      return out;
    });
    expect(hidden, "elements cut off or covered").toEqual([]);
  });
}
