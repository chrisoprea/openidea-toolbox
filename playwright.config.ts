import { defineConfig } from '@playwright/test'

// UI flows run against Vite + the in-memory mock backend (no Tauri). Smoke tests on a real
// Windows build attach over CDP separately (see README).
export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  use: { baseURL: 'http://localhost:1420', channel: 'chrome', viewport: { width: 420, height: 680 } },
  webServer: { command: 'pnpm dev', url: 'http://localhost:1420', reuseExistingServer: true, timeout: 60_000 },
})
