import { invoke } from '@tauri-apps/api/core';
import { isTauriRuntime, type SessionSummary } from '@/composables/useBackend';

export interface ChatScope {
  workspaceRoot: string | null;
  scope: string;
  local: boolean;
}
export interface SavedTurn {
  prompt: string;
  reply: string;
  provider: string;
  mode: 'plan' | 'build' | 'auto';
  outcome?: string;
  checkpoints?: string[];
}

type Action =
  | { action: 'list'; search: string }
  | { action: 'open' | 'delete'; id: string }
  | { action: 'rename'; id: string; title: string }
  | ({ action: 'save'; id: string } & SavedTurn);

// The browser demo has no local database. Keep its chats in memory only.
const demo = new Map<string, Map<string, SessionSummary & { messages: SavedTurn[] }>>();
async function manage<T>(scope: ChatScope, action: Action): Promise<T | null> {
  if (isTauriRuntime()) return invoke('manage_chat', { ...scope, action });
  let rows = demo.get(scope.scope);
  if (!rows) demo.set(scope.scope, rows = new Map());
  if (action.action === 'list') {
    const query = action.search.toLowerCase();
    return [...rows.values()].filter(row => [row.preview, ...row.messages.flatMap(m => [m.prompt, m.reply])]
      .some(text => text.toLowerCase().includes(query))).sort((a,b) => b.updated_at.localeCompare(a.updated_at)) as T;
  }
  const row = rows.get(action.id);
  if (action.action === 'open') return (row?.messages ?? []) as T;
  if (action.action === 'delete') rows.delete(action.id);
  if (action.action === 'rename' && row) row.preview = action.title;
  if (action.action === 'save') {
    const messages = [...(row?.messages ?? []), action];
    rows.set(action.id, { id: action.id, preview: row?.preview ?? action.prompt.slice(0,90),
      updated_at: new Date().toISOString(), turns: messages.length, messages });
  }
  return true as T;
}

export const chats = {
  list: (scope: ChatScope, search: string) => manage<SessionSummary[]>(scope, { action: 'list', search }),
  open: (scope: ChatScope, id: string) => manage<SavedTurn[]>(scope, { action: 'open', id }),
  rename: (scope: ChatScope, id: string, title: string) => manage<number>(scope, { action: 'rename', id, title }),
  remove: (scope: ChatScope, id: string) => manage<number>(scope, { action: 'delete', id }),
  save: (scope: ChatScope, id: string, turn: SavedTurn) =>
    manage<boolean>(scope, { action: 'save', id, ...turn }),
};
