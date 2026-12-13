<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { Search, Copy, Check, CornerDownLeft, X } from 'lucide-vue-next';
import { referenceBusy, referenceError, referenceStats, refreshReferenceCatalog } from '@/composables/useReferenceCatalog';
import Scout from '@/components/scout/Scout.vue';
import { backend, formatSnippet, friendlyError, type RedLookupEntry } from '@/composables/useBackend';
import { prefs, type SnippetLang } from '@/composables/usePreferences';

const props = defineProps<{
  open: boolean;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'insert', text: string): void;
  (e: 'select', entry: RedLookupEntry): void;
}>();

const query = ref('');
const activeKind = ref<string>('all');
const results = ref<RedLookupEntry[]>([]);
const selectedIndex = ref(0);
const loading = ref(false);
// "Searching…" only shows when a search is slow, so it does not flash on every keystroke.
const showSearching = ref(false);
const searchError = ref<string | null>(null);
// How many entries RedLookup holds, or null while unknown. 0 means the data was never loaded.
const totalEntries = ref<number | null>(null);
const copyState = ref<'idle' | 'copied' | 'failed'>('idle');
const inputRef = ref<HTMLInputElement | null>(null);
const dialogEl = ref<HTMLElement | null>(null);
const listEl = ref<HTMLElement | null>(null);
// What had the keyboard before the palette opened, so it can be handed back on close.
let returnFocusTo: HTMLElement | null = null;

const kinds = [
  { id: 'all', label: 'All' },
  { id: 'native', label: 'Natives' },
  { id: 'object', label: 'Objects' },
  { id: 'ped', label: 'Peds' },
  { id: 'control', label: 'Controls' },
  { id: 'blip', label: 'Blips' },
  { id: 'vehicle', label: 'Vehicles' },
];

const LANG_NAMES: Record<SnippetLang, string> = {
  lua: 'Lua',
  invoke: 'InvokeNative',
  js: 'JavaScript',
  cs: 'C#',
};

const selectedEntry = computed(() => results.value[selectedIndex.value] ?? null);
const dataMissing = computed(() => totalEntries.value === 0);
const activeOptionId = computed(() =>
  selectedEntry.value ? `rl-option-${selectedIndex.value}` : undefined
);

let debounceTimer: number | null = null;
let searchingTimer: number | null = null;
let copyTimer: number | null = null;
let searchSeq = 0;

function restoreFocus() {
  const el = returnFocusTo;
  returnFocusTo = null;
  if (el?.isConnected) el.focus({ preventScroll: true });
}

async function runSearch() {
  const seq = ++searchSeq;
  loading.value = true;
  if (searchingTimer) window.clearTimeout(searchingTimer);
  searchingTimer = window.setTimeout(() => {
    if (seq === searchSeq && loading.value) showSearching.value = true;
  }, 350);
  try {
    const found = await backend.searchRedLookup(query.value, activeKind.value, undefined, 60);
    if (seq !== searchSeq) return; // a newer search has started
    results.value = found;
    selectedIndex.value = 0;
    searchError.value = null;
  } catch (err) {
    if (seq !== searchSeq) return;
    results.value = [];
    searchError.value = `Could not search RedLookup. ${friendlyError(err)}`;
  } finally {
    if (seq === searchSeq) {
      loading.value = false;
      showSearching.value = false;
      if (searchingTimer) window.clearTimeout(searchingTimer);
    }
  }
}

function getReference() {
  // The download control is disabled and then removed. Keep keyboard
  // navigation and Escape working throughout the request.
  inputRef.value?.focus();
  void refreshReferenceCatalog();
}

watch(referenceStats, (next) => {
  if (!next || !props.open) return;
  totalEntries.value = next.total;
  void runSearch();
});

async function checkDataLoaded() {
  try {
    totalEntries.value = (await backend.getRedLookupStats()).total;
  } catch {
    totalEntries.value = null; // unknown: fall back to the plain "no matches" text
  }
}

watch(
  () => props.open,
  async (isOpen) => {
    if (isOpen) {
      returnFocusTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      copyState.value = 'idle';
      await nextTick();
      inputRef.value?.focus();
      inputRef.value?.select();
      runSearch();
      checkDataLoaded();
    } else {
      // Closed with Escape, the close button, a click outside or by the parent. After an
      // entry is inserted this is already empty, so the editor keeps the keyboard.
      restoreFocus();
    }
  }
);

watch([query, activeKind], () => {
  if (!props.open) return;
  if (debounceTimer) window.clearTimeout(debounceTimer);
  debounceTimer = window.setTimeout(runSearch, 70);
});

watch(selectedEntry, () => {
  copyState.value = 'idle';
});

function displayName(entry: RedLookupEntry) {
  if (entry.kind === 'native' && prefs.nativeCase === 'pascal' && entry.camel_name) {
    return entry.camel_name;
  }
  return entry.name;
}

