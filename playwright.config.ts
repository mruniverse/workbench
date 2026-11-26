import { defineConfig, devices } from "@playwright/test";

/**
 * Browser journeys run against the Vite dev server with the fixture adapter (no Tauri).
 * Playwright cannot drive the app's WKWebView; the packaged app has its own native smoke test.
 * The port is the one `tauri dev` uses: Vite allows one dev server per project, so a running
 * dev server is reused instead of starting a second one.
 */
const BASE_URL = "http://localhost:1420";

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  reporter: "list",
  use: {
    baseURL: BASE_URL,
    locale: "en-US",
    timezoneId: "UTC",
    trace: "retain-on-failure",
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 800 } },
    },
  ],
  webServer: {
    command: "npm run dev",
    url: BASE_URL,
    reuseExistingServer: true,
    timeout: 60_000,
  },
});
