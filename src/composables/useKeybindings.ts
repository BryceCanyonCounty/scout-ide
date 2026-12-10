import { reactive } from 'vue';

export type ShortcutActionId =
  | 'save'
  | 'openFolder'
  | 'inlineEdit'
  | 'quickOpen'
  | 'commandPalette'
  | 'redlookup'
  | 'globalSearch'
  | 'globalReplace'
  | 'simulate'
  | 'format'
  | 'splitEditor'
  | 'visualDiff'
  | 'symbolOutline'
  | 'zenMode'
  | 'toggleSidebar'
  | 'toggleConsole'
  | 'worldMap'
  | 'nuiStudio'
  | 'flowStudio'
  | 'openSettings';

export interface ShortcutDef {
  id: ShortcutActionId;
  category: 'Navigation' | 'Editing' | 'RedM Tools' | 'View';
  label: string;
  defaultKeys: string;
}

export const SHORTCUT_CATALOG: ShortcutDef[] = [
  { id: 'save', category: 'Editing', label: 'Save File', defaultKeys: 'Ctrl+S' },
  { id: 'inlineEdit', category: 'Editing', label: 'Ask Scout to Edit the Selection', defaultKeys: 'Ctrl+I' },
  { id: 'format', category: 'Editing', label: 'Tidy Code', defaultKeys: 'Shift+Alt+F' },
  { id: 'openFolder', category: 'Navigation', label: 'Open Server or Script Folder', defaultKeys: 'Ctrl+O' },
  { id: 'quickOpen', category: 'Navigation', label: 'Go to File', defaultKeys: 'Ctrl+P' },
  { id: 'commandPalette', category: 'Navigation', label: 'Open Command Palette', defaultKeys: 'Ctrl+Shift+P' },
  { id: 'symbolOutline', category: 'Navigation', label: 'Go to Function in This File', defaultKeys: 'Ctrl+Shift+O' },
  { id: 'globalSearch', category: 'Navigation', label: 'Search All Files', defaultKeys: 'Ctrl+Shift+F' },
  { id: 'globalReplace', category: 'Navigation', label: 'Replace in All Files', defaultKeys: 'Ctrl+Shift+H' },
  { id: 'redlookup', category: 'RedM Tools', label: 'Search RedLookup', defaultKeys: 'Ctrl+K' },
  { id: 'simulate', category: 'RedM Tools', label: 'Run in Simulator', defaultKeys: 'F5' },
  { id: 'worldMap', category: 'RedM Tools', label: 'Open Map & Zones', defaultKeys: 'Ctrl+Shift+M' },
  { id: 'nuiStudio', category: 'RedM Tools', label: 'Open Interface', defaultKeys: 'Ctrl+Shift+U' },
  { id: 'flowStudio', category: 'RedM Tools', label: 'Open Logic', defaultKeys: 'Ctrl+Shift+L' },
  { id: 'splitEditor', category: 'View', label: 'Split Editor', defaultKeys: 'Ctrl+\\' },
  { id: 'visualDiff', category: 'View', label: 'Show Changes in This File', defaultKeys: 'Ctrl+Shift+D' },
  // Not Ctrl+Shift+Z: that is Redo. F11 is the usual key for hiding everything but the work.
  { id: 'zenMode', category: 'View', label: 'Focus Mode', defaultKeys: 'F11' },
  { id: 'toggleSidebar', category: 'View', label: 'Show or Hide the Side Panel', defaultKeys: 'Ctrl+B' },
  { id: 'toggleConsole', category: 'View', label: 'Show or Hide the Bottom Panel', defaultKeys: 'Ctrl+J' },
  { id: 'openSettings', category: 'View', label: 'Open Settings', defaultKeys: 'Ctrl+,' },
];

// Standard editing keys, shown for reference in Settings. They cannot be changed,
// and a custom shortcut may not take one of them over (see `shortcutClash`).
export const BUILTIN_CANVAS_SHORTCUTS = [
  { category: 'Editor & Interface', label: 'Undo', keys: 'Ctrl+Z' },
  { category: 'Editor & Interface', label: 'Redo', keys: 'Ctrl+Y / Ctrl+Shift+Z' },
  { category: 'Editor & Interface', label: 'Select All', keys: 'Ctrl+A' },
  { category: 'Editor & Interface', label: 'Copy', keys: 'Ctrl+C' },
  { category: 'Editor & Interface', label: 'Cut', keys: 'Ctrl+X' },
  { category: 'Editor & Interface', label: 'Paste', keys: 'Ctrl+V' },
  { category: 'Editor & Interface', label: 'Duplicate Line or Widget', keys: 'Ctrl+D' },
  { category: 'Interface', label: 'Group Selected Widgets', keys: 'Ctrl+G' },
  { category: 'Interface', label: 'Ungroup Selected Widgets', keys: 'Ctrl+Shift+G' },
  { category: 'Interface', label: 'Select Several Widgets', keys: 'Shift+Click' },
  { category: 'Code Editor', label: 'Suggest Next Lines', keys: 'Alt+\\' },
];

