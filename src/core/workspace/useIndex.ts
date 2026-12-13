import { ref, shallowRef, type Ref } from 'vue';
import { backend, type FileNode, type WorkspaceAnalysis } from '@/composables/useBackend';
import type { QuickFileItem } from '@/components/layout/CommandPalette.vue';

export function useWorkspaceIndex(workspaceRoot: Ref<string | null>) {
  const fileTree = ref<FileNode[]>([]);
  const analysis = shallowRef<WorkspaceAnalysis | null>(null);
  const indexedQuickFiles = shallowRef<QuickFileItem[]>([]);
  const scanning = ref(false);
  let scanId = 0;

  async function refreshWorkspace() {
    const root = workspaceRoot.value;
    if (!root) return;
    const id = ++scanId;
    scanning.value = true;
    try {
      const [tree, ws, files] = await Promise.all([
        backend.listDirectory(root, 2),
        backend.scanWorkspace(root),
        backend.listWorkspaceFiles(root, 2500),
      ]);
      if (workspaceRoot.value !== root || id !== scanId) return;
      fileTree.value = tree;
      analysis.value = ws;
      indexedQuickFiles.value = files.map((f) => ({
        name: f.name,
        path: f.path,
        relPath: f.rel_path,
        context: f.context,
      }));
    } finally {
      if (scanId === id) scanning.value = false;
    }
  }

  function clearIndex() {
    scanId++;
    analysis.value = null;
    fileTree.value = [];
    indexedQuickFiles.value = [];
    scanning.value = false;
  }

  return { analysis, fileTree, indexedQuickFiles, scanning, refreshWorkspace, clearIndex };
}
