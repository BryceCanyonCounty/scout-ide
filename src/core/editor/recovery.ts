import { invoke } from '@tauri-apps/api/core';
import { watch, onBeforeUnmount, type Ref } from 'vue';
import { restoredBreakpoints } from './breakpoints';
import { documentSnapshot, restoreDocument } from './documents';
import { backend, isTauriRuntime } from '@/composables/useBackend';
import { studioDraft, recoverStudioDraft, filesSignature, hasUnsavedChanges } from '@/composables/useResourceProject';
import { askUser } from '@/composables/useConfirm';

interface DocumentTab {
  kind: string;
  id: string;
  name: string;
  path: string;
  context: string;
  savedContent: string;
  content: string;
  eol?: '\n' | '\r\n';
}
interface SavedTab extends DocumentTab {
  breakpoints?: number[];
  snapshot?: ReturnType<typeof documentSnapshot>;
}
interface Session {
  studio?: ReturnType<typeof studioDraft>;
  tabs: SavedTab[];
  active: string;
  split: string | null;
  root: string | null;
}
const scratch = (t: DocumentTab) => t.path.startsWith('playground/');

export function useRecovery<T extends DocumentTab>(
  tabs: Ref<T[]>,
  active: Ref<string>,
  split: Ref<string | null>,
  root: Ref<string | null>,
  points: Ref<Record<string, number[]>>,
  warn: (text: string) => void
) {
  let enabled = false;
  let timer: number | undefined;
  let writes = Promise.resolve();
  function persist(clean = false) {
    clearTimeout(timer);
    if (!enabled) return writes;
    const open = tabs.value.filter(
      (t) => t.kind === 'code' && (!scratch(t) || (!clean && t.savedContent !== t.content))
    );
    const session: Session = {
      studio: clean ? undefined : studioDraft(),
      root: root.value,
      active: active.value,
      split: split.value,
      tabs: open.map((t) => {
        const discard = clean && t.content !== t.savedContent;
        return {
          ...t,
          content: discard ? t.savedContent : t.content,
          breakpoints: discard ? undefined : points.value[t.path],
          snapshot: discard ? undefined : documentSnapshot(t.path),
        };
      }),
    };
    const json = JSON.stringify(session);
    writes = writes.catch(() => undefined).then(() => invoke<void>('save_recovery', { snapshot: json }));
    return writes;
  }
  function schedule() {
    if (!enabled) return;
    clearTimeout(timer);
    timer = window.setTimeout(() => void persist().catch((e) => warn(String(e))), 800);
  }
  watch([tabs, active, split, root, points, filesSignature], schedule, { deep: true });
  // Saving can change only the baseline. Retire the persisted draft immediately,
  // while retaining unsaved code tabs even if the user reloads before the debounce.
  watch(hasUnsavedChanges, (dirty) => {
    if (!dirty) void persist().catch((e) => warn(String(e)));
  });
  onBeforeUnmount(() => clearTimeout(timer));
  async function restore(reopen: boolean) {
    if (!isTauriRuntime()) return;
    const json = await invoke<string | null>('load_recovery');
    if (json) {
      const data: Session = JSON.parse(json);
      const dirty = data.tabs.filter((t) => t.content !== t.savedContent);
      const recover =
        (dirty.length || data.studio) &&
        (await askUser({
          title: 'Recover unsaved work?',
          message: `Scout found ${dirty.length} edited files${data.studio ? ' and a Studio draft for ' + data.studio.name : ''}. Reopen drafts without changing files on disk?`,
          buttons: [
            { id: 'discard', label: 'Discard drafts', kind: 'danger' },
            { id: 'recover', label: 'Recover', kind: 'primary' },
          ],
        })) !== 'discard';
      if (recover && data.studio) {
        if (data.root === root.value || data.studio.path) {
          if (!recoverStudioDraft(data.studio))
            throw Error('Unable to restore the Studio draft. Recovery data has been kept.');
          warn('Recovered the Studio draft. Open Resource Studio to review your changes.');
        } else if (recoverStudioDraft(data.studio)) {
          warn('Recovered an unbound Studio draft. Check the destination folder before saving it.');
        }
      }
      const same = reopen && data.root === root.value;
      const restored: T[] = [];
      for (const t of data.tabs) {
        const draft = recover && t.content !== t.savedContent;
        if (!draft && (!same || scratch(t))) continue;
        if (!draft) {
          const disk = await backend.readOptional(t.path).catch(() => null);
          if (disk == null) continue;
          const now = disk.replace(/\r\n/g, '\n');
          if (t.savedContent !== now || t.content !== t.savedContent) {
            t.snapshot = undefined;
            t.breakpoints = undefined;
          }
          t.savedContent = t.content = now;
          t.eol = disk.includes('\r\n') ? '\r\n' : '\n';
        }
        const lines = restoredBreakpoints(t.breakpoints, t.content);
        if (lines.length) points.value[t.path] = lines;
        delete t.breakpoints;
        restoreDocument(t.path, t.snapshot);
        delete t.snapshot;
        restored.push(t as unknown as T);
      }
      if (restored.length) {
        tabs.value = restored;
        active.value = restored.find((t) => t.id === data.active)?.id ?? restored[0].id;
        split.value = restored.find((t) => t.id === data.split)?.id ?? null;
      }
    }
    enabled = true;
    schedule();
  }
  return {
    restore,
    schedule,
    async close() {
      try {
        await persist(true);
        return true;
      } catch (e) {
        return (
          (await askUser({
            title: 'Could not save session',
            message: String(e),
            buttons: [
              { id: 'cancel', label: 'Stay', kind: 'primary' },
              { id: 'exit', label: 'Close anyway', kind: 'danger' },
            ],
          })) === 'exit'
        );
      }
    },
  };
}
