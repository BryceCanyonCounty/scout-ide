<script setup lang="ts">
import { defineAsyncComponent, computed, inject, ref, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import {
  backend,
  friendlyError,
  type WorkspaceAnalysis,
  type CheckpointSummary,
} from '@/composables/useBackend';
import { renameEdits, reviewKey, type Location } from '@/core/workspace/review';
import DebugReplay from './DebugReplay.vue';
import LiveDebugger from './LiveDebugger.vue';

const PluginManager = defineAsyncComponent(() => import('./PluginManager.vue'));
const TerminalPanel = defineAsyncComponent(() => import('./TerminalPanel.vue'));
const props = defineProps<{
  visible: boolean;
  serverRunning: boolean;
  root: string | null;
  analysis: WorkspaceAnalysis | null;
  file: { path: string; content: string } | null;
  position: { line: number; col: number };
  activity: string[];
  dirty: boolean;
  breaks: number[];
  action: { name: string };
}>();
const emit = defineEmits<{
  open: [path: string, line: number];
  inspect: [cp: CheckpointSummary];
  toggle: [];
  jump: [line: number];
  refresh: [];
  setup: [];
}>();
const review = inject(reviewKey)!;
const options = ['Symbols', 'History', 'Activity', 'Debug', 'Live Debug', 'Terminal', 'Plugins'];
const mode = ref('Symbols');
const query = ref('');
const status = ref('');
const history = ref<CheckpointSummary[]>([]);
const locations = ref<Location[]>([]);
const target = ref('');
const running = ref(false);
const shell = ref(0);
const results = computed(() =>
  (props.analysis?.symbols ?? []).filter((s) =>
    (s.name + ' ' + s.kind + ' ' + s.resource + ' ' + s.owner)
      .toLowerCase()
      .includes(query.value.trim().toLowerCase())
  )
);
const token = computed(() => {
  const text = props.file?.content.split('\n')[props.position.line - 1] ?? '';
  const pos = props.position.col - 1;
  return (text.slice(0, pos).match(/[\w]+$/)?.[0] ?? '') + (text.slice(pos).match(/^\w+/)?.[0] ?? '');
});
async function loadHistory() {
  try {
    const root = props.root?.replaceAll('\\', '/').toLowerCase().replace(/\/$/, '');
    history.value = (await backend.listCheckpoints()).filter(
      (cp) =>
        !cp.undone &&
        (!root ||
          cp.path
            .replaceAll('\\', '/')
            .toLowerCase()
            .startsWith(root + '/'))
    );
  } catch (e) {
    status.value = friendlyError(e);
  }
}
async function symbols(rename = false) {
  const root = props.root;
  const file = props.file;
  const old = token.value;
  const to = target.value.trim();
  if (!root || !file || !old) {
    status.value = 'Open a Lua file and put the cursor on an identifier.';
    return;
  }
  if (rename && props.dirty) {
    status.value = 'Save all open files before renaming.';
    return;
  }
  if (
    rename &&
    (!/^[a-zA-Z_]\w*$/.test(to) ||
      to === old ||
      /^(and|break|do|else|elseif|end|false|for|function|goto|if|in|local|nil|not|or|repeat|return|then|true|until|while)$/.test(
        to
      ))
  ) {
    status.value = 'Enter a different, valid Lua identifier.';
    return;
  }
  running.value = true;
  locations.value = [];
  status.value = 'Querying LuaLS…';
  try {
    const refs = await invoke<Location[]>('lua_symbols', {
      root,
      path: file.path,
      text: file.content,
      position: { line: props.position.line - 1, character: props.position.col - 1 },
      rename: rename ? to : null,
    });
    if (props.root !== root || props.file?.path !== file.path) return;
    status.value = `${refs.length} LuaLS matches for ${old}`;
    if (!rename) {
      locations.value = refs;
      return;
    }
    if (!refs.length) return;
    const edits = [];
    for (const path of new Set(refs.map((r) => r.path))) {
      edits.push(
        renameEdits(
          path,
          await backend.readFile(path),
          refs.filter((r) => r.path === path),
          old,
          to
        )
      );
    }
    const saved = await review(edits, root, `Rename ${old} to ${to}`);
    status.value = saved.length ? `Renamed in ${saved.length} files.` : 'Rename canceled.';
  } catch (e) {
    status.value = friendlyError(e);
  } finally {
    running.value = false;
  }
}
watch(
  () => props.root,
  () => {
    locations.value = [];
    shell.value = 0;
    history.value = [];
  }
);
watch([mode, () => props.visible, () => props.root], () => {
  if (!props.visible) return;
  status.value = '';
  if (mode.value === 'History') void loadHistory();
});
watch(
  () => props.action,
  ({ name }) => {
    mode.value = name === 'References' || name === 'Rename' ? 'Symbols' : name;
    if (name === 'References') void symbols();
    if (name === 'Terminal' && props.root) shell.value++;
  },
  { immediate: true }
);
</script>

<template>
  <section class="tools" aria-label="Workspace tools">
    <nav aria-label="Choose workspace tool">
      <button v-for="o in options" :key="o" :aria-pressed="mode === o" @click="mode = o">{{ o }}</button>
      <button v-if="mode === 'Terminal' && root" @click="shell++">
        {{ shell ? 'Restart' : 'Open' }} shell
      </button>
      <button v-if="mode === 'Terminal' && shell" @click="shell = 0">Stop shell</button>
    </nav>
    <TerminalPanel v-if="root && shell" v-show="mode === 'Terminal'" :key="shell" :root="root" />
    <div v-show="mode !== 'Terminal' || !shell" class="tool-content">
      <template v-if="mode === 'Terminal'"
        >Open a trusted workspace and select Open shell to start a local terminal.</template
      >
      <PluginManager v-if="mode === 'Plugins'" :root="root" :visible="visible" />
      <LiveDebugger
        v-show="mode === 'Live Debug'"
        :visible="visible && mode === 'Live Debug'"
        :root="root"
        :server-running="serverRunning"
        @setup="emit('setup')"
        @open="(path, line) => emit('open', path, line)"
      />
      <DebugReplay
        v-show="mode === 'Debug'"
        :file="file"
        :line="position.line"
        :breaks="breaks"
        @jump="emit('jump', $event)"
        @toggle="emit('toggle')"
      />
      <template v-if="mode === 'Symbols'">
        <div class="actions">
          <input v-model="query" placeholder="Filter indexed symbols" aria-label="Filter indexed symbols" />
          <button @click="emit('refresh')">Refresh</button>
          <button :disabled="running" @click="symbols()">Find references · {{ token || 'LuaLS' }}</button>
          <input
            v-model="target"
            aria-label="New Lua name"
            placeholder="New Lua name"
            @keydown.enter="!running && symbols(true)"
          />
          <button :disabled="running" @click="symbols(true)">Review rename</button>
        </div>
        <p v-for="fw in analysis?.frameworks" :key="fw.id">
          {{ fw.label }} · {{ fw.version_hint || 'version unknown' }}
        </p>
        <p v-if="!analysis">Open a resource or server folder to index its Lua and SQL files.</p>
      </template>
      <p v-if="status" role="status">{{ status }}</p>
      <template v-if="mode === 'Symbols'">
        <button
          v-for="(r, i) in locations"
          :key="i"
          class="row"
          @click="emit('open', r.path, r.range.start.line + 1)"
        >
          {{ r.path }} · {{ r.range.start.line + 1 }}
        </button>
        <p>{{ results.length }} indexed matches {{ results.length > 300 ? '· showing first 300' : '' }}</p>
        <button
          v-for="(s, i) in results.slice(0, 300)"
          :key="i"
          class="row"
          @click="emit('open', s.file_path, s.line)"
        >
          {{ s.kind }} · {{ s.name }} {{ s.detail }} · {{ s.owner }} · {{ s.resource }} · {{ s.file_path }}:{{
            s.line
          }}
        </button>
      </template>
      <template v-if="mode === 'History'">
        <button @click="loadHistory">Refresh history</button>
        <p v-if="!history.length">No restorable saves yet.</p>
        <button v-for="cp in history" :key="cp.id" class="row" @click="emit('inspect', cp)">
          {{ new Date(cp.timestamp).toLocaleString() }} · {{ cp.tool }} · {{ cp.path }}
        </button>
      </template>
      <template v-if="mode === 'Activity'">
        <p v-if="!activity.length">Workspace notifications will appear here.</p>
        <p v-for="(item, i) in activity" :key="i">{{ item }}</p>
      </template>
    </div>
  </section>
</template>
<style scoped>
.tools {
  display: flex;
  flex-direction: column;
  min-height: 0;
  flex: 1;
  font-size: 12px;
}
nav,
.actions {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
  align-items: center;
}
nav {
  padding: 5px 10px;
  border-bottom: 1px solid var(--line);
}
.tool-content {
  overflow: auto;
  padding: 8px 12px;
}
.tools :deep(button),
input {
  padding: 4px 8px;
  border: 1px solid var(--line);
  border-radius: 5px;
  color: inherit;
  background: transparent;
}
.tools :deep(button:hover),
button[aria-pressed='true'] {
  background: var(--hover, #ffffff12);
}
.tools button.row {
  display: block;
  width: 100%;
  text-align: left;
  border: none;
  overflow-wrap: anywhere;
}
p {
  margin: 6px 0;
}
</style>
