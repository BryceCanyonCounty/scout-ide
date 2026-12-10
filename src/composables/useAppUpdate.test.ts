// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// The updater, the restart and the version all come from Tauri; the tests stand in for them.
const { check, relaunch, getVersion } = vi.hoisted(() => ({ check: vi.fn(), relaunch: vi.fn(), getVersion: vi.fn() }));
vi.mock('@tauri-apps/plugin-updater', () => ({ check }));
vi.mock('@tauri-apps/plugin-process', () => ({ relaunch }));
vi.mock('@tauri-apps/api/app', () => ({ getVersion }));

type AppUpdate = typeof import('./useAppUpdate');
type DownloadEvent = { event: 'Started'; data: { contentLength?: number } } | { event: 'Progress'; data: { chunkLength: number } } | { event: 'Finished' };

/** An update as the updater plugin hands it over. */
function update(version: string, body = 'Fixes') {
  return {
    version,
    body,
    date: '2026-12-10',
    download: vi.fn(async (onEvent: (e: DownloadEvent) => void) => {
      onEvent({ event: 'Started', data: { contentLength: 300 } });
      onEvent({ event: 'Progress', data: { chunkLength: 100 } });
      onEvent({ event: 'Progress', data: { chunkLength: 200 } });
      onEvent({ event: 'Finished' });
    }),
    install: vi.fn(async () => undefined),
    close: vi.fn(async () => undefined),
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** Load a fresh copy of the module, as the app does on start. */
async function load({ desktop = true } = {}): Promise<AppUpdate> {
  vi.resetModules();
  if (desktop) (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  else delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  return import('./useAppUpdate');
}

beforeEach(() => {
  vi.useFakeTimers();
  check.mockReset();
  relaunch.mockReset();
  getVersion.mockReset();
  getVersion.mockResolvedValue('0.1.0');
});

afterEach(() => {
  vi.useRealTimers();
});

describe('checking for an update', () => {
  it('says the app is current when there is nothing newer', async () => {
    const up = await load();
    check.mockResolvedValue(null);
    await up.checkForAppUpdate();
    expect(up.appUpdate).toMatchObject({ status: 'current', version: '', promptOpen: false, error: '' });
    expect(up.appUpdate.lastChecked).not.toBeNull();
  });

  it('offers a newer version with its notes', async () => {
    const up = await load();
    check.mockResolvedValue(update('0.2.0', '  Faster map  '));
    await up.checkForAppUpdate();
    expect(up.appUpdate).toMatchObject({ status: 'available', version: '0.2.0', notes: 'Faster map', promptOpen: true });
  });

  it('shows "checking" only for a check the user asked for', async () => {
    const up = await load();
    const answer = deferred<null>();
    check.mockReturnValue(answer.promise);
    const quiet = up.checkForAppUpdate(true);
    expect(up.appUpdate.status).toBe('idle');
    answer.resolve(null);
    await quiet;

    const second = deferred<null>();
    check.mockReturnValue(second.promise);
    const manual = up.checkForAppUpdate();
    expect(up.appUpdate.status).toBe('checking');
    // A second click while it is checking does not start another check.
    await up.checkForAppUpdate();
    expect(check).toHaveBeenCalledTimes(2);
    second.resolve(null);
    await manual;
  });

  it('does not nag again about a version the user already put off', async () => {
    const up = await load();
    const first = update('0.2.0');
    check.mockResolvedValue(first);
    await up.checkForAppUpdate(true);
    expect(up.appUpdate.promptOpen).toBe(true);
    up.dismissAppUpdate();

    check.mockResolvedValue(update('0.2.0'));
    await up.checkForAppUpdate(true);
    expect(up.appUpdate.promptOpen).toBe(false);
    // The older copy of the offer is handed back to the backend.
    expect(first.close).toHaveBeenCalledTimes(1);

    check.mockResolvedValue(update('0.3.0'));
    await up.checkForAppUpdate(true);
    expect(up.appUpdate).toMatchObject({ version: '0.3.0', promptOpen: true });
  });

  it('keeps a failed background check to itself, and explains a failed manual one', async () => {
    const up = await load();
    check.mockRejectedValue(new Error('Could not fetch a valid release JSON from the remote'));
    await up.checkForAppUpdate(true);
    expect(up.appUpdate).toMatchObject({ status: 'idle', error: '', promptOpen: false });

    await up.checkForAppUpdate();
    expect(up.appUpdate.status).toBe('error');
    expect(up.appUpdate.error).toMatch(/^Could not check for updates\. Scout IDE could not reach its releases page/);

    check.mockRejectedValue(new Error('Error: certificate has expired'));
    await up.retryAppUpdate();
    expect(up.appUpdate.error).toBe('Could not check for updates. certificate has expired');
  });

  it('keeps the offer when a later manual check fails', async () => {
    const up = await load();
    check.mockResolvedValue(update('0.2.0'));
    await up.checkForAppUpdate();
    check.mockRejectedValue(new Error('offline'));
    await up.checkForAppUpdate();
    expect(up.appUpdate.status).toBe('error');
    up.dismissAppUpdate();
    expect(up.appUpdate).toMatchObject({ status: 'available', version: '0.2.0', error: '', promptOpen: false });
  });

  it('leaves an offer the user is looking at alone when a background check finds it gone', async () => {
    const up = await load();
    check.mockResolvedValue(update('0.2.0'));
    await up.checkForAppUpdate();
    check.mockResolvedValue(null);
    await up.checkForAppUpdate(true);
    expect(up.appUpdate).toMatchObject({ status: 'available', version: '0.2.0' });

    up.dismissAppUpdate();
    await up.checkForAppUpdate(true);
    expect(up.appUpdate).toMatchObject({ status: 'current', version: '' });
  });

  it('only checks in the desktop app', async () => {
    const up = await load({ desktop: false });
    await up.checkForAppUpdate(true);
    expect(up.appUpdate.status).toBe('idle');
    await up.checkForAppUpdate();
    expect(up.appUpdate).toMatchObject({ status: 'error', error: 'Updates are checked in the Scout IDE desktop app.' });
    expect(check).not.toHaveBeenCalled();
  });
});

describe('downloading and installing', () => {
  /** An update on offer, ready to download. */
  async function offered(version = '0.2.0') {
    const up = await load();
    const offer = update(version);
    check.mockResolvedValue(offer);
    await up.checkForAppUpdate();
    return { up, offer };
  }

  it('downloads in the background, counts progress and says when it is ready', async () => {
    const { up, offer } = await offered();
    up.dismissAppUpdate();
    await up.downloadAppUpdate();
    expect(offer.download).toHaveBeenCalledTimes(1);
    expect(up.appUpdate).toMatchObject({ status: 'ready', received: 300, total: 300, promptOpen: true });
    expect(offer.install).not.toHaveBeenCalled();
  });

  it('does nothing when there is no update to download', async () => {
    const up = await load();
    await up.downloadAppUpdate();
    await up.installAppUpdate();
    expect(up.appUpdate.status).toBe('idle');
  });

  it('reports a failed download, even with the popup closed, and retries only the download', async () => {
    const { up, offer } = await offered();
    up.dismissAppUpdate();
    offer.download.mockRejectedValueOnce(new Error('connection reset'));
    await up.downloadAppUpdate();
    expect(up.appUpdate).toMatchObject({ status: 'error', error: 'The update could not be downloaded. connection reset', promptOpen: true });

    await up.retryAppUpdate();
    expect(offer.download).toHaveBeenCalledTimes(2);
    expect(check).toHaveBeenCalledTimes(1);
    expect(up.appUpdate.status).toBe('ready');
  });

  it('does not let a background check swap out the update being downloaded', async () => {
    const { up, offer } = await offered('0.2.0');
    const late = deferred<ReturnType<typeof update>>();
    check.mockReturnValue(late.promise);
    const background = up.checkForAppUpdate(true);
    await up.downloadAppUpdate();
    const newer = update('0.3.0');
    late.resolve(newer);
    await background;
    expect(newer.close).toHaveBeenCalledTimes(1);
    expect(up.appUpdate).toMatchObject({ status: 'ready', version: '0.2.0' });
    await up.installAppUpdate();
    expect(offer.install).toHaveBeenCalledTimes(1);
    expect(newer.install).not.toHaveBeenCalled();
  });

  it('brings the popup back, without checking again, when an update is already held', async () => {
    const { up } = await offered();
    await up.downloadAppUpdate();
    up.dismissAppUpdate();
    await up.checkForAppUpdate(true);
    expect(up.appUpdate.promptOpen).toBe(false);
    await up.checkForAppUpdate();
    expect(up.appUpdate).toMatchObject({ status: 'ready', promptOpen: true });
    expect(check).toHaveBeenCalledTimes(1);
  });

  it('installs and restarts', async () => {
    const { up, offer } = await offered();
    await up.downloadAppUpdate();
    await up.installAppUpdate();
    expect(offer.install).toHaveBeenCalledTimes(1);
    expect(relaunch).toHaveBeenCalledTimes(1);
    expect(up.appUpdate.status).toBe('installing');
  });

  it('settles unsaved work first, and calls the restart off when asked to', async () => {
    const { up, offer } = await offered();
    await up.downloadAppUpdate();
    const guard = vi.fn(async () => false);
    up.setBeforeAppUpdateInstall(guard);
    await up.installAppUpdate();
    expect(offer.install).not.toHaveBeenCalled();
    expect(up.appUpdate.status).toBe('ready');

    // If the question itself fails, the app does not restart over unsaved work.
    guard.mockRejectedValueOnce(new Error('dialog closed'));
    await up.installAppUpdate();
    expect(offer.install).not.toHaveBeenCalled();

    guard.mockResolvedValue(true);
    await up.installAppUpdate();
    expect(offer.install).toHaveBeenCalledTimes(1);
  });

  it('asks about unsaved work once when Restart is clicked twice', async () => {
    const { up, offer } = await offered();
    await up.downloadAppUpdate();
    const answer = deferred<boolean>();
    const guard = vi.fn(() => answer.promise);
    up.setBeforeAppUpdateInstall(guard);
    const first = up.installAppUpdate();
    await up.installAppUpdate();
    expect(guard).toHaveBeenCalledTimes(1);
    answer.resolve(true);
    await first;
    expect(offer.install).toHaveBeenCalledTimes(1);
  });

  it('reports a failed install and retries only the install', async () => {
    const { up, offer } = await offered();
    await up.downloadAppUpdate();
    offer.install.mockRejectedValueOnce(new Error('signature mismatch'));
    await up.installAppUpdate();
    expect(up.appUpdate).toMatchObject({ status: 'error', error: 'The update could not be installed. signature mismatch', promptOpen: true });
    up.dismissAppUpdate();
    expect(up.appUpdate.status).toBe('ready');

    offer.install.mockRejectedValueOnce(new Error('signature mismatch'));
    await up.installAppUpdate();
    await up.retryAppUpdate();
    expect(offer.download).toHaveBeenCalledTimes(1);
    expect(offer.install).toHaveBeenCalledTimes(3);
    expect(relaunch).toHaveBeenCalledTimes(1);
  });
});

describe('startAppUpdateChecks', () => {
  it('reads the version, then checks shortly after launch and every few hours', async () => {
    const up = await load();
    check.mockResolvedValue(null);
    up.startAppUpdateChecks();
    up.startAppUpdateChecks();
    await vi.advanceTimersByTimeAsync(0);
    expect(up.appUpdate.currentVersion).toBe('0.1.0');
    expect(check).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(8_000);
    expect(check).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(4 * 60 * 60 * 1000);
    expect(check).toHaveBeenCalledTimes(2);
    // Background checks never put "checking" or an error on screen.
    expect(up.appUpdate.status).toBe('current');
  });

  it('does nothing outside the desktop app', async () => {
    const up = await load({ desktop: false });
    up.startAppUpdateChecks();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(getVersion).not.toHaveBeenCalled();
    expect(check).not.toHaveBeenCalled();
  });
});
