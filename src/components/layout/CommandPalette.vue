<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { Command, FileCode2, Search } from 'lucide-vue-next';
import { ctxShort, ctxTitle } from '@/composables/useContextBadge';
import { getShortcutKeys } from '@/composables/useKeybindings';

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
const modalEl = ref<HTMLElement | null>(null);
const listEl = ref<HTMLElement | null>(null);
// What had the keyboard before the palette opened, so it can be handed back on close.
let returnFocusTo: HTMLElement | null = null;

function restoreFocus() {
  const el = returnFocusTo;
  returnFocusTo = null;
  if (el?.isConnected) el.focus({ preventScroll: true });
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      returnFocusTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    } else {
      // Closed with Escape, a click outside or by the parent. After a command or file is
      // chosen this is already empty, so focus the command moved is left alone.
      restoreFocus();
    }
  }
);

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

/** Id of the highlighted row, so a screen reader follows the arrow keys while typing stays in the box. */
const activeOptionId = computed(() =>
  activeCount.value > 0 ? `cp-option-${selectedIdx.value}` : undefined
);

const emptyText = computed(() => {
  if (props.mode === 'commands') return 'No commands match.';
  return props.files.length === 0
    ? 'Open your server folder first to find its files here.'
    : 'No files match.';
});

watch(query, () => {
  selectedIdx.value = 0;
});

function runCommand(cmd: IdeCommand) {
  // Hand the keyboard back first, so a command that moves focus itself wins.
  restoreFocus();
  emit('close');
  cmd.run();
}

function openFile(file: QuickFileItem) {
  restoreFocus();
  emit('close');
  emit('open-file', file.path);
}

function executeCurrent() {
  if (props.mode === 'commands') {
    const item = filteredCommands.value[selectedIdx.value];
    if (item) runCommand(item);
  } else {
    const item = filteredFiles.value[selectedIdx.value];
    if (item) openFile(item);
  }
}

async function moveSelection(delta: number) {
  if (activeCount.value === 0) return;
  selectedIdx.value = (selectedIdx.value + delta + activeCount.value) % activeCount.value;
  await nextTick();
  listEl.value?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
}

/** Tab and Shift+Tab stay inside the palette while it is open. */
function keepTabInside(ev: KeyboardEvent) {
  const stops = Array.from(
    modalEl.value?.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href]') ?? []
  ).filter((el) => el.tabIndex >= 0 && !el.hasAttribute('disabled'));
  ev.preventDefault();
  if (!stops.length) return;
  const at = stops.indexOf(document.activeElement as HTMLElement);
  const next = ev.shiftKey ? (at <= 0 ? stops.length - 1 : at - 1) : at === stops.length - 1 ? 0 : at + 1;
  stops[next].focus();
}

