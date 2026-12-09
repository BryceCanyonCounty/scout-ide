import { reactive } from 'vue';

export type ShortcutActionId =
  | 'save'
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
  { id: 'save', category: 'Editing', label: 'Save Active File (with Auto-HMR)', defaultKeys: 'Ctrl+S' },
  { id: 'inlineEdit', category: 'Editing', label: 'Scout Inline AI Edit (Cursor-Style)', defaultKeys: 'Ctrl+I' },
  { id: 'format', category: 'Editing', label: 'Format Document (Lua / JSON)', defaultKeys: 'Shift+Alt+F' },
  { id: 'quickOpen', category: 'Navigation', label: 'Quick Open File in Workspace', defaultKeys: 'Ctrl+P' },
  { id: 'commandPalette', category: 'Navigation', label: 'Open Command Palette', defaultKeys: 'Ctrl+Shift+P' },
  { id: 'symbolOutline', category: 'Navigation', label: 'Go to Symbol in Active File', defaultKeys: 'Ctrl+Shift+O' },
  { id: 'globalSearch', category: 'Navigation', label: 'Global Search Across Workspace', defaultKeys: 'Ctrl+Shift+F' },
  { id: 'globalReplace', category: 'Navigation', label: 'Global Search & Replace', defaultKeys: 'Ctrl+Shift+H' },
  { id: 'redlookup', category: 'RedM Tools', label: 'Search RedLookup (29,967 Entries)', defaultKeys: 'Ctrl+K' },
  { id: 'simulate', category: 'RedM Tools', label: 'Simulate Lua + Live Resmon Profiler', defaultKeys: 'F5' },
  { id: 'worldMap', category: 'RedM Tools', label: 'Open RDR3 World Map & Blip Placer', defaultKeys: 'Ctrl+Shift+M' },
  { id: 'nuiStudio', category: 'RedM Tools', label: 'Open Visual NUI Studio', defaultKeys: 'Ctrl+Shift+U' },
  { id: 'flowStudio', category: 'RedM Tools', label: 'Open Visual Flow & SQL Studio (n8n)', defaultKeys: 'Ctrl+Shift+L' },
  { id: 'splitEditor', category: 'View', label: 'Toggle Side-by-Side Split Editor', defaultKeys: 'Ctrl+\\' },
  { id: 'visualDiff', category: 'View', label: 'Toggle Visual Diff Viewer', defaultKeys: 'Ctrl+Shift+D' },
  { id: 'zenMode', category: 'View', label: 'Toggle Zen Focus Mode', defaultKeys: 'Ctrl+Shift+Z' },
  { id: 'toggleSidebar', category: 'View', label: 'Toggle Explorer Sidebar', defaultKeys: 'Ctrl+B' },
  { id: 'toggleConsole', category: 'View', label: 'Toggle Bottom Console & Profiler', defaultKeys: 'Ctrl+J' },
  { id: 'openSettings', category: 'View', label: 'Open Settings Workbench', defaultKeys: 'Ctrl+,' },
];

// Native editor & NUI canvas built-ins displayed for reference in the Shortcut Editor
export const BUILTIN_CANVAS_SHORTCUTS = [
  { category: 'Code & NUI Canvas', label: 'Undo', keys: 'Ctrl+Z' },
  { category: 'Code & NUI Canvas', label: 'Redo', keys: 'Ctrl+Y / Ctrl+Shift+Z' },
  { category: 'Code & NUI Canvas', label: 'Copy Selection / Widget(s)', keys: 'Ctrl+C' },
  { category: 'Code & NUI Canvas', label: 'Cut Selection', keys: 'Ctrl+X' },
  { category: 'Code & NUI Canvas', label: 'Paste Selection / Widget(s)', keys: 'Ctrl+V' },
  { category: 'Code & NUI Canvas', label: 'Duplicate Line / Widget', keys: 'Ctrl+D' },
  { category: 'Visual NUI Canvas', label: 'Group Selected Widgets', keys: 'Ctrl+G' },
  { category: 'Visual NUI Canvas', label: 'Ungroup Selected Widgets', keys: 'Ctrl+Shift+G' },
  { category: 'Visual NUI Canvas', label: 'Multi-Select Widgets', keys: 'Shift+Click' },
  { category: 'Code Editor', label: 'Inline Scout AI Completion', keys: 'Alt+\\' },
];

const STORAGE_KEY = 'scout_ide_keybindings_v1';

function loadOverrides(): Partial<Record<ShortcutActionId, string>> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    return raw ? JSON.parse(raw) : {};
  } catch {
    return {};
  }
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

export function setShortcutKeys(id: ShortcutActionId, combo: string) {
  keybindingOverrides[id] = combo;
  persist();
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
  const normKey =
    k.length === 1
      ? k.toUpperCase()
      : k === ' '
        ? 'Space'
        : k;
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
