// Unit tests for the app's TypeScript. Run with `npm test`; CI runs it on every push.
// Reuses vite.config.ts, so the `@/` alias and the Vue plugin are the same as in the app.
import { defineConfig, mergeConfig } from 'vitest/config';
import viteConfig from './vite.config';

export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      include: ['src/**/*.test.ts'],
      // Plain Node by default. A test that needs `window` or `localStorage` asks for happy-dom itself.
      environment: 'node',
      restoreMocks: true,
    },
  })
);
