import { ref, shallowRef } from 'vue';
import { backend, friendlyError, type CheckpointSummary } from './useBackend';

// The backend returns all folders together. Both history views and Scout use the
// same snapshot so restoring from a diff also retires the matching Undo buttons.
const items = shallowRef<CheckpointSummary[]>([]);
const loading = ref(false);
const error = ref('');
let version = 0;

export async function refreshCheckpoints() {
  const id = ++version;
  loading.value = true;
  error.value = '';
  try {
    const result = await backend.listCheckpoints();
    if (id === version) items.value = result;
  } catch (e) {
    if (id === version) error.value = friendlyError(e);
  } finally {
    if (id === version) loading.value = false;
  }
}

export function useCheckpointHistory() {
  return { items, loading, error, refresh: refreshCheckpoints };
}
