import { EditorState, type EditorStateConfig } from '@codemirror/state';
import { historyField, isolateHistory } from '@codemirror/commands';
import type { EditorView } from '@codemirror/view';
import { invoke } from '@tauri-apps/api/core';
import { isTauriRuntime } from '@/composables/useBackend';

const fields = { history: historyField };
type Snapshot = { state: ReturnType<EditorState['toJSON']>; top: number; left: number };
const documents = new Map<string, Snapshot>();
const mounted = new Map<string, EditorView>();
export const keyOf = (path: string) => path.replace(/\\/g, '/').toLowerCase();

export function rememberDocument(path: string, view: EditorView) {
  const key = keyOf(path);
  documents.set(key, {
    state: view.state.toJSON(fields),
    top: view.scrollDOM.scrollTop,
    left: view.scrollDOM.scrollLeft,
  });
  if (mounted.get(key) === view) mounted.delete(key);
}

export function mountDocument(path: string, view: EditorView) {
  const key = keyOf(path);
  mounted.set(key, view);
  const saved = documents.get(key);
  if (saved) {
    view.scrollDOM.scrollTop = saved.top;
    view.scrollDOM.scrollLeft = saved.left;
  }
}

export function createDocument(path: string, text: string, config: EditorStateConfig) {
  const saved = documents.get(keyOf(path));
  if (saved) {
    try {
      const state = EditorState.fromJSON(saved.state, config, fields);
      if (state.doc.toString() === text) return state;
      // Reverting in the diff view or updating an inactive tab is a real undoable edit.
      return state.update({
        changes: { from: 0, to: state.doc.length, insert: text },
        annotations: isolateHistory.of('full'),
      }).state;
    } catch {
      documents.delete(keyOf(path));
    }
  }
  return EditorState.create({ ...config, doc: text });
}

export function forgetDocument(path: string) {
  documents.delete(keyOf(path));
  // Switching tabs keeps the unsaved buffer available for cross-file analysis.
  if (isTauriRuntime() && /\.lua$/i.test(path))
    void invoke('lua_close_document', { path }).catch(() => {});
}

export function documentSnapshot(path: string): Snapshot | undefined {
  const key = keyOf(path);
  const view = mounted.get(key);
  return view
    ? { state: view.state.toJSON(fields), top: view.scrollDOM.scrollTop, left: view.scrollDOM.scrollLeft }
    : documents.get(key);
}

export function restoreDocument(path: string, saved?: Snapshot) {
  if (saved) documents.set(keyOf(path), saved);
}
