import { createApp } from 'vue';
import '@fontsource/alfa-slab-one';
import '@fontsource/im-fell-english';
import '@fontsource-variable/inter';
import '@fontsource-variable/jetbrains-mono';
import './assets/tokens.css';
import App from './App.vue';
import { backend, isTauriRuntime } from './composables/useBackend';

/** At most this many page errors go to the log per session, so a loop that keeps failing cannot fill it. */
const MAX_LOGGED_PAGE_ERRORS = 20;
const loggedPageErrors = new Set<string>();

/** Writes an error the page did not handle to the log file (once per distinct message). */
function logPageError(err: unknown, context?: string) {
  if (!isTauriRuntime() || loggedPageErrors.size >= MAX_LOGGED_PAGE_ERRORS) return;
  const error = err instanceof Error ? err : null;
  const message = error ? `${error.name}: ${error.message}` : String(err);
  if (loggedPageErrors.has(message)) return;
  loggedPageErrors.add(message);
  void backend.logPageError(message, error?.stack ?? null, context ?? null).catch(() => undefined);
}

// Native desktop WebView2 hardening: prevent browser-chrome leaks (Edge right-click menu & accidental Ctrl+R page reload)
if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
  window.addEventListener('contextmenu', (ev) => {
    const target = ev.target as HTMLElement | null;
    if (!target) return;
    // Allow native cut/copy/paste menu inside standard inputs & textareas; block Edge's "Back/Reload/Inspect" menu everywhere else
    const isTextInput =
      target.tagName === 'INPUT' ||
      target.tagName === 'TEXTAREA' ||
      target.isContentEditable ||
      Boolean(target.closest('.cm-content'));
    if (!isTextInput) {
      ev.preventDefault();
    }
  });

  window.addEventListener(
    'keydown',
    (ev) => {
      const k = ev.key.toLowerCase();
      // Block accidental Edge browser reload (Ctrl+R) or Print (Ctrl+P handled by IDE Quick Open)
      if ((ev.ctrlKey || ev.metaKey) && !ev.shiftKey && !ev.altKey && k === 'r') {
        ev.preventDefault();
      }
      // Block Edge browser zoom on Ctrl+= / Ctrl+- only if user didn't mean it? Keep Ctrl+0..+ working or let browser handle.
      // Block F3 browser find bar & F7 caret browsing popup in Edge WebView2
      if (k === 'f3' || k === 'f7') {
        ev.preventDefault();
      }
    },
    { capture: true }
  );
}

window.addEventListener('error', (ev) => logPageError(ev.error ?? ev.message));
window.addEventListener('unhandledrejection', (ev) => logPageError(ev.reason, 'a promise nobody waited on'));

const app = createApp(App);
app.config.errorHandler = (err, _instance, info) => {
  // Setting a handler stops Vue printing the error itself.
  console.error(err);
  logPageError(err, info);
};
app.mount('#app');
