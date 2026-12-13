<script setup lang="ts">
// A searchable model field: pick from the provider's live list, or type any ID by hand.
// Keyboard and screen-reader behaviour follows the standard editable combobox: focus stays
// in the text box, and the highlighted row is announced through aria-activedescendant.
import { computed, nextTick, ref, useId, watch } from 'vue';
import { Check, ChevronDown, RefreshCw } from 'lucide-vue-next';
import type { CloudModel } from '@/composables/useBackend';

const model = defineModel<string>({ required: true });

const props = defineProps<{
  options: CloudModel[];
  loading?: boolean;
  /** ID to pin at the top and mark as the suggested choice. */
  suggested?: string;
  placeholder?: string;
  /** `id` for the text box, so a `<label for>` outside this component can name it. */
  inputId?: string;
}>();

const emit = defineEmits<{ (e: 'open'): void }>();

const uid = useId();
const listId = `${uid}-list`;
const optionId = (index: number) => `${uid}-option-${index}`;

const open = ref(false);
/** What is in the box. It becomes the model when a row is picked, Enter is pressed, or the field is left. */
const text = ref(model.value);
/** True once the user has typed since opening; until then the full list shows. */
const typed = ref(false);
const highlight = ref(0);
const listEl = ref<HTMLElement | null>(null);
const inputEl = ref<HTMLInputElement | null>(null);

const ordered = computed(() => {
  const pinned = props.options.filter((o) => o.id === props.suggested);
  return [...pinned, ...props.options.filter((o) => o.id !== props.suggested)];
});

/** What the user typed since opening, or nothing while the box still shows the current model. */
const query = computed(() => (typed.value ? text.value.trim() : ''));

const visible = computed(() => {
  const q = query.value.toLowerCase();
  if (!q) return ordered.value;
  return ordered.value.filter((o) => o.id.toLowerCase().includes(q) || o.label.toLowerCase().includes(q));
});

/** The option whose ID is exactly what was typed (letter case aside). */
const exact = computed(() => {
  const q = query.value;
  if (!q) return undefined;
  return (
    ordered.value.find((o) => o.id === q) ?? ordered.value.find((o) => o.id.toLowerCase() === q.toLowerCase())
  );
});

/** Typed text that is not an ID in the list. It gets its own last row, so any ID can be used as typed. */
const customId = computed(() => (query.value && !exact.value ? query.value : ''));

const rowCount = computed(() => visible.value.length + (customId.value ? 1 : 0));
const activeOptionId = computed(() => (open.value && rowCount.value ? optionId(highlight.value) : undefined));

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

/** Close the list and show `value` in the box (the chosen model, unless a new one was just picked). */
function close(value = model.value) {
  open.value = false;
  typed.value = false;
  text.value = value;
}

function choose(id: string) {
  model.value = id;
  close(id);
}

function chooseRow(index: number) {
  const option = visible.value[index];
  if (option) choose(option.id);
  else if (customId.value) choose(customId.value);
  else close();
}

function scrollToHighlight() {
  nextTick(() => {
    listEl.value?.querySelector<HTMLElement>('.mp-row.highlight')?.scrollIntoView({ block: 'nearest' });
  });
}

function onInput(ev: Event) {
  text.value = (ev.target as HTMLInputElement).value;
  typed.value = true;
  if (!open.value) {
    open.value = true;
    emit('open');
  }
  // A complete ID wins over an earlier row that merely contains it, so Enter picks what was typed.
  const match = exact.value;
  highlight.value = match ? Math.max(0, visible.value.indexOf(match)) : 0;
  scrollToHighlight();
}

function onKey(ev: KeyboardEvent) {
  if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
    ev.preventDefault();
    if (!open.value) return show();
    const n = rowCount.value;
    if (!n) return;
    highlight.value = (highlight.value + (ev.key === 'ArrowDown' ? 1 : n - 1)) % n;
    scrollToHighlight();
  } else if (ev.key === 'Enter') {
    if (!open.value) return;
    ev.preventDefault();
    chooseRow(highlight.value);
  } else if (ev.key === 'Escape' && open.value) {
    // Esc drops a half-typed search and keeps the model that was already chosen.
    ev.preventDefault();
    ev.stopPropagation();
    close();
  }
}