function primaryHash(entry: RedLookupEntry) {
  if (prefs.hashFormat === 'signed' && entry.hash_signed != null) return String(entry.hash_signed);
  if (prefs.hashFormat === 'unsigned' && entry.hash_unsigned != null) return String(entry.hash_unsigned);
  return entry.hash_hex;
}

async function moveSelection(to: number) {
  if (!results.value.length) return;
  selectedIndex.value = Math.min(Math.max(to, 0), results.value.length - 1);
  await nextTick();
  listEl.value?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
}

/** Tab and Shift+Tab stay inside the palette while it is open. */
function keepTabInside(ev: KeyboardEvent) {
  const stops = Array.from(
    dialogEl.value?.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href]') ?? []
  ).filter((el) => el.tabIndex >= 0 && !el.hasAttribute('disabled'));
  ev.preventDefault();
  if (!stops.length) return;
  const at = stops.indexOf(document.activeElement as HTMLElement);
  const next = ev.shiftKey ? (at <= 0 ? stops.length - 1 : at - 1) : at === stops.length - 1 ? 0 : at + 1;
  stops[next].focus();
}

function handleKeydown(ev: KeyboardEvent) {
  if (ev.key === 'Escape') {
    ev.preventDefault();
    ev.stopPropagation();
    emit('close');
  } else if (ev.key === 'Tab') {
    keepTabInside(ev);
  } else if (ev.key === 'ArrowDown') {
    ev.preventDefault();
    moveSelection(selectedIndex.value + 1);
  } else if (ev.key === 'ArrowUp') {
    ev.preventDefault();
    moveSelection(selectedIndex.value - 1);
  } else if (ev.key === 'Enter' && selectedEntry.value) {
    // Enter on a button (a filter, Copy Hash, Close) presses that button instead.
    const target = ev.target as HTMLElement | null;
    if (target instanceof HTMLButtonElement && target.getAttribute('role') !== 'option') return;
    ev.preventDefault();
    insertSelected();
  }
}

function insertSelected() {
  if (!selectedEntry.value) return;
  const snippet = formatSnippet(selectedEntry.value, prefs.snippetLang, prefs.nativeCase);
  // The editor gets the keyboard back before the text goes in.
  restoreFocus();
  emit('select', selectedEntry.value);
  emit('insert', snippet);
  emit('close');
}

function pickRow(idx: number) {
  selectedIndex.value = idx;
  insertSelected();
}

