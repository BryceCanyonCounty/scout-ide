import { onBeforeUnmount, watch, type Ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { isTauriRuntime } from '@/composables/useBackend';

export function useWorkspaceWatch(
  root: Ref<string | null>,
  changed: (paths: string[]) => Promise<void>,
  warn: (e: unknown) => void
) {
  if (!isTauriRuntime()) return;
  let off: UnlistenFn | undefined;
  let timer: number | undefined;
  const paths = new Set<string>();
  let chain = Promise.resolve();
  let disposed = false;
  function update(folder: string | null) {
    clearTimeout(timer);
    paths.clear();
    chain = chain
      .then(async () => {
        if (!off && !disposed) {
          off = await listen<[string, string[]]>('workspace-changed', ({ payload: [name, files] }) => {
            if (name !== root.value || disposed) return;
            for (const p of files) paths.add(p);
            clearTimeout(timer);
            timer = window.setTimeout(() => {
              const batch = [...paths];
              paths.clear();
              chain = chain
                .then(() => (name === root.value && !disposed ? changed(batch) : undefined))
                .catch(warn);
            }, 450);
          });
        }
        if (disposed) off?.();
        if (folder === root.value || disposed)
          await invoke('watch_workspace', { root: disposed ? null : folder });
      })
      .catch(warn);
  }
  watch(root, update);
  onBeforeUnmount(() => {
    disposed = true;
    update(null);
  });
}