function onKeydown(ev: KeyboardEvent) {
  if (ev.key === 'Escape') {
    ev.preventDefault();
    ev.stopPropagation();
    emit('close');
  } else if (ev.key === 'Tab') {
    keepTabInside(ev);
  } else if (ev.key === 'ArrowDown') {
    ev.preventDefault();
    moveSelection(1);
  } else if (ev.key === 'ArrowUp') {
    ev.preventDefault();
    moveSelection(-1);
  } else if (ev.key === 'Enter') {
    // Enter on the Commands / Files switch presses that button, not the highlighted row.
    const target = ev.target as HTMLElement | null;
    if (target?.closest('.cp-tabs')) return;
    ev.preventDefault();
    executeCurrent();
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="cp-backdrop" @mousedown.self="emit('close')">
      <div
        ref="modalEl"
        class="cp-modal"
        role="dialog"
        aria-modal="true"
        :aria-label="mode === 'commands' ? 'Commands' : 'Open a file'"
        tabindex="-1"
        @keydown="onKeydown"
      >
        <div class="cp-head">
          <Command v-if="mode === 'commands'" :size="15" class="cp-icon" aria-hidden="true" />
          <Search v-else :size="15" class="cp-icon" aria-hidden="true" />
          <input
            ref="inputRef"
            v-model="query"
            class="cp-input"
            type="text"
            role="combobox"
            aria-expanded="true"
            aria-controls="cp-listbox"
            aria-autocomplete="list"
            :aria-activedescendant="activeOptionId"
            :aria-label="mode === 'commands' ? 'Search commands' : 'Search files by name'"
            autocomplete="off"
            spellcheck="false"
            :placeholder="mode === 'commands' ? 'Type a command…' : 'Type a file name…'"
          />
          <div class="cp-tabs" role="group" aria-label="What to search">
            <button
              type="button"
              :class="{ active: mode === 'commands' }"
              :aria-pressed="mode === 'commands'"
              @click="emit('switch-mode', 'commands')"
            >
              Commands
            </button>
            <button
              type="button"
              :class="{ active: mode === 'files' }"
              :aria-pressed="mode === 'files'"
              @click="emit('switch-mode', 'files')"
            >
              Files ({{ files.length }})
            </button>
          </div>
        </div>

        <div ref="listEl" class="cp-list">
          <div v-if="activeCount === 0" class="cp-empty" role="status">{{ emptyText }}</div>

          <div
            id="cp-listbox"
            class="cp-options"
            role="listbox"
            :aria-label="mode === 'commands' ? 'Commands' : 'Files'"
          >
            <template v-if="mode === 'commands'">
              <button
                v-for="(cmd, idx) in filteredCommands"
                :id="`cp-option-${idx}`"
                :key="cmd.id"
                type="button"
                class="cp-row"
                :class="{ active: idx === selectedIdx }"
                role="option"
                tabindex="-1"
                :aria-selected="idx === selectedIdx"
                @mouseenter="selectedIdx = idx"
                @click="runCommand(cmd)"
              >
                <div class="cp-left">
                  <span class="cp-cat">{{ cmd.category }}</span>
                  <span class="cp-label">{{ cmd.label }}</span>
                </div>
                <span v-if="cmd.shortcut" class="cp-kbd">{{ cmd.shortcut }}</span>
              </button>
            </template>

            <template v-else>
              <button
                v-for="(f, idx) in filteredFiles"
                :id="`cp-option-${idx}`"
                :key="f.path"
                type="button"
                class="cp-row"
                :class="{ active: idx === selectedIdx }"
                role="option"
                tabindex="-1"
                :aria-selected="idx === selectedIdx"
                @mouseenter="selectedIdx = idx"
                @click="openFile(f)"
              >
                <div class="cp-left">
                  <FileCode2 :size="13" class="cp-file-icon" aria-hidden="true" />
                  <span class="cp-label">{{ f.name }}</span>
                  <span class="cp-rel">{{ f.relPath }}</span>
                </div>
                <span class="cp-badge" :title="ctxTitle(f.context)">{{ ctxShort(f.context) }}</span>
              </button>
            </template>
          </div>
        </div>

        <div class="cp-foot">
          <span>Up and Down to move</span>
          <span>{{ mode === 'commands' ? 'Enter to run' : 'Enter to open' }}</span>
          <span>Esc to close</span>
          <span class="cp-right">
            {{ getShortcutKeys('commandPalette') }} commands · {{ getShortcutKeys('quickOpen') }} files ·
            {{ getShortcutKeys('redlookup') }} RedLookup
          </span>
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
/* The search box has no ring of its own: the whole header shows where the keyboard is. */
.cp-head:focus-within {
  box-shadow: inset 0 -2px 0 var(--acc);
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
.cp-tabs button:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.cp-list {
  flex: 1;
  overflow-y: auto;
  padding: 6px;
}
.cp-options {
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
  box-shadow: inset 2px 0 0 var(--acc);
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
  font-size: 10.5px;
  color: var(--faint);
}
.cp-right {
  margin-left: auto;
}
</style>
