<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { Command, FileCode2, Search } from 'lucide-vue-next';
import { ctxShort, ctxTitle } from '@/composables/useContextBadge';

export interface IdeCommand {
  id: string;
  label: string;
  category: string;
  shortcut?: string;
  run: () => void;
}

export interface QuickFileItem {
  name: string;
  path: string;
  relPath: string;
  context: string;
}

const props = defineProps<{
  open: boolean;
  mode: 'commands' | 'files';
  commands: IdeCommand[];
  files: QuickFileItem[];
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'open-file', path: string): void;
  (e: 'switch-mode', mode: 'commands' | 'files'): void;
}>();

const query = ref('');
const selectedIdx = ref(0);
const inputRef = ref<HTMLInputElement | null>(null);

watch(
  () => [props.open, props.mode],
  async ([isOpen]) => {
    if (isOpen) {
      query.value = '';
      selectedIdx.value = 0;
      await nextTick();
      inputRef.value?.focus();
    }
  }
);

const filteredCommands = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return props.commands;
  const terms = q.split(/\s+/);
  return props.commands.filter((c) => {
    const hay = `${c.category} ${c.label} ${c.shortcut ?? ''}`.toLowerCase();
    return terms.every((t) => hay.includes(t));
  });
});

const filteredFiles = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return props.files.slice(0, 60);
  const terms = q.split(/\s+/);
  return props.files
    .filter((f) => {
      const hay = `${f.name} ${f.relPath} ${f.context}`.toLowerCase();
      return terms.every((t) => hay.includes(t));
    })
    .slice(0, 60);
});

const activeCount = computed(() =>
  props.mode === 'commands' ? filteredCommands.value.length : filteredFiles.value.length
);

watch(query, () => {
  selectedIdx.value = 0;
});

function executeCurrent() {
  if (props.mode === 'commands') {
    const item = filteredCommands.value[selectedIdx.value];
    if (item) {
      emit('close');
      item.run();
    }
  } else {
    const item = filteredFiles.value[selectedIdx.value];
    if (item) {
      emit('close');
      emit('open-file', item.path);
    }
  }
}

