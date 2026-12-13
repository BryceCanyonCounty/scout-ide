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
  | 'checking' // only a check the user asked for; background checks never show this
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

/** The update on offer. It holds a resource in the backend, so it is closed when dropped. */
let pending: Update | null = null;
/** `pending` has been downloaded and only needs installing. */
let downloaded = false;
/** Which step the current error came from, so "Try Again" repeats that step and no other. */
let failedStep: 'check' | 'download' | 'install' = 'check';
/** Goes up with every check and every download, so an older check's late answer is dropped. */
let checkRun = 0;
let started = false;
let beforeInstall: (() => Promise<boolean>) | null = null;
/** The before-install question is on screen; a second "Restart Now" must not ask it twice. */
let askingBeforeInstall = false;

const FIRST_CHECK_DELAY_MS = 8_000;
const RECHECK_EVERY_MS = 4 * 60 * 60 * 1000;

function release(update: Update | null) {
  update?.close().catch(() => {});
}

/** Where to settle when nothing is in progress: on the update we hold, or on nothing. */
function restingStatus(): AppUpdateStatus {
  if (!pending) return 'idle';
  return downloaded ? 'ready' : 'available';
}

function fail(step: typeof failedStep, message: string) {
  failedStep = step;
  appUpdate.status = 'error';
  appUpdate.error = message;
  // A download or install can fail while the popup is closed. The user started it, so tell them.
  if (step !== 'check') appUpdate.promptOpen = true;
}

/** The user can see the update state right now, in the popup or on the Updates page. */
function onScreen() {
  return appUpdate.promptOpen || appUpdate.pageOpen;
}

/**
 * Installing restarts the app. Register a guard that settles unsaved work first: it resolves
 * true to go ahead, or false to call the restart off (the update stays ready for later).
 * Pass null to remove it.
 */
export function setBeforeAppUpdateInstall(guard: (() => Promise<boolean>) | null) {
  beforeInstall = guard;
}

/**
 * `quiet` is the background check. It never changes what is on screen except to offer a
 * version the user has not seen yet: no "checking" state, no errors, and it never takes
 * away a prompt the user is looking at.
 */
export async function checkForAppUpdate(quiet = false) {
  const status = appUpdate.status;
  if (status === 'downloading' || status === 'ready' || status === 'installing') {
    // Already holding an update: a manual check just brings the popup back.
    if (!quiet) appUpdate.promptOpen = true;
    return;
  }
  if (status === 'checking') return;
  // An error the user can see waits for their answer.
  if (quiet && status === 'error' && onScreen()) return;
  if (!isTauriRuntime()) {
    if (!quiet) fail('check', 'Updates are checked in the Scout IDE desktop app.');
    return;
  }

  const run = ++checkRun;
  if (!quiet) {
    appUpdate.status = 'checking';
    appUpdate.error = '';
  }
  const expected = appUpdate.status;
  /** Something else happened while we waited (a newer check, or the user started the download). */
  const superseded = () => run !== checkRun || appUpdate.status !== expected;

  let found: Update | null;
  try {
    found = await check({ timeout: 30_000 });
  } catch (err) {
    if (!superseded() && !quiet) fail('check', checkFailure(err));
    return;
  }
  if (superseded()) {
    release(found);
    return;
  }
  appUpdate.lastChecked = Date.now();

  if (found) {
    const isNew = found.version !== appUpdate.version;
    release(pending);
    pending = found;
    downloaded = false;
    appUpdate.version = found.version;
    appUpdate.notes = (found.body ?? '').trim();
    appUpdate.date = found.date ?? '';
    appUpdate.error = '';
    appUpdate.status = 'available';
    // The background check does not nag again about a version the user already put off.
    if (!quiet || isNew) appUpdate.promptOpen = true;
    return;
  }

  // Nothing newer. If the background check finds that an offer the user is looking at has
  // gone, leave the offer alone rather than pull it from under their cursor.
  if (quiet && expected === 'available' && onScreen()) return;
  release(pending);
  pending = null;
  downloaded = false;
  appUpdate.version = '';
  appUpdate.notes = '';
  appUpdate.date = '';
  appUpdate.error = '';
  appUpdate.status = 'current';
  appUpdate.promptOpen = false;
}

/** Download the update while the user keeps working. The popup comes back when it is ready. */
export async function downloadAppUpdate() {
  if (!pending || appUpdate.status !== 'available') return;
  const update = pending;
  checkRun++; // a background check still in flight must not swap out the update being downloaded
  appUpdate.status = 'downloading';
  appUpdate.error = '';
  appUpdate.received = 0;
  appUpdate.total = 0;
  appUpdate.promptOpen = true;
  try {
    await update.download((event) => {
      if (event.event === 'Started') appUpdate.total = event.data.contentLength ?? 0;
      else if (event.event === 'Progress') appUpdate.received += event.data.chunkLength;
    });
  } catch (err) {
    fail('download', `The update could not be downloaded. ${friendlyError(err)}`);
    return;
  }
  downloaded = true;
  appUpdate.status = 'ready';
  // The user may have closed the popup while it downloaded: tell them it is ready.
  appUpdate.promptOpen = true;
}

/**
 * Install what was downloaded. The app closes and comes back on the new version.
 * Every restart goes through here, so unsaved work is always settled first.
 */
export async function installAppUpdate() {
  if (!pending || appUpdate.status !== 'ready' || askingBeforeInstall) return;
  if (beforeInstall) {
    askingBeforeInstall = true;
    let goAhead = false;
    try {
      goAhead = await beforeInstall();
    } catch {
      goAhead = false; // if the question itself failed, do not restart over unsaved work
    } finally {
      askingBeforeInstall = false;
    }
    if (!goAhead || !pending || appUpdate.status !== 'ready') return;
  }
  appUpdate.status = 'installing';
  appUpdate.error = '';
  try {
    await pending.install();
    await relaunch();
  } catch (err) {
    fail('install', `The update could not be installed. ${friendlyError(err)}`);
  }
}

/** After an error: repeat the step that failed. */
export async function retryAppUpdate() {
  if (appUpdate.status !== 'error') return;
  if (failedStep === 'install' && pending && downloaded) {
    appUpdate.status = 'ready';
    appUpdate.error = '';
    await installAppUpdate();
  } else if (failedStep !== 'check' && pending) {
    appUpdate.status = 'available';
    await downloadAppUpdate();
  } else {
    await checkForAppUpdate();
  }
}

export function dismissAppUpdate() {
  appUpdate.promptOpen = false;
  if (appUpdate.status === 'error') {
    appUpdate.status = restingStatus();
    appUpdate.error = '';
  }
}

/**
 * What to say when a check fails. The updater's own text for a releases page it cannot read
 * ("Could not fetch a valid release JSON from the remote") covers no release published yet,
 * a page that cannot be reached, and being offline.
 */
function checkFailure(err: unknown): string {
  if (/valid release JSON/i.test(String((err as { message?: unknown })?.message ?? err))) {
    return 'Could not check for updates. Scout IDE could not reach its releases page, or no release has been published yet. Try again later.';
  }
  return `Could not check for updates. ${friendlyError(err)}`;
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
