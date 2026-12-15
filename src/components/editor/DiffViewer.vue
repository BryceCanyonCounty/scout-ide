<script setup lang="ts">
import { computed } from 'vue';
import { Undo2, FileCode2, Columns2, ArrowRight } from 'lucide-vue-next';

const props = defineProps<{
  fileName: string;
  original: string;
  modified: string;
  originalLabel?: string;
  modifiedLabel?: string;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'revert'): void;
}>();

interface DiffRow {
  kind: 'same' | 'add' | 'del';
  oldLine: number | null;
  newLine: number | null;
  text: string;
}

const diffRows = computed<DiffRow[]>(() => {
  const a = props.original.replace(/\r\n/g, '\n').split('\n');
  const b = props.modified.replace(/\r\n/g, '\n').split('\n');

  // Lightweight LCS diff (bounded cleanly for instant responsiveness)
  const m = a.length;
  const n = b.length;
  if (m * n > 250_000) {
    // Fallback fast line comparison for massive files
    const maxLen = Math.max(m, n);
    const rows: DiffRow[] = [];
    for (let i = 0; i < maxLen; i++) {
      if (a[i] === b[i]) {
        rows.push({ kind: 'same', oldLine: i + 1, newLine: i + 1, text: a[i] ?? '' });
      } else {
        if (i < m) rows.push({ kind: 'del', oldLine: i + 1, newLine: null, text: a[i] });
        if (i < n) rows.push({ kind: 'add', oldLine: null, newLine: i + 1, text: b[i] });
      }
    }
    return rows;
  }

  const dp: number[][] = Array.from({ length: m + 1 }, () => new Array(n + 1).fill(0));
  for (let i = m - 1; i >= 0; i--) {
    for (let j = n - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }

  const rows: DiffRow[] = [];
  let i = 0;
  let j = 0;
  while (i < m && j < n) {
    if (a[i] === b[j]) {
      rows.push({ kind: 'same', oldLine: i + 1, newLine: j + 1, text: a[i] });
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      rows.push({ kind: 'del', oldLine: i + 1, newLine: null, text: a[i] });
      i++;
    } else {
      rows.push({ kind: 'add', oldLine: null, newLine: j + 1, text: b[j] });
      j++;
    }
  }
  while (i < m) {
    rows.push({ kind: 'del', oldLine: i + 1, newLine: null, text: a[i] });
    i++;
  }
  while (j < n) {
    rows.push({ kind: 'add', oldLine: null, newLine: j + 1, text: b[j] });
    j++;
  }
  return rows;
});

const stats = computed(() => {
  let added = 0;
  let removed = 0;
  for (const r of diffRows.value) {
    if (r.kind === 'add') added++;
    else if (r.kind === 'del') removed++;
  }
  return { added, removed };
});

// With no labels from the parent this is the plain "saved file against what is on screen now" view.
const comparesToSaved = computed(() => !props.originalLabel && !props.modifiedLabel);

function lineCount(n: number, what: string) {
  return `${n} ${n === 1 ? 'line' : 'lines'} ${what}`;
}
</script>

<template>
  <div class="diff-shell">
    <header class="diff-bar">
      <div class="diff-left">
        <Columns2 :size="14" class="diff-icon" aria-hidden="true" />
        <strong class="mono">{{ fileName }}</strong>
        <span class="diff-labels">
          <span>{{ originalLabel || 'Saved' }}</span>
          <ArrowRight :size="12" aria-hidden="true" />
          <span class="sr-only">compared with</span>
          <span>{{ modifiedLabel || 'Now' }}</span>
        </span>
        <span class="stat-pill add" :title="lineCount(stats.added, 'added')">
          <span aria-hidden="true">+{{ stats.added }}</span>
          <span class="sr-only">{{ lineCount(stats.added, 'added') }}</span>
        </span>
        <span class="stat-pill del" :title="lineCount(stats.removed, 'removed')">
          <span aria-hidden="true">-{{ stats.removed }}</span>
          <span class="sr-only">{{ lineCount(stats.removed, 'removed') }}</span>
        </span>
      </div>
      <div class="diff-actions">
        <button v-if="stats.added > 0 || stats.removed > 0" type="button" class="btn-revert" @click="emit('revert')">
          <Undo2 :size="12" aria-hidden="true" /> Revert Changes
        </button>
        <button type="button" class="btn-back" @click="emit('close')">
          <FileCode2 :size="12" aria-hidden="true" /> Back to Editor
        </button>
      </div>
    </header>

    <div v-if="stats.added === 0 && stats.removed === 0" class="diff-clean">
      <template v-if="comparesToSaved">No changes since you last saved <code>{{ fileName }}</code>.</template>
      <template v-else>These two versions of <code>{{ fileName }}</code> are the same.</template>
    </div>

    <div v-else class="diff-scroll">
      <div
        v-for="(row, idx) in diffRows"
        :key="idx"
        class="diff-row"
        :class="`row-${row.kind}`"
      >
        <span class="ln">{{ row.oldLine ?? '' }}</span>
        <span class="ln">{{ row.newLine ?? '' }}</span>
        <span class="sig">{{ row.kind === 'add' ? '+' : row.kind === 'del' ? '−' : ' ' }}</span>
        <span class="code">{{ row.text }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.diff-shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  background: var(--code);
}
.diff-bar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  flex-wrap: wrap;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
}
.diff-left,
.diff-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
.diff-left { flex-wrap:wrap; min-width:0; }
.diff-left strong, .diff-labels { overflow-wrap:anywhere; }
.diff-actions { margin-left:auto; flex-wrap:wrap; }
.diff-icon { color:var(--text3); }
.diff-labels {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--muted);
}
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}
.stat-pill {
  font-family: var(--mono);
  font-size: 11px;
  font-weight: 600;
  padding: 1px 6px;
  border-radius: 5px;
}
.stat-pill.add { background: var(--ok-bg); color: var(--ok); }
.stat-pill.del { background: var(--err-bg); color: var(--err); }

.btn-revert,
.btn-back {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 7px 11px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}
.btn-revert {
  background: var(--warn-bg);
  border: 1px solid var(--warn-line);
  color: var(--warn);
}
.btn-back {
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text);
}
.btn-back:hover { background:var(--chip); }
.btn-revert:hover { border-color:var(--warn); }
.btn-revert:focus-visible,
.btn-back:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}

.diff-clean {
  padding: 36px 24px;
  text-align: center;
  color: var(--muted);
  font-size: 13px;
}
.diff-scroll {
  flex: 1;
  overflow: auto;
  padding: 8px 0;
  font-family: var(--mono);
  font-size: 12.5px;
  line-height: 1.55;
}
.diff-row {
  display: grid;
  grid-template-columns: 44px 44px 20px 1fr;
  padding: 0 12px 0 6px;
  white-space: pre;
}
.row-add { background:var(--ok-bg); }
.row-del { background:var(--err-bg); }
.ln {
  text-align: right;
  padding-right: 10px;
  color: var(--faint);
  user-select: none;
  font-size: 11px;
}
.sig {
  text-align: center;
  font-weight: 700;
  user-select: none;
}
.row-add .sig { color: var(--ok); }
.row-del .sig { color: var(--err); }
.code { color:var(--text); user-select:text; }
.mono { font-family: var(--mono); font-size: 12.5px; }
</style>
