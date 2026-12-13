import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import path from 'node:path';

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [vue()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, 'src'),
    },
  },
  optimizeDeps: { entries: ['index.html'] },
  // Keep the editor engine and UI runtime cacheable across app-only updates.
  // Language grammars and terminal support remain on-demand imports.
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          // The simulator and compiler share the same immutable source templates.
          if (id.includes('/src/core/studio/runtime/') && id.includes('?raw')) return 'studio-templates';
          if (/node_modules\/(?:luaparse|diff|ignore|fuse\.js)\//.test(id)) return 'source-tools';
          if (/node_modules\/(?:@codemirror\/(?:state|view|commands|language|autocomplete|search|lint)|@lezer\/(?:common|lr|highlight))\//.test(id))
            return 'editor-core';
          if (/node_modules\/(?:@vue|vue|lucide-vue-next)\//.test(id)) return 'ui-runtime';
        },
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ['**/src-tauri/**', '**/packages/slm-training/**'],
    },
  },
});
