import { defineConfig, devices } from "@playwright/test";

// Accessibility tests: the UI in Chromium with Tauri calls mocked.
//   bun run test:a11y        (A11Y_PORT picks the Vite port; default 1444)
const port = Number(process.env.A11Y_PORT ?? 1444);

export default defineConfig({
  testDir: "e2e/a11y",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [["list"], ["github"]] : "list",
  use: {
    baseURL: `http://localhost:${port}`,
    ...devices["Desktop Chrome"],
  },
  webServer: {
    command: `bunx vite --port ${port} --strictPort`,
    url: `http://localhost:${port}/e2e/a11y/`,
    reuseExistingServer: !process.env.CI,
  },
});
