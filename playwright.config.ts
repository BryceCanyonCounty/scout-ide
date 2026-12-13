import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: './tests/ui',
  outputDir: 'output/playwright/results',
  use: { baseURL: 'http://127.0.0.1:14992', channel: process.env.CI ? undefined : 'chrome' },
  webServer: { command: 'npm run preview -- --host 127.0.0.1 --port 14992 --strictPort', port: 14992 },
});
