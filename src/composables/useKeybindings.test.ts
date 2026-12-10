// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest';

type Keybindings = typeof import('./useKeybindings');
const STORAGE_KEY = 'scout_ide_keybindings_v1';

/** Load a fresh copy of the module, as the app does on start. */
async function load(): Promise<Keybindings> {
  vi.resetModules();
  return import('./useKeybindings');
}

const key = (k: string, mods: Partial<Pick<KeyboardEvent, 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>> = {}) =>
  new KeyboardEvent('keydown', { key: k, ...mods });

beforeEach(() => {
  localStorage.clear();
});

describe('isSafeShortcut', () => {
  it.each([
    ['Ctrl+S', true],
    ['Alt+\\', true],
    ['Ctrl+Shift+P', true],
    ['F5', true],
    ['Shift+F12', true],
    ['ctrl+space', true],
    ['E', false],
    ['Shift+E', false],
    ['F13', false],
    ['Enter', false],
    ['', false],
  ])('%j is %s', async (combo, safe) => {
    const kb = await load();
    expect(kb.isSafeShortcut(combo)).toBe(safe);
  });
});

describe('eventToShortcutString', () => {
  it('names the keys in a fixed order', async () => {
    const kb = await load();
    expect(kb.eventToShortcutString(key('s', { ctrlKey: true }))).toBe('Ctrl+S');
    expect(kb.eventToShortcutString(key('P', { ctrlKey: true, shiftKey: true }))).toBe('Ctrl+Shift+P');
    expect(kb.eventToShortcutString(key('f', { shiftKey: true, altKey: true }))).toBe('Shift+Alt+F');
    expect(kb.eventToShortcutString(key('F5'))).toBe('F5');
    // The Windows key counts as Ctrl, as it does on a Mac keyboard.
    expect(kb.eventToShortcutString(key('k', { metaKey: true }))).toBe('Ctrl+K');
  });

  it('names the space bar, so it can be used in a shortcut', async () => {
    const kb = await load();
    const combo = kb.eventToShortcutString(key(' ', { ctrlKey: true }));
    expect(combo).toBe('Ctrl+Space');
    expect(kb.isSafeShortcut(combo!)).toBe(true);
  });

  it('waits for a real key when only a modifier is down', async () => {
    const kb = await load();
    for (const k of ['Control', 'Shift', 'Alt', 'Meta']) expect(kb.eventToShortcutString(key(k, { ctrlKey: true }))).toBeNull();
  });
});

describe('custom shortcuts', () => {
  it('uses the default until one is set, and remembers the change', async () => {
    const kb = await load();
    expect(kb.getShortcutKeys('save')).toBe('Ctrl+S');
    expect(kb.setShortcutKeys('save', 'Ctrl+Alt+S')).toBe(true);
    expect(kb.getShortcutKeys('save')).toBe('Ctrl+Alt+S');
    expect(kb.matchesShortcut(key('s', { ctrlKey: true, altKey: true }), 'save')).toBe(true);
    expect(kb.matchesShortcut(key('s', { ctrlKey: true }), 'save')).toBe(false);

    const again = await load();
    expect(again.getShortcutKeys('save')).toBe('Ctrl+Alt+S');
    again.resetShortcut('save');
    expect(again.getShortcutKeys('save')).toBe('Ctrl+S');
    expect((await load()).getShortcutKeys('save')).toBe('Ctrl+S');
  });

  it('refuses a shortcut that would fire during ordinary typing', async () => {
    const kb = await load();
    expect(kb.setShortcutKeys('save', 'E')).toBe(false);
    expect(kb.getShortcutKeys('save')).toBe('Ctrl+S');
    expect(localStorage.getItem(STORAGE_KEY)).toBeNull();
  });

  it('drops unusable saved shortcuts on start and repairs what is stored', async () => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ save: 'E', format: 'Ctrl+Alt+L', zenMode: 5 }));
    const kb = await load();
    expect(kb.getShortcutKeys('save')).toBe('Ctrl+S');
    expect(kb.getShortcutKeys('format')).toBe('Ctrl+Alt+L');
    expect(JSON.parse(localStorage.getItem(STORAGE_KEY)!)).toEqual({ format: 'Ctrl+Alt+L' });
  });

  it.each(['[1]', '"x"', '{broken'])('starts from the defaults when storage holds %s', async (raw) => {
    localStorage.setItem(STORAGE_KEY, raw);
    const kb = await load();
    expect(kb.getShortcutKeys('save')).toBe('Ctrl+S');
  });

  it('clears every change at once', async () => {
    const kb = await load();
    kb.setShortcutKeys('save', 'Ctrl+Alt+S');
    kb.setShortcutKeys('format', 'Ctrl+Alt+L');
    kb.resetAllShortcuts();
    expect(kb.keybindingOverrides).toEqual({});
    expect(localStorage.getItem(STORAGE_KEY)).toBe('{}');
  });
});

describe('shortcutClash', () => {
  it('names the command or editing key that already uses a combination', async () => {
    const kb = await load();
    expect(kb.shortcutClash('save', 'ctrl+p')).toBe('Go to File');
    expect(kb.shortcutClash('save', 'Ctrl+C')).toBe('Copy');
    expect(kb.shortcutClash('save', 'Ctrl+Y')).toBe('Redo');
    expect(kb.shortcutClash('save', 'Ctrl+Alt+S')).toBeNull();
    // A command may always go back to its own default.
    expect(kb.shortcutClash('save', 'Ctrl+S')).toBeNull();
  });

  it('follows a command to the keys it was moved to', async () => {
    const kb = await load();
    kb.setShortcutKeys('quickOpen', 'Ctrl+Alt+P');
    expect(kb.shortcutClash('save', 'Ctrl+P')).toBeNull();
    expect(kb.shortcutClash('save', 'Ctrl+Alt+P')).toBe('Go to File');
  });
});

describe('default shortcuts', () => {
  it('are all safe and all different', async () => {
    const kb = await load();
    const keys = kb.SHORTCUT_CATALOG.map((s) => s.defaultKeys.toLowerCase());
    expect(new Set(keys).size).toBe(keys.length);
    for (const s of kb.SHORTCUT_CATALOG) expect(kb.isSafeShortcut(s.defaultKeys), s.label).toBe(true);
  });

  it('never take one of the standard editing keys', async () => {
    const kb = await load();
    const editing = kb.BUILTIN_CANVAS_SHORTCUTS.flatMap((b) => b.keys.split(' / ').map((k) => [k.toLowerCase(), b.label] as const));
    for (const s of kb.SHORTCUT_CATALOG) {
      const taken = editing.find(([k]) => k === s.defaultKeys.toLowerCase());
      expect(taken?.[1], `${s.label} is on ${s.defaultKeys}`).toBeUndefined();
      expect(kb.shortcutClash(s.id, s.defaultKeys), s.label).toBeNull();
    }
  });

  it('leave Ctrl+Shift+Z to Redo', async () => {
    const kb = await load();
    const redo = new KeyboardEvent('keydown', { key: 'Z', ctrlKey: true, shiftKey: true });
    expect(kb.SHORTCUT_CATALOG.filter((s) => kb.matchesShortcut(redo, s.id))).toEqual([]);
    expect(kb.matchesShortcut(new KeyboardEvent('keydown', { key: 'F11' }), 'zenMode')).toBe(true);
    // Nobody can put a command back on it by hand either.
    expect(kb.shortcutClash('zenMode', 'Ctrl+Shift+Z')).toBe('Redo');
  });
});
