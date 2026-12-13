<script setup lang="ts">
import { computed, ref } from 'vue';
import { Activity, Terminal, Clock, CheckCircle2, AlertTriangle, Cpu, XCircle } from 'lucide-vue-next';
import SimulationScope from './SimulationScope.vue'
import type { TestAction } from '@/core/studio/simulation'
defineEmits<{ask:[repair?:boolean];run:[action:TestAction]}>()
import type { SimResult } from '@/composables/useBackend';

const props = defineProps<{
  result: SimResult | null;
}>();

const view = ref<'console' | 'resmon' | 'timeline'>('console');

const maxTimelineUs = computed(() => {
  const tl = props.result?.timeline ?? [];
  if (!tl.length) return 100;
  return Math.max(100, ...tl.map((e) => e.at_us + Math.max(20, e.duration_us)));
});

const budgetPct = computed(() => {
  const ms = props.result?.resmon?.estimated_ms ?? 0;
  return Math.min(100, Math.round((ms / 0.2) * 100));
});

function count(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

// The backend sends the rating as a lowercase word. Show it as plain text, not only as a colour.
const RATING_LABELS: Record<string, string> = {
  excellent: 'Very light',
  good: 'Light',
  heavy: 'Heavy',
  critical: 'Too heavy',
};
const ratingLabel = computed(() => {
  const r = props.result?.resmon?.rating ?? '';
  return RATING_LABELS[r] ?? r;
});

const loopSummary = computed(() => {
  const r = props.result?.resmon;
  if (!r || r.thread_count === 0) return 'No loops';
  return `${count(r.thread_count, 'loop', 'loops')}, waiting ${r.avg_wait_ms} ms on average`;
});

const everyFrameSummary = computed(() => {
  const n = props.result?.resmon?.wait_zero_ticks ?? 0;
  if (n === 0) return 'Nothing runs every frame.';
  return `${count(n, 'wait', 'waits')} of 5 ms or less. A loop like that runs every frame.`;
});
</script>

<template>
  <div class="sim-prof">
    <div v-if="!result" class="sim-empty">
      Press <span class="kbd">F5</span> to run shared scripts and each side locally. No server needed.
    </div>

    <template v-else>
      <div class="prof-subbar">
        <button type="button" :class="{ active: view === 'console' }" :aria-pressed="view === 'console'" @click="view = 'console'">
          <Terminal :size="12" aria-hidden="true" /> Output ({{ result.logs.length }})
        </button>
        <button type="button" :class="{ active: view === 'resmon' }" :aria-pressed="view === 'resmon'" @click="view = 'resmon'">
          <Activity :size="12" aria-hidden="true" /> Performance
          <span class="resmon-pill" :class="`r-${result.resmon.rating}`" :title="`Estimated cost per frame: ${ratingLabel}`">
            {{ result.resmon.estimated_ms.toFixed(3) }} ms
          </span>
        </button>
        <button type="button" :class="{ active: view === 'timeline' }" :aria-pressed="view === 'timeline'" @click="view = 'timeline'">
          <Clock :size="12" aria-hidden="true" /> Timeline ({{ result.timeline.length }})
        </button>
      </div>

      <!-- 1. Console Output -->
      <div v-if="view === 'console'" class="prof-body">
        <SimulationScope v-if="result.scope" :scope="result.scope" @ask="$emit('ask',$event)" @run="$emit('run',$event)" />
        <div v-if="result.error" class="sim-line sim-error mono" role="alert">
          <XCircle :size="13" class="sim-error-ico" aria-hidden="true" />
          <span>{{ result.error }}</span>
        </div>
        <div
          v-for="(log, idx) in result.logs"
          :key="idx"
          class="sim-line mono"
          :class="`sim-${log.level}`"
        >
          <span class="sim-tag">{{ log.level }}</span>
          <span>{{ log.message }}</span>
        </div>
        <div v-if="result.logs.length === 0 && result.ok && !result.scope?.stale && result.scope?.mode !== 'sample' && !result.scope?.warnings.length && !result.scope?.test" class="clean-ok">
          <CheckCircle2 :size="13" aria-hidden="true" /> Ran with no errors.
        </div>
      </div>

      <!-- 2. Performance -->
      <div v-else-if="view === 'resmon'" class="prof-body resmon-view">
        <div class="resmon-cards">
          <div class="metric-card">
            <span class="m-lbl">Estimated cost per frame</span>
            <div class="m-val-row">
              <strong class="mono" :class="`t-${result.resmon.rating}`">{{ result.resmon.estimated_ms.toFixed(3) }} ms</strong>
              <span class="resmon-pill" :class="`r-${result.resmon.rating}`">{{ ratingLabel }}</span>
            </div>
            <div class="budget-bar" aria-hidden="true">
              <div class="budget-fill" :class="`b-${result.resmon.rating}`" :style="{ width: `${budgetPct}%` }"></div>
            </div>
            <span class="m-sub">
              An estimate of what RedM's resource monitor will show (type <code class="mono">resmon</code> in the F8 console). Under 0.20 ms is good.
            </span>
          </div>

          <div class="metric-card">
            <span class="m-lbl">Loops</span>
            <strong>{{ loopSummary }}</strong>
            <span class="m-sub">{{ everyFrameSummary }}</span>
          </div>

          <div class="metric-card">
            <span class="m-lbl">What it called</span>
            <strong>{{ count(result.resmon.native_calls, 'native', 'natives') }}, {{ count(result.resmon.event_calls, 'event', 'events') }}</strong>
            <span class="m-sub">{{ count(result.resmon.sql_calls, 'database query', 'database queries') }}. The run took {{ result.duration_ms }} ms.</span>
          </div>
        </div>

        <div class="advice-list">
          <div v-for="(tip, i) in result.resmon.advice" :key="i" class="advice-row">
            <AlertTriangle v-if="result.resmon.wait_zero_ticks > 0 && i === 0" :size="13" class="warn" aria-label="Warning" />
            <Cpu v-else :size="13" class="ok" aria-hidden="true" />
            <span>{{ tip }}</span>
          </div>
        </div>
      </div>

      <!-- 3. Timeline -->
      <div v-else class="prof-body timeline-view">
        <div v-if="result.timeline.length === 0" class="clean-ok">
          Nothing to show for this run.
        </div>
        <div v-for="(ev, idx) in result.timeline" :key="idx" class="tl-row">
          <span class="tl-time mono">+{{ (ev.at_us / 1000).toFixed(2) }} ms</span>
          <span class="tl-kind mono" :class="`tk-${ev.kind}`">{{ ev.kind }}</span>
          <span class="tl-lbl mono">{{ ev.label }}</span>
          <div class="tl-track" aria-hidden="true">
            <div
              class="tl-bar"
              :class="`tb-${ev.kind}`"
              :style="{
                left: `${Math.min(90, (ev.at_us / maxTimelineUs) * 100)}%`,
                width: `${Math.max(4, (Math.max(25, ev.duration_us) / maxTimelineUs) * 100)}%`,
              }"
            ></div>
          </div>
          <span class="tl-det mono muted">{{ ev.detail }}</span>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
