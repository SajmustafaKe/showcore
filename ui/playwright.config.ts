import { defineConfig } from "@playwright/test";

// Runs the real UI against a stubbed Tauri backend (e2e/stub.ts). No Rust needed.
export default defineConfig({
  testDir: "./e2e",
  use: { baseURL: "http://localhost:5199", viewport: { width: 1400, height: 900 }, trace: "retain-on-failure" },
  webServer: { command: "npx vite --port 5199 --strictPort", url: "http://localhost:5199", reuseExistingServer: true },
});