const STORAGE_KEY = 'scout_ide_keybindings_v1';

/**
 * True when this combination can never be ordinary typing: it has Ctrl or Alt, or its key
 * is F1 to F12. A bare letter (or Shift plus a letter) bound to a command would swallow
 * that letter everywhere in the app.
 */
export function isSafeShortcut(combo: string): boolean {
  const m = /^((?:(?:ctrl|shift|alt)\+)*)(.+)$/i.exec(combo.trim());
  if (!m) return false;
  const mods = m[1].toLowerCase();
  if (mods.includes('ctrl+') || mods.includes('alt+')) return true;
  return /^f([1-9]|1[0-2])$/i.test(m[2]);
}

function loadOverrides(): Partial<Record<ShortcutActionId, string>> {
  let stored: Record<string, unknown>;
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null');
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
    stored = parsed as Record<string, unknown>;
  } catch {
    return {};
  }
  // Drop anything that is not a usable binding. An earlier version could save a bare key
  // (for example Save on "E"), which then blocked that key everywhere, even after a restart.
  const kept: Record<string, string> = {};
  let repaired = false;
  for (const [id, combo] of Object.entries(stored)) {
    if (typeof combo === 'string' && isSafeShortcut(combo)) kept[id] = combo;
    else repaired = true;
  }
  if (repaired) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(kept));
    } catch {
      // ignore: the repaired set is still what this session uses
    }
  }
  return kept;
}

export const keybindingOverrides = reactive<Partial<Record<ShortcutActionId, string>>>(
  loadOverrides()
);

function persist() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(keybindingOverrides));
  } catch {
    // ignore
  }
}

export function getShortcutKeys(id: ShortcutActionId): string {
  const custom = keybindingOverrides[id];
  if (custom) return custom;
  return SHORTCUT_CATALOG.find((s) => s.id === id)?.defaultKeys ?? '';
}

/** Returns false, and changes nothing, when the combination would fire during ordinary typing. */
export function setShortcutKeys(id: ShortcutActionId, combo: string): boolean {
  if (!isSafeShortcut(combo)) return false;
  keybindingOverrides[id] = combo;
  persist();
  return true;
}

/**
 * The name of whatever already uses this combination, or null when it is free for `id`.
 * Checks the other commands and the standard editing keys. A command may always go back
 * to its own default.
 */
export function shortcutClash(id: ShortcutActionId, combo: string): string | null {
  const wanted = combo.toLowerCase();
  const other = SHORTCUT_CATALOG.find((s) => s.id !== id && getShortcutKeys(s.id).toLowerCase() === wanted);
  if (other) return other.label;
  const own = SHORTCUT_CATALOG.find((s) => s.id === id);
  if (own && own.defaultKeys.toLowerCase() === wanted) return null;
  const builtin = BUILTIN_CANVAS_SHORTCUTS.find((b) =>
    b.keys.split(' / ').some((k) => k.toLowerCase() === wanted)
  );
  return builtin ? builtin.label : null;
}

export function resetShortcut(id: ShortcutActionId) {
  delete keybindingOverrides[id];
  persist();
}

export function resetAllShortcuts() {
  for (const key of Object.keys(keybindingOverrides) as ShortcutActionId[]) {
    delete keybindingOverrides[key];
  }
  persist();
}

export function eventToShortcutString(ev: KeyboardEvent): string | null {
  const k = ev.key;
  if (['Control', 'Shift', 'Alt', 'Meta'].includes(k)) return null;
  const parts: string[] = [];
  if (ev.ctrlKey || ev.metaKey) parts.push('Ctrl');
  if (ev.shiftKey) parts.push('Shift');
  if (ev.altKey) parts.push('Alt');
  // The space bar reports ' ', which is one character long: name it before the letter case.
  const normKey = k === ' ' ? 'Space' : k.length === 1 ? k.toUpperCase() : k;
  parts.push(normKey);
  return parts.join('+');
}

export function matchesShortcut(ev: KeyboardEvent, id: ShortcutActionId): boolean {
  const target = getShortcutKeys(id);
  if (!target) return false;
  const pressed = eventToShortcutString(ev);
  if (!pressed) return false;
  return pressed.toLowerCase() === target.toLowerCase();
}