.sim-prof {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.mono { font-family: var(--mono); }
.muted { color: var(--muted); }
.ok { color: var(--ok); flex-shrink: 0; }
.warn { color: var(--warn); flex-shrink: 0; }

.sim-empty {
  padding: 12px 14px;
  color: var(--muted);
  font-size: 12px;
  line-height: 1.5;
}
.prof-subbar {
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border-bottom: 1px solid var(--line);
  background: var(--code);
  flex-shrink: 0;
}
.prof-subbar button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 9px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  cursor: pointer;
}
.prof-subbar button.active {
  background: var(--subtle);
  border-color: var(--line2);
  color: var(--text);
  font-weight: 600;
}
.prof-subbar button:focus-visible { outline: 2px solid var(--acc); outline-offset: 1px; }

.resmon-pill {
  font-family: var(--mono);
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 1px 6px;
  border-radius: 999px;
  font-weight: 700;
}
.r-excellent, .r-good { background: var(--ok-bg); color: var(--ok); border: 1px solid var(--ok-line); }
.r-heavy { background: var(--warn-bg); color: var(--warn); border: 1px solid var(--warn-line); }
.r-critical { background: var(--err-bg); color: var(--err); border: 1px solid var(--err-line); }

.prof-body {
  flex: 1;
  overflow-y: auto;
  padding: 7px 10px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.sim-line {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 3px 6px;
  border-radius: 4px;
  font-size: 11.5px;
}
.sim-tag {
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 0 5px;
  border-radius: 4px;
  background: var(--chip);
  color: var(--muted);
}
.sim-native { color: var(--ok); }
.sim-event { color: var(--info); }
.sim-warn { color: var(--warn); }
.sim-error { color: var(--err); background: var(--err-bg); align-items: center; }
.sim-error-ico { flex-shrink: 0; }
.clean-ok { display: flex; align-items: center; gap: 6px; color: var(--ok); font-size: 12px; padding: 6px; }

.resmon-cards {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}
.metric-card {
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.m-lbl { font-size: 10px; text-transform: uppercase; letter-spacing: 0.05em; color: var(--faint); font-weight: 700; }
.m-val-row { display: flex; align-items: center; justify-content: space-between; gap: 6px; }
.m-sub { font-size: 11px; color: var(--muted); line-height: 1.4; }
.metric-card > strong { font-size: 12px; }
.t-excellent, .t-good { color: var(--ok); }
.t-heavy { color: var(--warn); }
.t-critical { color: var(--err); }
.budget-bar { height: 5px; border-radius: 999px; background: var(--code); overflow: hidden; }
.budget-fill { height: 100%; border-radius: 999px; }
.b-excellent, .b-good { background: var(--ok); }
.b-heavy { background: var(--warn); }
.b-critical { background: var(--err); }

.advice-list { display: flex; flex-direction: column; gap: 4px; margin-top: 4px; }
.advice-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 8px;
  border-radius: 6px;
  background: var(--surface);
  border: 1px solid var(--line);
  font-size: 11.5px;
  color: var(--text2);
}

.tl-row {
  display: grid;
  grid-template-columns: 62px 58px 165px 1fr 180px;
  align-items: center;
  gap: 8px;
  padding: 4px 6px;
  border-radius: 5px;
  background: var(--subtle);
  font-size: 11px;
}
.tl-time { color: var(--faint); font-size: 10.5px; }
.tl-kind {
  text-align: center;
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 1px 5px;
  border-radius: 4px;
  font-weight: 700;
}
.tk-thread { background: var(--acc-soft); color: var(--acc); }
.tk-native { background: var(--ok-bg); color: var(--ok); }
.tk-event { background: var(--info-bg); color: var(--info); }
.tk-wait { background: var(--warn-bg); color: var(--warn); }
.tk-sql { background: rgba(180, 140, 232, 0.16); color: #caa8f5; }
.tl-lbl, .tl-det { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tl-track { position: relative; height: 8px; border-radius: 999px; background: var(--code); overflow: hidden; }
.tl-bar { position: absolute; top: 0; bottom: 0; border-radius: 999px; }
.tb-thread { background: var(--acc); }
.tb-native { background: var(--ok); }
.tb-event { background: var(--info); }
.tb-wait { background: var(--warn); }
.tb-sql { background: #b48ce8; }
</style>