function onKeydown(ev: KeyboardEvent) {
  if (ev.key === 'Escape') {
    ev.preventDefault();
    emit('close');
  } else if (ev.key === 'ArrowDown') {
    ev.preventDefault();
    if (activeCount.value > 0) {
      selectedIdx.value = (selectedIdx.value + 1) % activeCount.value;
    }
  } else if (ev.key === 'ArrowUp') {
    ev.preventDefault();
    if (activeCount.value > 0) {
      selectedIdx.value = (selectedIdx.value - 1 + activeCount.value) % activeCount.value;
    }
  } else if (ev.key === 'Enter') {
    ev.preventDefault();
    executeCurrent();
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="cp-backdrop" @mousedown.self="emit('close')">
      <div class="cp-modal" @keydown="onKeydown">
        <div class="cp-head">
          <Command v-if="mode === 'commands'" :size="15" class="cp-icon" />
          <Search v-else :size="15" class="cp-icon" />
          <input
            ref="inputRef"
            v-model="query"
            class="cp-input"
            :placeholder="
              mode === 'commands'
                ? 'Type a Scout IDE command (Format, Simulate, HMR, Theme, Agent)…'
                : 'Jump to any file in your RedM workspace (fxmanifest, client, server, ui)…'
            "
          />
          <div class="cp-tabs">
            <button
              :class="{ active: mode === 'commands' }"
              @click="emit('switch-mode', 'commands')"
            >
              Commands
            </button>
            <button
              :class="{ active: mode === 'files' }"
              @click="emit('switch-mode', 'files')"
            >
              Files ({{ files.length }})
            </button>
          </div>
        </div>

        <div class="cp-list">
          <template v-if="mode === 'commands'">
            <div v-if="filteredCommands.length === 0" class="cp-empty">
              No matching Scout IDE commands.
            </div>
            <button
              v-for="(cmd, idx) in filteredCommands"
              :key="cmd.id"
              class="cp-row"
              :class="{ active: idx === selectedIdx }"
              @mouseenter="selectedIdx = idx"
              @click="emit('close'); cmd.run()"
            >
              <div class="cp-left">
                <span class="cp-cat">{{ cmd.category }}</span>
                <span class="cp-label">{{ cmd.label }}</span>
              </div>
              <span v-if="cmd.shortcut" class="cp-kbd">{{ cmd.shortcut }}</span>
            </button>
          </template>

          <template v-else>
            <div v-if="filteredFiles.length === 0" class="cp-empty">
              {{ files.length === 0 ? 'Open a RedM server or resource folder first to quick-open files.' : 'No matching workspace files.' }}
            </div>
            <button
              v-for="(f, idx) in filteredFiles"
              :key="f.path"
              class="cp-row"
              :class="{ active: idx === selectedIdx }"
              @mouseenter="selectedIdx = idx"
              @click="emit('close'); emit('open-file', f.path)"
            >
              <div class="cp-left">
                <FileCode2 :size="13" class="cp-file-icon" />
                <span class="cp-label">{{ f.name }}</span>
                <span class="cp-rel">{{ f.relPath }}</span>
              </div>
              <span class="cp-badge" :title="ctxTitle(f.context)">{{ ctxShort(f.context) }}</span>
            </button>
          </template>
        </div>

        <div class="cp-foot">
          <span>↑↓ Navigate</span>
          <span>↵ Execute</span>
          <span>Esc Close</span>
          <span class="cp-right">Ctrl+Shift+P Commands · Ctrl+P Quick Open · Ctrl+K RedLookup</span>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.cp-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.56);
  display: flex;
  justify-content: center;
  align-items: flex-start;
  padding-top: 10vh;
  z-index: 2500;
}
.cp-modal {
  width: min(640px, 92vw);
  max-height: 70vh;
  display: flex;
  flex-direction: column;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  overflow: hidden;
}
.cp-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--line);
  background: var(--bar);
}
.cp-icon {
  color: var(--acc);
  flex-shrink: 0;
}
.cp-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 13.5px;
  outline: none;
}
.cp-tabs {
  display: flex;
  gap: 3px;
  padding: 2px;
  border-radius: 7px;
  background: var(--code);
  border: 1px solid var(--line);
}
.cp-tabs button {
  padding: 3px 8px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  cursor: pointer;
}
.cp-tabs button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
}
.cp-list {
  flex: 1;
  overflow-y: auto;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.cp-empty {
  padding: 24px 12px;
  text-align: center;
  color: var(--muted);
  font-size: 12.5px;
}
.cp-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  width: 100%;
  padding: 7px 10px;
  border: none;
  border-radius: 7px;
  background: transparent;
  color: var(--text);
  font-size: 12.5px;
  cursor: pointer;
  text-align: left;
}
.cp-row.active {
  background: var(--acc-soft);
  color: var(--text);
}
.cp-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  overflow: hidden;
}
.cp-cat {
  font-family: var(--mono);
  font-size: 10px;
  text-transform: uppercase;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--chip);
  color: var(--acc);
  flex-shrink: 0;
}
.cp-label {
  font-weight: 500;
  white-space: nowrap;
}
.cp-rel {
  font-family: var(--mono);
  font-size: 11px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cp-file-icon {
  color: var(--muted);
  flex-shrink: 0;
}
.cp-kbd,
.cp-badge {
  font-family: var(--mono);
  font-size: 10.5px;
  padding: 2px 6px;
  border-radius: 5px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--muted);
  flex-shrink: 0;
  text-transform: uppercase;
}
.cp-foot {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 7px 12px;
  border-top: 1px solid var(--line);
  background: var(--bar);
  font-family: var(--mono);
  font-size: 10.5px;
  color: var(--faint);
}
.cp-right {
  margin-left: auto;
}
</style>