async function copyHash(entry: RedLookupEntry) {
  try {
    await navigator.clipboard.writeText(primaryHash(entry));
    copyState.value = 'copied';
  } catch {
    copyState.value = 'failed';
  }
  if (copyTimer) window.clearTimeout(copyTimer);
  copyTimer = window.setTimeout(() => (copyState.value = 'idle'), 1600);
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="palette-backdrop" @mousedown.self="emit('close')">
      <div
        ref="dialogEl"
        class="palette"
        role="dialog"
        aria-modal="true"
        aria-label="Search RedLookup"
        tabindex="-1"
        @keydown="handleKeydown"
      >
        <div class="palette-top">
          <Search :size="16" class="palette-icon" aria-hidden="true" />
          <input
            ref="inputRef"
            v-model="query"
            class="palette-input"
            type="text"
            role="combobox"
            aria-expanded="true"
            aria-controls="rl-listbox"
            aria-autocomplete="list"
            :aria-activedescendant="activeOptionId"
            aria-label="Search RedLookup"
            autocomplete="off"
            spellcheck="false"
            placeholder="Search natives, peds, objects, vehicles, controls and blips, or paste a hash"
          />
          <span class="kbd" aria-hidden="true">Esc</span>
          <button type="button" class="icon-btn" title="Close" aria-label="Close" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>

        <div class="palette-tabs" role="group" aria-label="Show only">
          <button
            v-for="k in kinds"
            :key="k.id"
            type="button"
            class="palette-tab"
            :class="{ active: activeKind === k.id }"
            :aria-pressed="activeKind === k.id"
            @click="activeKind = k.id"
          >
            {{ k.label }}
          </button>
        </div>

        <div class="palette-body">
          <div ref="listEl" class="palette-list" :aria-busy="loading">
            <div v-if="searchError" class="palette-empty" role="alert">
              <Scout :size="40" mood="lost" />
              <p class="empty-error">{{ searchError }}</p>
            </div>
            <div v-else-if="results.length === 0 && showSearching" class="palette-empty" role="status">
              <Scout :size="36" mood="fetching" />
              <p class="fell">Searching…</p>
            </div>
            <div v-else-if="results.length === 0 && !loading && dataMissing" class="palette-empty" role="status">
              <Scout :size="40" mood="lost" />
              <p class="fell">Get RedLookup on this PC</p>
              <span class="muted">
                Download the reference from redlookup.com once to search offline.
                Your code and searches stay here.
              </span>
              <button class="get-data" type="button" :disabled="!!referenceBusy" @click="getReference">
                {{ referenceBusy ? 'Preparing reference…' : referenceError ? 'Retry download' : 'Download reference' }}
              </button>
              <span v-if="referenceError" class="empty-error" role="alert">{{ referenceError }}</span>
              <span class="muted">For a local folder, open Settings and choose RedLookup Data.</span>
            </div>
            <div v-else-if="results.length === 0 && !loading" class="palette-empty" role="status">
              <Scout :size="40" mood="lost" />
              <p class="fell">No matches.</p>
              <span class="muted">Try fewer letters, or paste a hash.</span>
            </div>

            <div id="rl-listbox" class="palette-options" role="listbox" aria-label="Results">
              <button
                v-for="(item, idx) in results"
                :id="`rl-option-${idx}`"
                :key="item.id"
                type="button"
                class="palette-row"
                :class="{ selected: idx === selectedIndex }"
                role="option"
                tabindex="-1"
                :aria-selected="idx === selectedIndex"
                @mouseenter="selectedIndex = idx"
                @click="pickRow(idx)"
              >
                <span class="kind-pill" :class="`kind-${item.kind}`">{{ item.kind }}</span>
                <span class="row-name">{{ displayName(item) }}</span>
                <span v-if="item.key_hint" class="kbd">{{ item.key_hint }}</span>
                <span v-else-if="item.namespace" class="row-ns">{{ item.namespace }}</span>
                <span class="row-hash">{{ primaryHash(item) }}</span>
              </button>
            </div>
          </div>

          <div v-if="selectedEntry" class="palette-preview">
            <div class="preview-head">
              <span class="kind-pill" :class="`kind-${selectedEntry.kind}`">{{ selectedEntry.kind }}</span>
              <span v-if="selectedEntry.namespace" class="muted mono">{{ selectedEntry.namespace }}</span>
              <span v-if="selectedEntry.apiset" class="ctx-badge" :class="`ctx-${selectedEntry.apiset}`">
                {{ selectedEntry.apiset }}
              </span>
            </div>
            <h3 class="preview-title">{{ displayName(selectedEntry) }}</h3>

            <div class="hash-grid">
              <div class="hash-row">
                <span class="muted">Hash</span>
                <code class="mono">{{ selectedEntry.hash_hex }}</code>
              </div>
              <div v-if="selectedEntry.hash_signed != null" class="hash-row">
                <span class="muted">Signed hash</span>
                <code class="mono">{{ selectedEntry.hash_signed }}</code>
              </div>
              <div v-if="selectedEntry.key_hint" class="hash-row">
                <span class="muted">Default key</span>
                <span class="kbd">{{ selectedEntry.key_hint }}</span>
              </div>
            </div>

            <p v-if="selectedEntry.description" class="preview-desc">
              {{ selectedEntry.description }}
            </p>

            <div class="snippet-box">
              <div class="snippet-head">
                <span class="muted">Code to insert ({{ LANG_NAMES[prefs.snippetLang] ?? prefs.snippetLang }})</span>
              </div>
              <pre class="snippet-code">{{ formatSnippet(selectedEntry, prefs.snippetLang, prefs.nativeCase) }}</pre>
            </div>

            <div class="preview-actions">
              <button type="button" class="btn-primary" @click="insertSelected">
                <CornerDownLeft :size="14" aria-hidden="true" /> Insert at Cursor
              </button>
              <button type="button" class="btn-ghost" @click="copyHash(selectedEntry)">
                <Check v-if="copyState === 'copied'" :size="14" class="ok" aria-hidden="true" />
                <Copy v-else :size="14" aria-hidden="true" />
                {{ copyState === 'copied' ? 'Copied' : 'Copy Hash' }}
              </button>
              <span class="copy-note" role="status">
                {{
                  copyState === 'copied'
                    ? 'Hash copied.'
                    : copyState === 'failed'
                      ? 'Could not copy. Select the hash above and press Ctrl+C.'
                      : ''
                }}
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.palette-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.62);
  backdrop-filter: blur(4px);
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding-top: 8vh;
  z-index: 1000;
}
.palette {
  width: min(920px, 92vw);
  max-height: 76vh;
  background: var(--surface);
  border: 1px solid var(--line2);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.palette-top {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 16px;
  border-bottom: 1px solid var(--line);
  background: var(--bar);
}
/* The search box has no ring of its own: the whole bar shows where the keyboard is. */
.palette-top:focus-within {
  box-shadow: inset 0 -2px 0 var(--acc);
}
.palette-icon {
  color: var(--acc);
  flex-shrink: 0;
}
.palette-input {
  flex: 1;
  min-width: 0;
  background: transparent;
  border: none;
  outline: none;
  color: var(--text);
  font-size: 14px;
  font-family: var(--sans);
}
.palette-input::placeholder {
  color: var(--faint);
}
.icon-btn {
  background: transparent;
  border: none;
  color: var(--muted);
  cursor: pointer;
  padding: 4px;
  border-radius: 6px;
}
.icon-btn:hover {
  background: var(--chip);
  color: var(--text);
}
.icon-btn:focus-visible,
.palette-tab:focus-visible,
.btn-primary:focus-visible,
.btn-ghost:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.palette-tabs {
  display: flex;
  gap: 6px;
  padding: 8px 14px;
  border-bottom: 1px solid var(--line);
  background: var(--subtle);
}
.palette-tab {
  background: transparent;
  border: 1px solid transparent;
  color: var(--muted);
  padding: 4px 10px;
  border-radius: var(--radius-pill);
  cursor: pointer;
  font-size: 12px;
  font-weight: 500;
}
.palette-tab:hover {
  color: var(--text);
  background: var(--chip);
}
.palette-tab.active {
  background: var(--acc-soft);
  color: var(--acc);
  border-color: var(--acc-border);
  font-weight: 700;
}
.palette-body {
  display: grid;
  grid-template-columns: 1.2fr 1fr;
  min-height: 360px;
  max-height: 58vh;
  overflow: hidden;
}
.palette-list {
  overflow-y: auto;
  border-right: 1px solid var(--line);
  padding: 6px;
}
.get-data {
  background: var(--accent);
  color: var(--on-accent, #171310);
  padding: 7px 12px;
  cursor: pointer;
  border: 1px solid transparent;
  border-radius: 6px;
  font: inherit;
}
.get-data:disabled { opacity: .7; cursor: progress; }
.palette-empty {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 32px;
  text-align: center;
}
.fell {
  font-family: var(--fell);
  font-style: italic;
  font-size: 17px;
  margin: 0;
  color: var(--text2);
}
.empty-error {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.5;
  color: var(--text2);
}
.muted {
  color: var(--muted);
  font-size: 12px;
}
.mono {
  font-family: var(--mono);
}
.ok {
  color: var(--ok);
}
.palette-row {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: var(--row-pad) 10px;
  border-radius: 8px;
  border: none;
  background: transparent;
  color: var(--text);
  cursor: pointer;
  text-align: left;
}
.palette-row.selected {
  background: var(--acc-soft);
  box-shadow: inset 2px 0 0 var(--acc);
}
.row-name {
  flex: 1;
  font-family: var(--mono);
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row-ns {
  font-family: var(--mono);
  font-size: 10.5px;
  color: var(--faint);
}
.row-hash {
  font-family: var(--mono);
  font-size: 11px;
  color: var(--muted);
}
.kind-pill {
  font-family: var(--mono);
  font-size: 10px;
  text-transform: uppercase;
  padding: 1px 6px;
  border-radius: 999px;
  flex-shrink: 0;
}
.kind-native { background: var(--ok-bg); color: var(--ok); }
.kind-control { background: var(--warn-bg); color: var(--warn); }
.kind-ped { background: var(--acc-soft); color: var(--acc); }
.kind-object { background: var(--info-bg); color: var(--info); }
.kind-blip { background: rgba(180, 140, 232, 0.16); color: #caa8f5; }
.kind-vehicle { background: var(--chip); color: var(--text2); }

.palette-preview {
  padding: 16px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.preview-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.preview-title {
  margin: 0;
  font-family: var(--mono);
  font-size: 14px;
  word-break: break-all;
}
.hash-grid {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.hash-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 12px;
}
.hash-row code {
  user-select: text;
}
.preview-desc {
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text2);
  white-space: pre-wrap;
  max-height: 120px;
  overflow-y: auto;
}
.snippet-box {
  background: var(--code);
  border: 1px solid var(--line);
  border-radius: 8px;
  overflow: hidden;
}
.snippet-head {
  padding: 6px 10px;
  border-bottom: 1px solid var(--line);
  background: var(--bar);
}
.snippet-code {
  margin: 0;
  padding: 10px;
  font-family: var(--mono);
  font-size: 11.5px;
  color: var(--text);
  overflow-x: auto;
  white-space: pre-wrap;
}
.preview-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: auto;
}
.copy-note {
  font-size: 11.5px;
  color: var(--muted);
}
.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  background: var(--acc);
  color: var(--on-acc);
  border: none;
  border-radius: 8px;
  padding: 7px 12px;
  font-weight: 600;
  font-size: 12px;
  cursor: pointer;
}
.btn-ghost {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  background: var(--chip);
  color: var(--text);
  border: 1px solid var(--line2);
  border-radius: 8px;
  padding: 7px 12px;
  font-size: 12px;
  cursor: pointer;
}
</style>
