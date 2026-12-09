<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  GitBranch,
  Maximize2,
  RefreshCw,
  FileCode2,
  AlertTriangle,
  CheckCircle2,
  Layers,
  Zap,
  Search,
} from 'lucide-vue-next';
import type { EventNode, ResourceInfo, WorkspaceAnalysis } from '@/composables/useBackend';

const props = defineProps<{
  analysis: WorkspaceAnalysis | null;
  workspaceRoot: string | null;
}>();

const emit = defineEmits<{
  (e: 'open-file', path: string, line?: number): void;
  (e: 'restart-resource', name: string): void;
  (e: 'rescan'): void;
}>();

const search = ref('');
const selectedName = ref<string | null>(null);
const panX = ref(40);
const panY = ref(40);
const zoom = ref(1);
const panning = ref(false);
let panStartX = 0;
let panStartY = 0;

// Built-in showcase graph when no RedM server folder is open yet
const DEMO_RESOURCES: ResourceInfo[] = [
  { name: 'oxmysql', path: 'resources/[standalone]/oxmysql', category: '[standalone]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: false, has_stream: false, dependencies: [], file_count: 14 },
  { name: 'vorp_core', path: 'resources/[vorp]/vorp_core', category: '[vorp]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: true, has_stream: false, dependencies: ['oxmysql'], file_count: 42 },
  { name: 'feather-core', path: 'resources/[feather]/feather-core', category: '[feather]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: false, has_stream: false, dependencies: ['oxmysql'], file_count: 29 },
  { name: 'bcc-utils', path: 'resources/[bcc]/bcc-utils', category: '[bcc]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: false, has_stream: false, dependencies: [], file_count: 22 },
  { name: 'feather-menu', path: 'resources/[feather]/feather-menu', category: '[feather]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: true, has_stream: false, dependencies: ['feather-core'], file_count: 18 },
  { name: 'bcc-craft', path: 'resources/[bcc]/bcc-craft', category: '[bcc]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: true, has_stream: false, dependencies: ['vorp_core', 'bcc-utils', 'feather-menu'], file_count: 31 },
  { name: 'bcc-stables', path: 'resources/[bcc]/bcc-stables', category: '[bcc]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: true, has_stream: false, dependencies: ['vorp_core', 'bcc-utils', 'oxmysql'], file_count: 27 },
  { name: 'scout-bounty', path: 'resources/[custom]/scout-bounty', category: '[custom]', game: 'rdr3', has_rdr3_warning: true, lua54: true, has_nui: true, has_stream: false, dependencies: ['vorp_core', 'feather-menu', 'oxmysql'], file_count: 9 },
];

const isDemo = computed(() => !props.analysis || props.analysis.resources.length === 0);

const resources = computed<ResourceInfo[]>(() => {
  const list = isDemo.value ? DEMO_RESOURCES : props.analysis!.resources;
  const q = search.value.trim().toLowerCase();
  if (!q) return list;
  return list.filter(
    (r) =>
      r.name.toLowerCase().includes(q) ||
      (r.category || '').toLowerCase().includes(q) ||
      r.dependencies.some((d) => d.toLowerCase().includes(q))
  );
});

const allEvents = computed<EventNode[]>(() => props.analysis?.events ?? []);

// Layered topological layout (depth = max dependency depth)
interface GraphNode {
  res: ResourceInfo;
  x: number;
  y: number;
  w: number;
  h: number;
  tier: number;
  accent: string;
}

function accentForResource(name: string): string {
  const l = name.toLowerCase();
  if (l.includes('vorp')) return '#eb6f6c';
  if (l.includes('feather')) return '#60a5fa';
  if (l.includes('bcc')) return '#d4a24c';
  if (l.includes('rsg')) return '#a78bfa';
  if (l.includes('ox') || l.includes('sql') || l.includes('mysql')) return '#34d399';
  return '#94a3b8';
}

const layoutNodes = computed<GraphNode[]>(() => {
  const map = new Map<string, ResourceInfo>();
  for (const r of resources.value) map.set(r.name, r);

  const depthMemo = new Map<string, number>();
  const getDepth = (name: string, stack = new Set<string>()): number => {
    if (depthMemo.has(name)) return depthMemo.get(name)!;
    if (stack.has(name)) return 0;
    stack.add(name);
    const r = map.get(name);
    if (!r || r.dependencies.length === 0) {
      depthMemo.set(name, 0);
      return 0;
    }
    let maxD = 0;
    for (const dep of r.dependencies) {
      if (map.has(dep)) {
        maxD = Math.max(maxD, 1 + getDepth(dep, stack));
      }
    }
    depthMemo.set(name, maxD);
    return maxD;
  };

  const tiers = new Map<number, ResourceInfo[]>();
  for (const r of resources.value) {
    const t = getDepth(r.name);
    if (!tiers.has(t)) tiers.set(t, []);
    tiers.get(t)!.push(r);
  }

  const out: GraphNode[] = [];
  const W = 216;
  const H = 82;
  const COL_GAP = 86;
  const ROW_GAP = 32;

  const sortedTiers = [...tiers.keys()].sort((a, b) => a - b);
  for (const tier of sortedTiers) {
    const list = tiers.get(tier)!;
    list.forEach((res, idx) => {
      out.push({
        res,
        x: 30 + tier * (W + COL_GAP),
        y: 30 + idx * (H + ROW_GAP),
        w: W,
        h: H,
        tier,
        accent: accentForResource(res.name),
      });
    });
  }
  return out;
});

const nodeByName = computed(() => {
  const m = new Map<string, GraphNode>();
  for (const n of layoutNodes.value) m.set(n.res.name, n);
  return m;
});

interface GraphEdge {
  id: string;
  from: string;
  to: string;
  path: string;
  highlighted: boolean;
}

const layoutEdges = computed<GraphEdge[]>(() => {
  const edges: GraphEdge[] = [];
  for (const n of layoutNodes.value) {
    for (const dep of n.res.dependencies) {
      const src = nodeByName.value.get(dep);
      if (!src) continue;
      const x1 = src.x + src.w;
      const y1 = src.y + src.h / 2;
      const x2 = n.x;
      const y2 = n.y + n.h / 2;
      const dx = Math.max(40, (x2 - x1) * 0.5);
      const path = `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
      const highlighted =
        selectedName.value !== null &&
        (selectedName.value === dep || selectedName.value === n.res.name);
      edges.push({ id: `${dep}->${n.res.name}`, from: dep, to: n.res.name, path, highlighted });
    }
  }
  return edges;
});

const selectedNode = computed(() =>
  selectedName.value ? nodeByName.value.get(selectedName.value) ?? null : layoutNodes.value[0] ?? null
);

const dependentsOfSelected = computed(() => {
  const sel = selectedNode.value?.res.name;
  if (!sel) return [];
  return resources.value.filter((r) => r.dependencies.includes(sel));
});

const eventsOfSelected = computed(() => {
  const sel = selectedNode.value?.res.name;
  if (!sel) return [];
  return allEvents.value.filter((e) => e.resource === sel).slice(0, 30);
});

function onWheel(ev: WheelEvent) {
  const factor = ev.deltaY < 0 ? 1.1 : 0.91;
  zoom.value = Math.min(1.8, Math.max(0.4, +(zoom.value * factor).toFixed(2)));
}

function onPointerDown(ev: PointerEvent) {
  if (ev.button === 1 || ev.button === 0) {
    panning.value = true;
    panStartX = ev.clientX - panX.value;
    panStartY = ev.clientY - panY.value;
  }
}

function onPointerMove(ev: PointerEvent) {
  if (!panning.value) return;
  panX.value = ev.clientX - panStartX;
  panY.value = ev.clientY - panStartY;
}

function onPointerUp() {
  panning.value = false;
}

function resetView() {
  panX.value = 40;
  panY.value = 40;
  zoom.value = 1;
}

function openManifest(res: ResourceInfo) {
  if (isDemo.value) return;
  const sep = res.path.includes('\\') ? '\\' : '/';
  emit('open-file', `${res.path}${sep}fxmanifest.lua`, 1);
}
</script>

<template>
  <div class="rg-shell">
    <header class="rg-toolbar">
      <div class="rg-left">
        <GitBranch :size="15" class="rg-ico" />
        <span class="rg-title">Resource Dependency Graph</span>
        <span v-if="isDemo" class="rg-demo-badge">Demo RedM Server · Open Workspace to scan live</span>
        <span v-else class="rg-stat">{{ resources.length }} resources · {{ layoutEdges.length }} dependency links</span>
      </div>
      <div class="rg-right">
        <div class="rg-search">
          <Search :size="12" />
          <input v-model="search" type="text" placeholder="Filter resources…" />
        </div>
        <button class="rg-btn" title="Fit view" @click="resetView"><Maximize2 :size="12" /> Fit</button>
        <button v-if="!isDemo" class="rg-btn" title="Rescan workspace" @click="emit('rescan')">
          <RefreshCw :size="12" /> Rescan
        </button>
      </div>
    </header>

    <div class="rg-body">
      <div
        class="rg-canvas"
        @wheel.prevent="onWheel"
        @pointerdown="onPointerDown"
        @pointermove="onPointerMove"
        @pointerup="onPointerUp"
        @pointerleave="onPointerUp"
      >
        <div class="rg-stage" :style="{ transform: `translate(${panX}px, ${panY}px) scale(${zoom})` }">
          <svg class="rg-svg" width="2600" height="2200">
            <defs>
              <marker id="rg-arrow" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto">
                <path d="M0,1 L7,4 L0,7 Z" fill="rgba(180,170,165,0.45)" />
              </marker>
              <marker id="rg-arrow-hi" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto">
                <path d="M0,1 L7,4 L0,7 Z" fill="#eb6f6c" />
              </marker>
            </defs>
            <path
              v-for="e in layoutEdges"
              :key="e.id"
              :d="e.path"
              fill="none"
              :stroke="e.highlighted ? '#eb6f6c' : 'rgba(180,170,165,0.34)'"
              :stroke-width="e.highlighted ? 2.4 : 1.5"
              :marker-end="e.highlighted ? 'url(#rg-arrow-hi)' : 'url(#rg-arrow)'"
            />
          </svg>

          <div
            v-for="n in layoutNodes"
            :key="n.res.name"
            class="rg-node"
            :class="{ selected: selectedNode?.res.name === n.res.name }"
            :style="{ left: n.x + 'px', top: n.y + 'px', width: n.w + 'px', borderTopColor: n.accent }"
            @pointerdown.stop
            @click="selectedName = n.res.name"
          >
            <div class="rn-head">
              <strong class="rn-name">{{ n.res.name }}</strong>
              <span class="rn-files">{{ n.res.file_count }}f</span>
            </div>
            <div class="rn-cat">{{ n.res.category || 'root' }}</div>
            <div class="rn-badges">
              <span class="rn-pill" :class="n.res.has_rdr3_warning ? 'ok' : 'warn'">
                {{ n.res.has_rdr3_warning ? 'rdr3 ✓' : 'no warn!' }}
              </span>
              <span v-if="n.res.lua54" class="rn-pill">lua54</span>
              <span v-if="n.res.has_nui" class="rn-pill nui">NUI</span>
            </div>
          </div>
        </div>
      </div>

      <!-- Right Resource Inspector -->
      <aside v-if="selectedNode" class="rg-inspector">
        <div class="ri-head">
          <div>
            <h3>{{ selectedNode.res.name }}</h3>
            <p class="ri-path">{{ selectedNode.res.path }}</p>
          </div>
        </div>

        <div class="ri-actions">
          <button class="ri-btn primary" :disabled="isDemo" @click="openManifest(selectedNode.res)">
            <FileCode2 :size="12" /> Open fxmanifest.lua
          </button>
          <button class="ri-btn" :disabled="isDemo" @click="emit('restart-resource', selectedNode.res.name)">
            <Zap :size="12" /> Hot-Reload
          </button>
        </div>

        <div class="ri-sec">
          <h4>Health &amp; Compliance</h4>
          <div class="ri-check" :class="selectedNode.res.has_rdr3_warning ? 'ok' : 'warn'">
            <CheckCircle2 v-if="selectedNode.res.has_rdr3_warning" :size="12" />
            <AlertTriangle v-else :size="12" />
            <span>{{ selectedNode.res.has_rdr3_warning ? 'rdr3_warning present' : 'Missing rdr3_warning!' }}</span>
          </div>
          <div class="ri-check" :class="selectedNode.res.lua54 ? 'ok' : 'warn'">
            <CheckCircle2 v-if="selectedNode.res.lua54" :size="12" />
            <AlertTriangle v-else :size="12" />
            <span>{{ selectedNode.res.lua54 ? "lua54 'yes' enabled" : 'Legacy Lua 5.3 runtime' }}</span>
          </div>
        </div>

        <div class="ri-sec">
          <h4><Layers :size="12" /> Requires ({{ selectedNode.res.dependencies.length }})</h4>
          <div v-if="selectedNode.res.dependencies.length === 0" class="ri-empty">Standalone — zero dependencies</div>
          <div v-else class="ri-chips">
            <button
              v-for="d in selectedNode.res.dependencies"
              :key="d"
              class="ri-chip"
              @click="selectedName = d"
            >
              {{ d }}
            </button>
          </div>
        </div>

        <div class="ri-sec">
          <h4>Depended On By ({{ dependentsOfSelected.length }})</h4>
          <div v-if="dependentsOfSelected.length === 0" class="ri-empty">No downstream dependents</div>
          <div v-else class="ri-chips">
            <button
              v-for="dep in dependentsOfSelected"
              :key="dep.name"
              class="ri-chip downstream"
              @click="selectedName = dep.name"
            >
              {{ dep.name }}
            </button>
          </div>
        </div>

        <div v-if="eventsOfSelected.length" class="ri-sec">
          <h4>Net Events ({{ eventsOfSelected.length }})</h4>
          <div class="ri-events">
            <button
              v-for="(ev, idx) in eventsOfSelected"
              :key="idx"
              class="ri-ev"
              @click="emit('open-file', ev.file_path, ev.line)"
            >
              <span class="ri-ev-kind">{{ ev.kind }}</span>
              <span class="ri-ev-name">{{ ev.name }}</span>
              <span class="ri-ev-ln">:{{ ev.line }}</span>
            </button>
          </div>
        </div>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.rg-shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--bg-0);
  color: var(--text-1);
}
.rg-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 14px;
  background: var(--bg-1);
  border-bottom: 1px solid var(--border);
}
.rg-left, .rg-right {
  display: flex;
  align-items: center;
  gap: 8px;
}
.rg-ico { color: var(--accent); }
.rg-title { font-size: 13px; font-weight: 700; }
.rg-stat { font-size: 11px; color: var(--text-3); font-family: var(--font-mono); }
.rg-demo-badge {
  font-size: 11px;
  color: var(--gold);
  background: rgba(212, 162, 76, 0.14);
  border: 1px solid rgba(212, 162, 76, 0.3);
  border-radius: 5px;
  padding: 2px 8px;
}
.rg-search {
  display: flex;
  align-items: center;
  gap: 6px;
  background: var(--bg-0);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 4px 8px;
  color: var(--text-3);
}
.rg-search input {
  background: transparent;
  border: none;
  color: var(--text-1);
  font-size: 11.5px;
  outline: none;
  width: 150px;
}
.rg-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 9px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 11.5px;
  cursor: pointer;
}
.rg-btn:hover { border-color: var(--border-strong); }
.rg-body {
  flex: 1;
  min-height: 0;
  display: flex;
}
.rg-canvas {
  flex: 1;
  position: relative;
  overflow: hidden;
  cursor: grab;
  background-image: radial-gradient(rgba(255, 255, 255, 0.06) 1px, transparent 1px);
  background-size: 22px 22px;
}
.rg-canvas:active { cursor: grabbing; }
.rg-stage {
  position: absolute;
  top: 0;
  left: 0;
  transform-origin: 0 0;
}
.rg-svg {
  position: absolute;
  top: 0;
  left: 0;
  pointer-events: none;
}
.rg-node {
  position: absolute;
  background: var(--bg-1);
  border: 1px solid var(--border);
  border-top: 3px solid var(--accent);
  border-radius: 9px;
  padding: 9px 11px;
  cursor: pointer;
  box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
  transition: border-color 0.15s, transform 0.15s;
}
.rg-node:hover { border-color: var(--border-strong); transform: translateY(-1px); }
.rg-node.selected {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px rgba(235, 111, 108, 0.28), 0 10px 24px rgba(0, 0, 0, 0.5);
}
.rn-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}
.rn-name { font-size: 12.5px; font-family: var(--font-mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.rn-files { font-size: 10px; color: var(--text-3); font-family: var(--font-mono); }
.rn-cat { font-size: 10.5px; color: var(--text-3); margin-top: 2px; }
.rn-badges { display: flex; gap: 4px; margin-top: 7px; flex-wrap: wrap; }
.rn-pill {
  font-size: 9.5px;
  font-family: var(--font-mono);
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--bg-2);
  color: var(--text-2);
}
.rn-pill.ok { background: rgba(52, 211, 153, 0.14); color: #34d399; }
.rn-pill.warn { background: rgba(245, 158, 11, 0.16); color: #f59e0b; }
.rn-pill.nui { background: rgba(96, 165, 250, 0.16); color: #60a5fa; }

.rg-inspector {
  width: 290px;
  flex-shrink: 0;
  border-left: 1px solid var(--border);
  background: var(--bg-1);
  padding: 14px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.ri-head h3 { margin: 0; font-size: 14px; font-family: var(--font-mono); }
.ri-path { margin: 4px 0 0; font-size: 10.5px; color: var(--text-3); word-break: break-all; font-family: var(--font-mono); }
.ri-actions { display: flex; gap: 6px; }
.ri-btn {
  flex: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}
.ri-btn.primary { background: var(--accent); border-color: var(--accent); color: #140f0f; }
.ri-btn:disabled {
  opacity: 1;
  cursor: not-allowed;
  background: var(--chip);
  border-color: var(--line);
  color: var(--muted);
}
.ri-sec h4 {
  margin: 0 0 6px;
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--text-3);
  display: flex;
  align-items: center;
  gap: 5px;
}
.ri-check {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11.5px;
  margin-bottom: 4px;
}
.ri-check.ok { color: #34d399; }
.ri-check.warn { color: #f59e0b; }
.ri-empty { font-size: 11px; color: var(--text-3); }
.ri-chips { display: flex; flex-wrap: wrap; gap: 5px; }
.ri-chip {
  padding: 3px 8px;
  border-radius: 5px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-family: var(--font-mono);
  font-size: 11px;
  cursor: pointer;
}
.ri-chip:hover { border-color: var(--accent); color: var(--accent); }
.ri-chip.downstream { border-color: rgba(212, 162, 76, 0.35); color: var(--gold); }
.ri-events { display: flex; flex-direction: column; gap: 3px; }
.ri-ev {
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 4px 6px;
  border-radius: 5px;
  border: 1px solid transparent;
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 10.5px;
  font-family: var(--font-mono);
  cursor: pointer;
  text-align: left;
}
.ri-ev:hover { border-color: var(--accent); }
.ri-ev-kind { color: var(--gold); font-size: 9.5px; }
.ri-ev-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ri-ev-ln { color: var(--text-3); }
</style>
