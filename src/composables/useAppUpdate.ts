// App updates: check, download in the background, then restart when the user says so.
//
// The download and the install are separate steps on purpose. Installing closes the app
// (on Windows the installer does it for us), so the user picks that moment; the download
// never interrupts them.

import { reactive } from 'vue';
import { getVersion } from '@tauri-apps/api/app';
import { relaunch } from '@tauri-apps/plugin-process';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { friendlyError, isTauriRuntime } from './useBackend';

export type AppUpdateStatus =
  | 'idle'
  | 'checking'
  | 'available' // a newer version exists, nothing downloaded yet
  | 'downloading'
  | 'ready' // downloaded and verified, waiting for a restart
  | 'installing'
  | 'current' // checked, already on the newest version
  | 'error';

export const appUpdate = reactive({
  currentVersion: '',
  status: 'idle' as AppUpdateStatus,
  /** The newer version on offer. */
  version: '',
  notes: '',
  date: '',
  received: 0,
  total: 0,
  error: '',
  /** The popup is showing. "Later" hides it until the next launch or a manual check. */
  promptOpen: false,
  /** The Updates page in Settings is on screen and shows the same thing, so the popup stays out of the way. */
  pageOpen: false,
  lastChecked: null as number | null,
});

let pending: Update | null = null;
let started = false;

const FIRST_CHECK_DELAY_MS = 8_000;
const RECHECK_EVERY_MS = 4 * 60 * 60 * 1000;

/** `quiet` is the background check: it never shows an error, only a found update. */
export async function checkForAppUpdate(quiet = false) {
  if (['checking', 'downloading', 'ready', 'installing'].includes(appUpdate.status)) {
    // Already busy or already holding an update: a manual check just brings the popup back.
    if (!quiet && appUpdate.status !== 'checking') appUpdate.promptOpen = true;
    return;
  }
  if (!isTauriRuntime()) {
    if (!quiet) {
      appUpdate.status = 'error';
      appUpdate.error = 'Updates are checked in the Scout IDE desktop app.';
    }
    return;
  }
  const before = appUpdate.status;
  appUpdate.status = 'checking';
  appUpdate.error = '';
  try {
    const found = await check({ timeout: 30_000 });
    appUpdate.lastChecked = Date.now();
    if (found) {
      const isNew = found.version !== appUpdate.version;
      pending = found;
      appUpdate.version = found.version;
      appUpdate.notes = (found.body ?? '').trim();
      appUpdate.date = found.date ?? '';
      appUpdate.status = 'available';
      // The background check does not nag again about a version the user already put off.
      if (!quiet || isNew) appUpdate.promptOpen = true;
    } else {
      pending = null;
      appUpdate.version = '';
      appUpdate.status = 'current';
    }
  } catch (err) {
    if (quiet) {
      appUpdate.status = before === 'available' ? 'available' : 'idle';
    } else {
      appUpdate.status = 'error';
      appUpdate.error = `Could not check for updates. ${friendlyError(err)}`;
    }
  }
}

/** Download the update while the user keeps working. */
export async function downloadAppUpdate() {
  if (!pending || appUpdate.status === 'downloading') return;
  appUpdate.status = 'downloading';
  appUpdate.error = '';
  appUpdate.received = 0;
  appUpdate.total = 0;
  appUpdate.promptOpen = true;
  try {
    await pending.download((event) => {
      if (event.event === 'Started') appUpdate.total = event.data.contentLength ?? 0;
      else if (event.event === 'Progress') appUpdate.received += event.data.chunkLength;
    });
    appUpdate.status = 'ready';
  } catch (err) {
    appUpdate.status = 'error';
    appUpdate.error = `The update could not be downloaded. ${friendlyError(err)}`;
  }
}

/** Install what was downloaded. The app closes and comes back on the new version. */
export async function installAppUpdate() {
  if (!pending || appUpdate.status !== 'ready') return;
  appUpdate.status = 'installing';
  try {
    await pending.install();
    await relaunch();
  } catch (err) {
    appUpdate.status = 'error';
    appUpdate.error = `The update could not be installed. ${friendlyError(err)}`;
  }
}

/** After an error: go back to the step that failed. */
export async function retryAppUpdate() {
  if (pending) {
    appUpdate.status = 'available';
    await downloadAppUpdate();
  } else {
    await checkForAppUpdate();
  }
}

export function dismissAppUpdate() {
  appUpdate.promptOpen = false;
  if (appUpdate.status === 'error') appUpdate.status = pending ? 'available' : 'idle';
}

/** Call once at launch: reads the version, then checks shortly after start and every few hours. */
export function startAppUpdateChecks() {
  if (started || !isTauriRuntime()) return;
  started = true;
  getVersion()
    .then((v) => (appUpdate.currentVersion = v))
    .catch(() => {});
  window.setTimeout(() => checkForAppUpdate(true), FIRST_CHECK_DELAY_MS);
  window.setInterval(() => checkForAppUpdate(true), RECHECK_EVERY_MS);
}
