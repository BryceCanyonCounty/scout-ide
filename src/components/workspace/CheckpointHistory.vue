<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { Search, RefreshCw, ChevronRight, FileCode2 } from 'lucide-vue-next';
import { useCheckpointHistory } from '@/composables/useCheckpointHistory';
import type { CheckpointSummary } from '@/composables/useBackend';
import { checkpointRows, historyTime } from '@/core/workspace/history';

const props = defineProps<{ root: string | null }>();
defineEmits<{ inspect: [cp: CheckpointSummary] }>();
const { items, loading, error, refresh } = useCheckpointHistory();
const query = ref('');
const rows = computed(() => checkpointRows(items.value, props.root));
const matches = computed(() => {
  const search = query.value.trim().toLowerCase().replaceAll('\\', '/');
  return rows.value.filter(row => (row.relative + ' ' + row.source).toLowerCase().includes(search));
});
watch(() => props.root, () => {
  query.value = '';
  void refresh();
}, { immediate: true });
</script>

<template>
  <section class="checkpoints" aria-label="File checkpoints">
    <div class="filters">
      <label>
        <Search :size="16" />
        <input type="search" v-model="query" placeholder="Search files, folders or source" aria-label="Search file changes" />
      </label>
      <button type="button" aria-label="Refresh history" title="Refresh history" :disabled="loading" @click="refresh"><RefreshCw :size="15" /></button>
    </div>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-else-if="!matches.length" role="status">{{ loading ? 'Loading changes…' : query ? 'No matching files.' : 'No restorable saves yet.' }}</p>
    <div v-if="!error" class="list" :aria-busy="loading">
      <button v-for="{ cp, name, source, folder } in matches" :key="cp.id" class="change"
        :title="'Compare with current file · ' + cp.path" @click="$emit('inspect', cp)">
        <FileCode2 :size="17" />
        <span class="file"><strong>{{ name }}</strong><small v-if="folder">{{ folder }}</small></span>
        <span class="meta">{{ source }}<small>{{ historyTime(cp.timestamp) }}</small></span>
        <ChevronRight :size="15" />
      </button>
    </div>
  </section>
</template>

<style scoped>
.checkpoints { container-type:inline-size; display:flex; flex-direction:column; min-height:0; color:var(--text); }
.filters, label, button { display:flex; align-items:center; gap:9px; }
.filters { margin:0 6px 10px; }
label { padding:10px 12px; border-radius:10px; background:var(--chip); color:var(--text3); }
label, input, .file { flex:1; min-width:0; }
input { background:none; border:0; color:var(--text); outline:none; font:400 13px var(--sans); }
input::placeholder { color:var(--muted); }
label:focus-within, button:focus-visible { outline:2px solid var(--accent-ink); outline-offset:-2px; }
button { border:none; border-radius:9px; padding:10px; background:none; color:var(--text3); cursor:pointer; }
button:enabled:hover { background:var(--chip); color:var(--text); }
.list { overflow:auto; }
.change { width:100%; gap:12px; text-align:left; font:500 12px var(--sans); }
.file, .meta { display:grid; gap:3px; }
.meta { text-align:right; }
strong, small { white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
strong { font:600 13px var(--sans); color:var(--text); }
small, p { font-size:12px; color:var(--text3); }
p { padding:18px; text-align:center; }
[role="alert"] { color:var(--err); }
@container (max-width:360px) {
  .change { display:grid; grid-template-columns:17px minmax(0,1fr) 15px; gap:5px 10px; }
  .meta { grid-column:2; display:flex; gap:6px; flex-wrap:wrap; text-align:left; }
  .change > svg:last-child { grid-column:3; grid-row:1 / 3; }
}
</style>
