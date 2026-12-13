// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type Workspaces = typeof import('./useWorkspaces');
const RECENT_KEY = 'scout-ide:recent-workspaces:v1';

/** Load a fresh copy of the module, as the app does on start. */
async function load(): Promise<Workspaces> {
  vi.resetModules();
  return import('./useWorkspaces');
}

beforeEach(() => {
  localStorage.clear();
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-12-10T12:00:00Z'));
});

afterEach(() => {
  vi.useRealTimers();
});

describe('friendlyWorkspaceName', () => {
  it.each([
    ['C:\\RedM\\resources\\bcc-shop', 'bcc-shop'],
    ['C:/RedM/resources/bcc-shop/', 'bcc-shop'],
    // A txAdmin server is known by its own folder, not by "server-data" or its profile folder.
    ['C:\\Servers\\Frontier\\server-data', 'Frontier'],
    ['C:/Servers/Frontier/txData/RedM_ABC.base', 'Frontier'],
    // A drive letter is never used as the name.
    ['C:/txData/Recipe.base', 'Recipe.base'],
    ['C:\\server-data', 'server-data'],
    ['server-data', 'server-data'],
  ])('%s is shown as %s', async (path, name) => {
    const ws = await load();
    expect(ws.friendlyWorkspaceName(path)).toBe(name);
  });

  it('falls back when the path has no folder name', async () => {
    const ws = await load();
    expect(ws.friendlyWorkspaceName('', 'Untitled')).toBe('Untitled');
    expect(ws.friendlyWorkspaceName('/')).toBe('/');
  });
});

describe('parentPathHint', () => {
  it('shows the folder a workspace is in, with the home folder shortened', async () => {
    const ws = await load();
    const home = 'C:\\Users\\Sam';
    expect(ws.parentPathHint(home + '\\Dev\\bcc-shop')).toBe('~/Dev');
    expect(ws.parentPathHint('D:/Servers/Frontier/resources/')).toBe('D:/Servers/Frontier');
    expect(ws.parentPathHint('bcc-shop')).toBe('bcc-shop');
  });
});

describe('recent workspaces', () => {
  it('puts the newest first and lists a folder once, however its path is written', async () => {
    const ws = await load();
    ws.recordRecentWorkspace('C:\\RedM\\shop', 'resource');
    vi.advanceTimersByTime(1000);
    ws.recordRecentWorkspace('C:\\RedM\\bank', 'resource', 'The Bank');
    vi.advanceTimersByTime(1000);
    ws.recordRecentWorkspace('c:\\redm\\SHOP\\', 'resource');
    expect(ws.recentWorkspaces.value.map((w) => w.name)).toEqual(['SHOP', 'The Bank']);
    expect(JSON.parse(localStorage.getItem(RECENT_KEY)!)).toHaveLength(2);
  });

  it('keeps pinned folders on top, and keeps them pinned when opened again', async () => {
    const ws = await load();
    ws.recordRecentWorkspace('C:/a', 'folder');
    vi.advanceTimersByTime(1000);
    ws.recordRecentWorkspace('C:/b', 'folder');
    ws.togglePinWorkspace('C:/A/');
    expect(ws.recentWorkspaces.value.map((w) => w.path)).toEqual(['C:/a', 'C:/b']);
    vi.advanceTimersByTime(1000);
    ws.recordRecentWorkspace('C:/a', 'folder');
    expect(ws.recentWorkspaces.value[0]).toMatchObject({ path: 'C:/a', pinned: true });

    ws.clearUnpinnedRecent();
    expect(ws.recentWorkspaces.value.map((w) => w.path)).toEqual(['C:/a']);
    ws.togglePinWorkspace('C:/a');
    ws.removeRecentWorkspace('c:/A');
    expect(ws.recentWorkspaces.value).toEqual([]);
    expect(localStorage.getItem(RECENT_KEY)).toBe('[]');
  });

  it('remembers at most 12', async () => {
    const ws = await load();
    for (let i = 0; i < 20; i++) {
      ws.recordRecentWorkspace(`C:/res/${i}`, 'resource');
      vi.advanceTimersByTime(1000);
    }
    expect(ws.recentWorkspaces.value).toHaveLength(12);
    expect(ws.recentWorkspaces.value[0].path).toBe('C:/res/19');
    expect((await load()).recentWorkspaces.value).toHaveLength(12);
  });

  it('ignores stored entries it cannot use', async () => {
    localStorage.setItem(RECENT_KEY, JSON.stringify([null, 5, { path: 'C:/ok', name: 'ok', kind: 'folder', lastOpened: 1 }, { path: 7 }]));
    expect((await load()).recentWorkspaces.value.map((w) => w.path)).toEqual(['C:/ok']);
    localStorage.setItem(RECENT_KEY, '{"not":"a list"}');
    expect((await load()).recentWorkspaces.value).toEqual([]);
    localStorage.setItem(RECENT_KEY, '{broken');
    expect((await load()).recentWorkspaces.value).toEqual([]);
  });
});

describe('last workspace and linked servers', () => {
  it('remembers the last workspace until it is cleared', async () => {
    const ws = await load();
    expect(ws.getLastWorkspacePath()).toBeNull();
    ws.setLastWorkspacePath('C:/RedM/shop');
    expect(ws.getLastWorkspacePath()).toBe('C:/RedM/shop');
    ws.setLastWorkspacePath('   ');
    expect(ws.getLastWorkspacePath()).toBeNull();
  });

  it('links a script to its server by folder, however the path is written', async () => {
    const ws = await load();
    ws.linkServerForResource('C:\\RedM\\Shop\\', 'C:\\Servers\\Frontier');
    expect(ws.getLinkedServer('c:\\redm\\shop')).toBe('C:\\Servers\\Frontier');
    expect(ws.getLinkedServer(null)).toBeNull();
    expect((await load()).getLinkedServer('C:\\RedM\\Shop')).toBe('C:\\Servers\\Frontier');
    ws.unlinkServerForResource('C:\\RedM\\Shop');
    expect(ws.getLinkedServer('C:\\RedM\\Shop')).toBeNull();
  });
});
