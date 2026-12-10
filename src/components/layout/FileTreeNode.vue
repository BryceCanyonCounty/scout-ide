<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { TREE_DRAG_TYPE } from '@/composables/useScoutAttach';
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
import { ctxShort, ctxTitle, hasCtxBadge } from '@/composables/useContextBadge';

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
/** True once `children` holds a real listing of this folder (from the parent or from our own load). */
const loaded = ref(Array.isArray(props.node.children));
const loading = ref(false);
const loadFailed = ref(false);
/** Only the newest listing request may write its result. */
let loadToken = 0;

const isImage = computed(() =>
  /\.(png|jpe?g|webp|gif|svg|ico|bmp)$/i.test(props.node.name)
);
const isActive = computed(() => props.activePath === props.node.path);

/** Which badge to show: one of the set in useContextBadge, or none for folders and unknown types. */
const badgeContext = computed<string | null>(() => {
  if (props.node.is_dir) return null;
  if (isImage.value) return 'image';
  return hasCtxBadge(props.node.context) ? props.node.context : null;
});

async function loadChildren() {
  const token = ++loadToken;
  // Show "Loading…" only when there is nothing to show yet, so a refresh does not flicker.
  loading.value = children.value.length === 0;
  loadFailed.value = false;
  try {
    const listing = await backend.listDirectory(props.node.path, 2);
    if (token !== loadToken) return;
    children.value = listing;
    loaded.value = true;
  } catch {
    if (token !== loadToken) return;
    loadFailed.value = true;
  } finally {
    if (token === loadToken) loading.value = false;
  }
}

// The tree is refreshed by handing every node a new object. The component itself is reused (rows are
// keyed by path, which keeps folders open), so it has to pick the new contents up here:
//  - the new node carries a listing: show it;
//  - it does not (the folder was loaded on demand) and the folder is open: read it again;
//  - it does not and the folder is closed: read it the next time it is opened.
// Each child row gets its own new node from the listing above it, so this repeats down every open folder.
watch(
  () => props.node,
  (node) => {
    if (!node.is_dir) return;
    if (Array.isArray(node.children)) {
      loadToken++; // a listing from the parent is newer than any request still in flight
      loading.value = false;
      loadFailed.value = false;
      children.value = node.children;
      loaded.value = true;
    } else if (expanded.value) {
      void loadChildren();
    } else {
      loaded.value = false;
    }
  }
);

function toggleFolder() {
  expanded.value = !expanded.value;
  // Opening a folder always re-reads it, so closing and opening it is a way to refresh it.
  if (expanded.value) void loadChildren();
}

function activate() {
  if (props.node.is_dir) toggleFolder();
  else emit('open-file', props.node);
}

/** Move the keyboard focus to the row above or below, across every open folder. */
function focusNeighbour(from: HTMLElement, step: 1 | -1) {
  const tree = from.closest('[data-tree-depth="0"]')?.parentElement;
  if (!tree) return;
  const rows = Array.from(tree.querySelectorAll<HTMLElement>('button.tree-main'));
  rows[rows.indexOf(from) + step]?.focus();
}

// Enter and Space come for free from the button. Arrow keys work the way a file tree usually does.
function onRowKeydown(ev: KeyboardEvent) {
  const row = ev.currentTarget as HTMLElement;
  if (ev.key === 'ArrowDown') {
    ev.preventDefault();
    focusNeighbour(row, 1);
  } else if (ev.key === 'ArrowUp') {
    ev.preventDefault();
    focusNeighbour(row, -1);
  } else if (ev.key === 'ArrowRight' && props.node.is_dir && !expanded.value) {
    ev.preventDefault();
    toggleFolder();
  } else if (ev.key === 'ArrowLeft' && props.node.is_dir && expanded.value) {
    ev.preventDefault();
    toggleFolder();
  }
}

/** Rows can be dragged into the Scout chat box to attach them to the next message. */
function onRowDragStart(e: DragEvent) {
  if (!e.dataTransfer) return;
  e.dataTransfer.setData(TREE_DRAG_TYPE, JSON.stringify({ path: props.node.path, isDir: props.node.is_dir, name: props.node.name }));
  e.dataTransfer.effectAllowed = 'copy';
}
</script>

<template>
  <div :data-tree-depth="depth ?? 0">
    <div
      class="tree-row"
      :class="{ active: isActive }"
      :style="{ paddingLeft: `${8 + (depth ?? 0) * 14}px` }"
      draggable="true"
      @dragstart="onRowDragStart"
      @click="activate"
      @contextmenu.prevent.stop="emit('context-menu', { x: $event.clientX, y: $event.clientY, node })"
    >
      <!-- The row itself is a real button, so it can be reached and opened from the keyboard.
           Its click bubbles to the row, which also catches clicks on the indent. -->
      <button
        type="button"
        class="tree-main"
        :title="node.name"
        :aria-expanded="node.is_dir ? expanded : undefined"
        :aria-current="!node.is_dir && isActive ? 'true' : undefined"
        @keydown="onRowKeydown"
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
      </button>

      <span class="row-actions" @click.stop>
        <button
          v-if="node.is_dir"
          type="button"
          class="act-btn"
          title="New file in this folder"
          :aria-label="`New file in ${node.name}`"
          @click="emit('create-in', { dirPath: node.path, kind: 'file' })"
        >
          <FilePlus :size="12" />
        </button>
        <button
          v-if="node.is_dir"
          type="button"
          class="act-btn"
          title="New folder in this folder"
          :aria-label="`New folder in ${node.name}`"
          @click="emit('create-in', { dirPath: node.path, kind: 'folder' })"
        >
          <FolderPlus :size="12" />
        </button>
        <button
          type="button"
          class="act-btn danger"
          :title="`Delete ${node.name}`"
          :aria-label="`Delete ${node.name}`"
          @click="emit('delete-node', node)"
        >
          <Trash2 :size="12" />
        </button>
      </span>

      <span
        v-if="badgeContext"
        class="ctx-badge"
        :class="isImage ? 'ctx-nui' : `ctx-${badgeContext}`"
        :title="ctxTitle(badgeContext)"
      >
        {{ ctxShort(badgeContext) }}
      </span>
    </div>

    <div v-if="expanded && node.is_dir" role="group" :aria-label="`Inside ${node.name}`">
      <div
        v-if="loading"
        class="tree-note"
        role="status"
        :style="{ paddingLeft: `${26 + (depth ?? 0) * 14}px` }"
      >
        Loading…
      </div>
      <div
        v-else-if="loadFailed"
        class="tree-note"
        role="status"
        :style="{ paddingLeft: `${26 + (depth ?? 0) * 14}px` }"
      >
        Could not read this folder. Close and open it to try again.
      </div>
      <div
        v-else-if="loaded && children.length === 0"
        class="tree-note"
        :style="{ paddingLeft: `${26 + (depth ?? 0) * 14}px` }"
      >
        Empty folder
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
/* The button carries the row's height, so its focus ring frames the whole label */
.tree-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: calc(var(--row-pad) - 3px) 0;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.tree-main:active { transform: none; }
.tree-main:focus-visible,
.act-btn:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: -2px;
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
/* Shown on hover, and while the keyboard focus is anywhere in the row */
.tree-row:hover .row-actions,
.tree-row:focus-within .row-actions {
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
.tree-note { font-size: 11px; color: var(--faint); padding: 3px 6px 3px 0; }
</style>
