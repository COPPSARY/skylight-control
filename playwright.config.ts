import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests/browser",
  workers: 1,
  use: {
    channel: "chrome",
    headless: true,
    viewport: { width: 1120, height: 760 },
  },
  webServer: [
    {
      command: "npm run dev",
      url: "http://127.0.0.1:1420",
      reuseExistingServer: true,
    },
    {
      command: "npm run site:dev",
      url: "http://127.0.0.1:1421",
      reuseExistingServer: true,
    },
  ],
});
