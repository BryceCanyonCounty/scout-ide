<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { Search, Copy, CornerDownLeft, X } from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import { backend, formatSnippet, type RedLookupEntry } from '@/composables/useBackend';
import { prefs } from '@/composables/usePreferences';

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
const inputRef = ref<HTMLInputElement | null>(null);

const kinds = [
  { id: 'all', label: 'All' },
  { id: 'native', label: 'Natives' },
  { id: 'object', label: 'Objects' },
  { id: 'ped', label: 'Peds' },
  { id: 'control', label: 'Controls' },
  { id: 'blip', label: 'Blips' },
  { id: 'vehicle', label: 'Vehicles' },
];

const selectedEntry = computed(() => results.value[selectedIndex.value] ?? null);

let debounceTimer: number | null = null;

async function runSearch() {
  loading.value = true;
  try {
    results.value = await backend.searchRedLookup(query.value, activeKind.value, undefined, 60);
    selectedIndex.value = 0;
  } finally {
    loading.value = false;
  }
}

watch(
  () => props.open,
  async (isOpen) => {
    if (isOpen) {
      await nextTick();
      inputRef.value?.focus();
      inputRef.value?.select();
      runSearch();
    }
  }
);

watch([query, activeKind], () => {
  if (!props.open) return;
  if (debounceTimer) window.clearTimeout(debounceTimer);
  debounceTimer = window.setTimeout(runSearch, 70);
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

function handleKeydown(ev: KeyboardEvent) {
  if (ev.key === 'Escape') {
    emit('close');
  } else if (ev.key === 'ArrowDown') {
    ev.preventDefault();
    selectedIndex.value = Math.min(selectedIndex.value + 1, Math.max(0, results.value.length - 1));
  } else if (ev.key === 'ArrowUp') {
    ev.preventDefault();
    selectedIndex.value = Math.max(selectedIndex.value - 1, 0);
  } else if (ev.key === 'Enter' && selectedEntry.value) {
    ev.preventDefault();
    insertSelected();
  }
}

function insertSelected() {
  if (!selectedEntry.value) return;
  const snippet = formatSnippet(selectedEntry.value, prefs.snippetLang, prefs.nativeCase);
  emit('select', selectedEntry.value);
  emit('insert', snippet);
  emit('close');
}

async function copyHash(entry: RedLookupEntry) {
  await navigator.clipboard.writeText(primaryHash(entry));
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="palette-backdrop" @mousedown.self="emit('close')">
      <div class="palette" @keydown="handleKeydown">
        <div class="palette-top">
          <Search :size="16" class="palette-icon" />
          <input
            ref="inputRef"
            v-model="query"
            class="palette-input"
            placeholder="Search 29,967 RedLookup natives, objects, peds, controls, blips — or paste 0x hash..."
          />
          <span class="kbd">ESC</span>
          <button class="icon-btn" @click="emit('close')" title="Close">
            <X :size="15" />
          </button>
        </div>

        <div class="palette-tabs">
          <button
            v-for="k in kinds"
            :key="k.id"
            class="palette-tab"
            :class="{ active: activeKind === k.id }"
            @click="activeKind = k.id"
          >
            {{ k.label }}
          </button>
        </div>

        <div class="palette-body">
          <div class="palette-list">
            <div v-if="loading" class="palette-empty">
              <Scout :size="36" mood="fetching" />
              <p class="fell">Scout is fetching the trail…</p>
            </div>
            <div v-else-if="results.length === 0" class="palette-empty">
              <Scout :size="40" mood="lost" />
              <p class="fell">Scout came up empty.</p>
              <span class="muted">Hashes work too: paste a 0x hex or signed decimal hash.</span>
            </div>
            <button
              v-for="(item, idx) in results"
              :key="item.id"
              class="palette-row"
              :class="{ selected: idx === selectedIndex }"
              @mouseenter="selectedIndex = idx"
              @click="insertSelected"
            >
              <span class="kind-pill" :class="`kind-${item.kind}`">{{ item.kind }}</span>
              <span class="row-name">{{ displayName(item) }}</span>
              <span v-if="item.key_hint" class="kbd">{{ item.key_hint }}</span>
              <span v-else-if="item.namespace" class="row-ns">{{ item.namespace }}</span>
              <span class="row-hash">{{ primaryHash(item) }}</span>
            </button>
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
                <span class="muted">Hex</span>
                <code class="mono">{{ selectedEntry.hash_hex }}</code>
              </div>
              <div v-if="selectedEntry.hash_signed != null" class="hash-row">
                <span class="muted">Signed</span>
                <code class="mono">{{ selectedEntry.hash_signed }}</code>
              </div>
              <div v-if="selectedEntry.key_hint" class="hash-row">
                <span class="muted">Default Key</span>
                <span class="kbd">{{ selectedEntry.key_hint }}</span>
              </div>
            </div>

            <p v-if="selectedEntry.description" class="preview-desc">
              {{ selectedEntry.description }}
            </p>

            <div class="snippet-box">
              <div class="snippet-head">
                <span class="muted">Insert snippet ({{ prefs.snippetLang.toUpperCase() }})</span>
              </div>
              <pre class="snippet-code">{{ formatSnippet(selectedEntry, prefs.snippetLang, prefs.nativeCase) }}</pre>
            </div>

            <div class="preview-actions">
              <button class="btn-primary" @click="insertSelected">
                <CornerDownLeft :size="14" /> Insert at Cursor
              </button>
              <button class="btn-ghost" @click="copyHash(selectedEntry)">
                <Copy :size="14" /> Copy Hash
              </button>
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
.palette-icon {
  color: var(--acc);
  flex-shrink: 0;
}
.palette-input {
  flex: 1;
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
.muted {
  color: var(--muted);
  font-size: 12px;
}
.mono {
  font-family: var(--mono);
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
  gap: 8px;
  margin-top: auto;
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
