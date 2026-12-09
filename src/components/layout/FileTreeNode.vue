<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  ChevronRight,
  ChevronDown,
  Folder,
  FolderOpen,
  FileCode2,
  Image as ImageIcon,
  FilePlus,
  FolderPlus,
  Trash2,
} from 'lucide-vue-next';
import { backend, type FileNode } from '@/composables/useBackend';

const props = defineProps<{
  node: FileNode;
  activePath: string | null;
  depth?: number;
}>();

const emit = defineEmits<{
  (e: 'open-file', node: FileNode): void;
  (e: 'create-in', payload: { dirPath: string; kind: 'file' | 'folder' }): void;
  (e: 'delete-node', node: FileNode): void;
  (e: 'context-menu', payload: { x: number; y: number; node: FileNode }): void;
}>();

const expanded = ref((props.depth ?? 0) < 1 && props.node.is_dir && !!props.node.children?.length);
const children = ref<FileNode[]>(props.node.children ?? []);
const loading = ref(false);

const isImage = computed(() =>
  /\.(png|jpe?g|webp|gif|svg|ico|bmp)$/i.test(props.node.name)
);

async function handleClick() {
  if (!props.node.is_dir) {
    emit('open-file', props.node);
    return;
  }
  expanded.value = !expanded.value;
  if (expanded.value && children.value.length === 0) {
    loading.value = true;
    try {
      children.value = await backend.listDirectory(props.node.path, 2);
    } finally {
      loading.value = false;
    }
  }
}

function shortCtx(ctx?: string | null) {
  if (isImage.value) return 'IMG';
  switch (ctx) {
    case 'server': return 'SRV';
    case 'client': return 'CLI';
    case 'shared': return 'SHR';
    case 'manifest': return 'FXM';
    case 'nui': return 'NUI';
    case 'stream': return 'STR';
    case 'config': return 'CFG';
    case 'sql': return 'SQL';
    default: return '';
  }
}
</script>

<template>
  <div>
    <div
      class="tree-row"
      :class="{ active: activePath === node.path }"
      :style="{ paddingLeft: `${8 + (depth ?? 0) * 14}px` }"
      @click="handleClick"
      @contextmenu.prevent.stop="emit('context-menu', { x: $event.clientX, y: $event.clientY, node })"
    >
      <template v-if="node.is_dir">
        <ChevronDown v-if="expanded" :size="13" class="muted" />
        <ChevronRight v-else :size="13" class="muted" />
        <FolderOpen v-if="expanded" :size="14" class="folder-icon" />
        <Folder v-else :size="14" class="folder-icon" />
      </template>
      <template v-else>
        <span class="spacer"></span>
        <ImageIcon v-if="isImage" :size="13" class="img-icon" />
        <FileCode2 v-else :size="13" class="file-icon" />
      </template>

      <span class="tree-name">{{ node.name }}</span>

      <span class="row-actions" @click.stop>
        <button
          v-if="node.is_dir"
          class="act-btn"
          title="New File inside folder"
          @click="emit('create-in', { dirPath: node.path, kind: 'file' })"
        >
          <FilePlus :size="12" />
        </button>
        <button
          v-if="node.is_dir"
          class="act-btn"
          title="New Folder inside folder"
          @click="emit('create-in', { dirPath: node.path, kind: 'folder' })"
        >
          <FolderPlus :size="12" />
        </button>
        <button
          class="act-btn danger"
          title="Delete"
          @click="emit('delete-node', node)"
        >
          <Trash2 :size="12" />
        </button>
      </span>

      <span
        v-if="!node.is_dir && (isImage || node.context)"
        class="ctx-badge"
        :class="isImage ? 'ctx-nui' : `ctx-${node.context}`"
      >
        {{ shortCtx(node.context) }}
      </span>
    </div>

    <div v-if="expanded && node.is_dir">
      <div v-if="loading" class="tree-loading" :style="{ paddingLeft: `${26 + (depth ?? 0) * 14}px` }">
        loading…
      </div>
      <FileTreeNode
        v-for="child in children"
        :key="child.path"
        :node="child"
        :active-path="activePath"
        :depth="(depth ?? 0) + 1"
        @open-file="emit('open-file', $event)"
        @create-in="emit('create-in', $event)"
        @delete-node="emit('delete-node', $event)"
        @context-menu="emit('context-menu', $event)"
      />
    </div>
  </div>
</template>

<style scoped>
.tree-row {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 6px;
  padding-top: calc(var(--row-pad) - 3px);
  padding-bottom: calc(var(--row-pad) - 3px);
  padding-right: 6px;
  color: var(--text2);
  cursor: pointer;
  border-radius: 6px;
  font-size: 12.5px;
  user-select: none;
}
.tree-row:hover {
  background: var(--subtle);
  color: var(--text);
}
.tree-row.active {
  background: var(--acc-soft);
  color: var(--text);
}
.tree-name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row-actions {
  display: none;
  align-items: center;
  gap: 2px;
}
.tree-row:hover .row-actions {
  display: inline-flex;
}
.act-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border: none;
  border-radius: 4px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.act-btn:hover { background: var(--chip); color: var(--text); }
.act-btn.danger:hover { color: var(--err); }
.spacer { width: 13px; flex-shrink: 0; }
.muted { color: var(--faint); flex-shrink: 0; }
.folder-icon { color: var(--acc); opacity: 0.85; flex-shrink: 0; }
.file-icon { color: var(--muted); flex-shrink: 0; }
.img-icon { color: #caa8f5; flex-shrink: 0; }
.tree-loading { font-size: 11px; color: var(--faint); padding: 3px 0; }
</style>
