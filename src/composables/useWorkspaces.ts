import { reactive, ref } from 'vue';

export type WorkspaceKind = 'server' | 'resource' | 'folder';

export interface RecentWorkspace {
  path: string;
  name: string;
  kind: WorkspaceKind;
  lastOpened: number;
  pinned?: boolean;
}

const RECENT_KEY = 'scout-ide:recent-workspaces:v1';
const LAST_WS_KEY = 'scout-ide:last-workspace:v1';
const LINKED_SERVERS_KEY = 'scout-ide:linked-servers:v1';
const MAX_RECENT = 12;

function normKey(p: string): string {
  return p.trim().replace(/[\\/]+$/, '').toLowerCase();
}

export function friendlyWorkspaceName(path: string, fallback?: string): string {
  const parts = path.replace(/\\/g, '/').split('/').filter(Boolean);
  if (!parts.length) return fallback || path;
  const leaf = parts[parts.length - 1];
  if (
    (leaf.toLowerCase() === 'server-data' || leaf.toLowerCase().endsWith('.base')) &&
    parts.length >= 2
  ) {
    const parent = parts[parts.length - 2];
    const named = parent.toLowerCase() === 'txdata' && parts.length >= 3 ? parts[parts.length - 3] : parent;
    // A drive letter is not a name: C:\server-data stays "server-data".
    if (!/^[A-Za-z]:$/.test(named)) return named;
  }
  return leaf || fallback || path;
}

export function parentPathHint(path: string): string {
  const normalized = path.replace(/\\/g, '/').replace(/\/+$/, '');
  const idx = normalized.lastIndexOf('/');
  const parent = idx > 0 ? normalized.slice(0, idx) : normalized;
  return parent.replace(/^[A-Za-z]:\/Users\/[^/]+/i, '~');
}

function sortRecent(list: RecentWorkspace[]): RecentWorkspace[] {
  return [...list].sort((a, b) => {
    const pinDiff = (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0);
    if (pinDiff !== 0) return pinDiff;
    return b.lastOpened - a.lastOpened;
  });
}

function loadRecent(): RecentWorkspace[] {
  try {
    const raw = localStorage.getItem(RECENT_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return sortRecent(
      parsed.filter(
        (x): x is RecentWorkspace =>
          Boolean(x && typeof x.path === 'string' && typeof x.name === 'string')
      )
    ).slice(0, MAX_RECENT);
  } catch {
    return [];
  }
}

function saveRecent(list: RecentWorkspace[]) {
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch {
    // ignore storage errors
  }
}

export const recentWorkspaces = ref<RecentWorkspace[]>(loadRecent());

export function recordRecentWorkspace(path: string, kind: WorkspaceKind, label?: string) {
  const key = normKey(path);
  const existing = recentWorkspaces.value.find((w) => normKey(w.path) === key);
  const filtered = recentWorkspaces.value.filter((w) => normKey(w.path) !== key);
  const nextItem: RecentWorkspace = {
    path,
    name: label || friendlyWorkspaceName(path),
    kind,
    lastOpened: Date.now(),
    pinned: existing?.pinned ?? false,
  };
  const updated = sortRecent([nextItem, ...filtered]).slice(0, MAX_RECENT);
  recentWorkspaces.value = updated;
  saveRecent(updated);
}

export function togglePinWorkspace(path: string) {
  const key = normKey(path);
  const updated = sortRecent(
    recentWorkspaces.value.map((w) =>
      normKey(w.path) === key ? { ...w, pinned: !w.pinned } : w
    )
  );
  recentWorkspaces.value = updated;
  saveRecent(updated);
}

export function removeRecentWorkspace(path: string) {
  const key = normKey(path);
  const updated = recentWorkspaces.value.filter((w) => normKey(w.path) !== key);
  recentWorkspaces.value = updated;
  saveRecent(updated);
}

export function clearUnpinnedRecent() {
  const updated = recentWorkspaces.value.filter((w) => w.pinned);
  recentWorkspaces.value = updated;
  saveRecent(updated);
}

export function getLastWorkspacePath(): string | null {
  try {
    const v = localStorage.getItem(LAST_WS_KEY);
    return v && v.trim() ? v : null;
  } catch {
    return null;
  }
}

export function setLastWorkspacePath(path: string | null) {
  try {
    if (path && path.trim()) {
      localStorage.setItem(LAST_WS_KEY, path);
    } else {
      localStorage.removeItem(LAST_WS_KEY);
    }
  } catch {
    // ignore storage errors
  }
}

function loadLinkedServers(): Record<string, string> {
  try {
    const raw = localStorage.getItem(LINKED_SERVERS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed)
      ? (parsed as Record<string, string>)
      : {};
  } catch {
    return {};
  }
}

export const linkedServers = reactive<Record<string, string>>(loadLinkedServers());

function saveLinkedServers() {
  try {
    localStorage.setItem(LINKED_SERVERS_KEY, JSON.stringify(linkedServers));
  } catch {
    // ignore storage errors
  }
}

export function getLinkedServer(resourcePath: string | null): string | null {
  if (!resourcePath) return null;
  return linkedServers[normKey(resourcePath)] ?? null;
}

export function linkServerForResource(resourcePath: string, serverPath: string) {
  linkedServers[normKey(resourcePath)] = serverPath;
  saveLinkedServers();
}

export function unlinkServerForResource(resourcePath: string) {
  delete linkedServers[normKey(resourcePath)];
  saveLinkedServers();
}