/** Leaving the field keeps what was typed: what the box shows is what Scout will use. */
function leaveField() {
  const q = query.value;
  if (q) choose(exact.value?.id ?? q);
  else close();
}

function onBlur() {
  if (document.hasFocus()) return leaveField();
  // The whole window lost focus (Alt+Tab), not this field: leave the list as it is. When the
  // window comes back, focus normally returns to the box; if it went somewhere else, finish up.
  window.addEventListener(
    'focus',
    () =>
      setTimeout(() => {
        if (open.value && document.activeElement !== inputEl.value) leaveField();
      }),
    { once: true }
  );
}

watch(model, (next) => {
  if (!open.value) text.value = next;
});

watch(rowCount, (n) => {
  if (highlight.value >= n) highlight.value = 0;
});
</script>

<template>
  <div class="mp" :class="{ open }">
    <div class="mp-field">
      <input
        :id="inputId"
        ref="inputEl"
        :value="text"
        class="mp-input"
        role="combobox"
        aria-autocomplete="list"
        aria-haspopup="listbox"
        :aria-expanded="open"
        :aria-controls="open ? listId : undefined"
        :aria-activedescendant="activeOptionId"
        :aria-label="inputId ? undefined : 'Model'"
        spellcheck="false"
        autocomplete="off"
        :placeholder="placeholder ?? 'Choose a model'"
        @focus="show"
        @click="onClick"
        @input="onInput"
        @keydown="onKey"
        @blur="onBlur"
      />
      <RefreshCw v-if="loading" :size="13" class="mp-ico spin" role="img" aria-label="Loading models" />
      <ChevronDown v-else :size="14" class="mp-ico" aria-hidden="true" />
    </div>

    <div v-if="open" ref="listEl" class="mp-list" @mousedown.prevent>
      <div :id="listId" role="listbox" aria-label="Models" :aria-busy="loading || undefined">
        <div
          v-for="(o, i) in visible"
          :id="optionId(i)"
          :key="o.id"
          class="mp-row"
          role="option"
          :aria-selected="i === highlight"
          :class="{ highlight: i === highlight, selected: o.id === model }"
          @mouseenter="highlight = i"
          @click="choose(o.id)"
        >
          <span class="mp-main">
            <span class="mp-name">{{ o.label }}</span>
            <span v-if="o.label !== o.id" class="mp-id">{{ o.id }}</span>
          </span>
          <span v-if="o.id === suggested" class="mp-tag">Suggested</span>
          <span v-if="o.context" class="mp-ctx" :title="`Reads up to ${o.context.toLocaleString()} tokens at once`">
            {{ formatContext(o.context) }}
          </span>
          <Check v-if="o.id === model" :size="13" class="mp-check" role="img" aria-label="Current model" />
        </div>

        <div
          v-if="customId"
          :id="optionId(visible.length)"
          class="mp-row"
          role="option"
          :aria-selected="highlight === visible.length"
          :class="{ highlight: highlight === visible.length }"
          @mouseenter="highlight = visible.length"
          @click="choose(customId)"
        >
          <span class="mp-main">
            <span class="mp-name">Use <code>{{ customId }}</code> as typed</span>
            <span class="mp-hint">Not in the list. Scout sends this name exactly as written.</span>
          </span>
        </div>
      </div>

      <div v-if="!rowCount" class="mp-empty" role="status">
        <template v-if="loading">Loading models…</template>
        <template v-else>No models to show yet. You can type a model name by hand.</template>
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
}
.mp.open .mp-input {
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
  border-radius: 6px;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
/* The row Enter will pick. Marked by a bar as well as a tint, so it does not rely on color alone. */
.mp-row.highlight {
  background: var(--acc-soft);
  box-shadow: inset 2px 0 0 var(--acc);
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
.mp-name code {
  font-family: var(--mono);
  font-size: 12px;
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
.mp-hint {
  font-size: 11px;
  color: var(--muted);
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
.spin {
  animation: mp-spin 0.9s linear infinite;
}
@keyframes mp-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
