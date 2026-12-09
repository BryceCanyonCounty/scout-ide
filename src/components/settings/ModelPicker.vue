<script setup lang="ts">
// A searchable model field: pick from the provider's live list, or type any ID by hand.
import { computed, nextTick, ref, watch } from 'vue';
import { Check, ChevronDown, RefreshCw } from 'lucide-vue-next';
import type { CloudModel } from '@/composables/useBackend';

const model = defineModel<string>({ required: true });

const props = defineProps<{
  options: CloudModel[];
  loading?: boolean;
  /** ID to pin at the top and mark as the suggested choice. */
  suggested?: string;
  placeholder?: string;
}>();

const emit = defineEmits<{ (e: 'open'): void }>();

const open = ref(false);
/** What is in the box. Only becomes the model when a row is picked or Enter is pressed. */
const text = ref(model.value);
/** True once the user has typed since opening; until then the full list shows. */
const typed = ref(false);
const highlight = ref(0);
const listEl = ref<HTMLElement | null>(null);

const ordered = computed(() => {
  const pinned = props.options.filter((o) => o.id === props.suggested);
  return [...pinned, ...props.options.filter((o) => o.id !== props.suggested)];
});

const visible = computed(() => {
  const q = typed.value ? text.value.trim().toLowerCase() : '';
  if (!q) return ordered.value;
  return ordered.value.filter((o) => o.id.toLowerCase().includes(q) || o.label.toLowerCase().includes(q));
});

function formatContext(tokens?: number | null) {
  if (!tokens) return '';
  if (tokens >= 1_000_000) return `${Math.round(tokens / 100_000) / 10}M`;
  return `${Math.round(tokens / 1000)}K`;
}

function show(ev?: Event) {
  if (open.value) return;
  // Select what is there so typing searches instead of appending to the current model.
  (ev?.target as HTMLInputElement | undefined)?.select();
  open.value = true;
  typed.value = false;
  highlight.value = Math.max(0, visible.value.findIndex((o) => o.id === model.value));
  emit('open');
  scrollToHighlight();
}

/** A mouse click clears the selection made on focus, so select again until the user starts typing. */
function onClick(ev: MouseEvent) {
  if (!typed.value) (ev.target as HTMLInputElement).select();
  show();
}

/** Close and put the chosen model back in the box, dropping any half-typed search. */
function hide() {
  open.value = false;
  typed.value = false;
  text.value = model.value;
}

function choose(id: string) {
  model.value = id;
  hide();
}

function scrollToHighlight() {
  nextTick(() => {
    listEl.value?.querySelector<HTMLElement>('.mp-row.highlight')?.scrollIntoView({ block: 'nearest' });
  });
}

function onInput() {
  typed.value = true;
  open.value = true;
  highlight.value = 0;
}

function onKey(ev: KeyboardEvent) {
  if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
    ev.preventDefault();
    if (!open.value) return show();
    const n = visible.value.length;
    if (!n) return;
    highlight.value = (highlight.value + (ev.key === 'ArrowDown' ? 1 : n - 1)) % n;
    scrollToHighlight();
  } else if (ev.key === 'Enter') {
    if (!open.value) return;
    ev.preventDefault();
    const pick = visible.value[highlight.value];
    // Nothing matches what was typed: accept it as a hand-entered ID.
    if (pick) choose(pick.id);
    else if (text.value.trim()) choose(text.value.trim());
    else hide();
  } else if (ev.key === 'Escape' && open.value) {
    ev.preventDefault();
    hide();
  }
}

watch(model, (next) => {
  if (!open.value) text.value = next;
});

watch(
  () => visible.value.length,
  (n) => {
    if (highlight.value >= n) highlight.value = 0;
  }
);
</script>

<template>
  <div class="mp" :class="{ open }">
    <div class="mp-field">
      <input
        v-model="text"
        class="mp-input"
        role="combobox"
        aria-autocomplete="list"
        :aria-expanded="open"
        spellcheck="false"
        autocomplete="off"
        :placeholder="placeholder ?? 'Choose a model'"
        @focus="show"
        @click="onClick"
        @input="onInput"
        @keydown="onKey"
        @blur="hide"
      />
      <RefreshCw v-if="loading" :size="13" class="mp-ico spin" />
      <ChevronDown v-else :size="14" class="mp-ico" />
    </div>

    <div v-if="open" ref="listEl" class="mp-list" role="listbox" @mousedown.prevent>
      <button
        v-for="(o, i) in visible"
        :key="o.id"
        type="button"
        class="mp-row"
        role="option"
        :aria-selected="o.id === model"
        :class="{ highlight: i === highlight, selected: o.id === model }"
        @mouseenter="highlight = i"
        @click="choose(o.id)"
      >
        <span class="mp-main">
          <span class="mp-name">{{ o.label }}</span>
          <span v-if="o.label !== o.id" class="mp-id">{{ o.id }}</span>
        </span>
        <span v-if="o.id === suggested" class="mp-tag">Suggested</span>
        <span v-if="o.context" class="mp-ctx" :title="`${o.context.toLocaleString()} tokens of context`">
          {{ formatContext(o.context) }}
        </span>
        <Check v-if="o.id === model" :size="13" class="mp-check" />
      </button>

      <div v-if="!visible.length" class="mp-empty">
        <template v-if="loading">Loading models…</template>
        <template v-else-if="typed && text.trim()">
          No match in the list. Press Enter to use <code>{{ text.trim() }}</code> as typed.
        </template>
        <template v-else>No models to show yet. You can type a model ID by hand.</template>
      </div>
    </div>
  </div>
</template>

<style scoped>
.mp {
  position: relative;
}
.mp-field {
  position: relative;
  display: flex;
  align-items: center;
}
.mp-input {
  width: 100%;
  padding: 8px 30px 8px 10px;
  border-radius: 7px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--text);
  font-family: var(--mono);
  font-size: 12px;
  outline: none;
}
.mp.open .mp-input,
.mp-input:focus {
  border-color: var(--acc);
}
.mp-ico {
  position: absolute;
  right: 10px;
  color: var(--muted);
  pointer-events: none;
}
.mp-list {
  position: absolute;
  z-index: 30;
  top: calc(100% + 4px);
  left: 0;
  right: 0;
  max-height: 264px;
  overflow-y: auto;
  padding: 4px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.35);
}
.mp-row {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 6px 8px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.mp-row.highlight {
  background: var(--subtle);
}
.mp-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.mp-name {
  font-size: 12.5px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mp-row.selected .mp-name {
  color: var(--acc);
  font-weight: 600;
}
.mp-id {
  font-family: var(--mono);
  font-size: 10.5px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mp-tag,
.mp-ctx {
  flex-shrink: 0;
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 999px;
}
.mp-tag {
  background: var(--acc-soft);
  color: var(--acc);
}
.mp-ctx {
  font-family: var(--mono);
  background: var(--code);
  color: var(--muted);
}
.mp-check {
  flex-shrink: 0;
  color: var(--acc);
}
.mp-empty {
  padding: 10px 8px;
  font-size: 12px;
  color: var(--muted);
}
.mp-empty code {
  font-family: var(--mono);
  color: var(--text2);
}
.spin {
  animation: mp-spin 0.9s linear infinite;
}
@keyframes mp-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
