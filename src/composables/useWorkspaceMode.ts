import { computed, ref, watch } from 'vue';
import type { AgentTurnRequest } from './useBackend';

export type ScoutMode = NonNullable<AgentTurnRequest['execution_mode']>;

function modeKey(root: string | null | undefined) {
  if (!root) return null;
  const path = root.replace(/\\/g, '/').replace(/\/+$/, '');
  const windows = /^[a-z]:/i.test(path) || path.startsWith('//');
  return 'scout-ide:workspace-mode:v1:' + (windows ? path.toLowerCase() : path);
}

export function useWorkspaceMode(root: () => string | null | undefined) {
  const key = computed(() => modeKey(root()));
  const mode = ref<ScoutMode>('build');
  const storageError = ref(false);

  // Only explicit selections write preferences. Switching roots must never
  // copy Auto from the previous folder into the new one.
  watch(key, next => {
    mode.value = 'build';
    storageError.value = false;
    if (!next) return;
    try {
      const saved = localStorage.getItem(next);
      if (saved === 'plan' || saved === 'auto') mode.value = saved;
    } catch {
      storageError.value = true;
    }
  }, { immediate: true, flush: 'sync' });

  function selectMode(next: ScoutMode) {
    mode.value = next;
    if (!key.value) return;
    try {
      localStorage.setItem(key.value, next);
      storageError.value = false;
    } catch {
      storageError.value = true;
    }
  }
  return { mode, selectMode, storageError };
}
