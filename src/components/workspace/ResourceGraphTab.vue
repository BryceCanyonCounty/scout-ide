<script setup lang="ts">
import { computed, ref } from 'vue';
import {
  Network,
  Maximize2,
  RefreshCw,
  FileCode2,
  AlertTriangle,
  CheckCircle2,
  Layers,
  RotateCw,
  Search,
} from 'lucide-vue-next';
import type { EventNode, ResourceInfo, WorkspaceAnalysis } from '@/composables/useBackend';

const props = withDefaults(
  defineProps<{
    analysis: WorkspaceAnalysis | null;
    workspaceRoot: string | null;
    /**
     * Whether the user's server is running. Leave it out when unknown: the restart button
     * then stays enabled. Pass `false` to disable it and say why.
     */
    serverRunning?: boolean;
  }>(),
  { serverRunning: undefined }
);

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
const canvasEl = ref<HTMLElement | null>(null);
let panStartX = 0;
let panStartY = 0;

const allResources = computed<ResourceInfo[]>(() => props.analysis?.resources ?? []);
const hasResources = computed(() => allResources.value.length > 0);

const resources = computed<ResourceInfo[]>(() => {
  const list = allResources.value;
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

const selectedNode = computed(
  () => (selectedName.value && nodeByName.value.get(selectedName.value)) || layoutNodes.value[0] || null
);

// The arrows are drawn on a sheet that grows with the graph, so none are cut off on big servers.
const stageSize = computed(() => {
  let w = 600;
  let h = 400;
  for (const n of layoutNodes.value) {
    w = Math.max(w, n.x + n.w + 80);
    h = Math.max(h, n.y + n.h + 80);
  }
  return { w, h };
});

function fileCountLabel(n: number): string {
  return `${n} ${n === 1 ? 'file' : 'files'}`;
}

const EVENT_KIND_LABELS: Record<string, string> = {
  register: 'Listens for',
  trigger_server: 'Sends to server',
  trigger_client: 'Sends to players',
  trigger_local: 'Sends to itself',
  rpc_register: 'Answers',
  rpc_call: 'Asks',
  export: 'Export',
};

function eventKindLabel(kind: string): string {
  return EVENT_KIND_LABELS[kind] ?? kind.replace(/_/g, ' ');
}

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

// The graph moves by panning, never by scrolling. Focusing a resource can make the browser
// scroll the canvas, which would leave the arrows and the mouse out of step.
function onCanvasScroll() {
  const el = canvasEl.value;
  if (!el) return;
  if (el.scrollLeft !== 0) el.scrollLeft = 0;
  if (el.scrollTop !== 0) el.scrollTop = 0;
}

/** When the keyboard lands on a resource that is off screen, pan it into view. */
function revealNode(ev: FocusEvent, n: GraphNode) {
  const el = canvasEl.value;
  if (!el || !(ev.target as HTMLElement).matches(':focus-visible')) return;
  const pad = 24;
  const left = panX.value + n.x * zoom.value;
  const top = panY.value + n.y * zoom.value;
  const right = left + n.w * zoom.value;
  const bottom = top + n.h * zoom.value;
  if (left < pad) panX.value += pad - left;
  else if (right > el.clientWidth - pad) panX.value -= right - (el.clientWidth - pad);
  if (top < pad) panY.value += pad - top;
  else if (bottom > el.clientHeight - pad) panY.value -= bottom - (el.clientHeight - pad);
}

function openManifest(res: ResourceInfo) {
  const sep = res.path.includes('\\') ? '\\' : '/';
  emit('open-file', `${res.path}${sep}fxmanifest.lua`, 1);
}
</script>

<template>
  <div class="rg-shell">
    <header class="rg-toolbar">
      <div class="rg-left">
        <Network :size="15" class="rg-ico" aria-hidden="true" />
        <span class="rg-title">Resource Graph</span>
        <span v-if="hasResources" class="rg-stat">
          {{ resources.length }} {{ resources.length === 1 ? 'resource' : 'resources' }} ·
          {{ layoutEdges.length }} {{ layoutEdges.length === 1 ? 'connection' : 'connections' }}
        </span>
      </div>
      <div class="rg-right">
        <template v-if="hasResources">
          <div class="rg-search">
            <Search :size="12" aria-hidden="true" />
            <input v-model="search" type="text" aria-label="Filter resources" placeholder="Filter resources…" />
          </div>
          <button type="button" class="rg-btn" title="Go back to the starting position and size" @click="resetView">
            <Maximize2 :size="12" aria-hidden="true" /> Reset View
          </button>
        </template>
        <button
          v-if="workspaceRoot"
          type="button"
          class="rg-btn"
          title="Look through your folder for resources again"
          @click="emit('rescan')"
        >
          <RefreshCw :size="12" aria-hidden="true" /> Rescan
        </button>
      </div>
    </header>

    <div class="rg-body">
      <div v-if="!hasResources" class="rg-empty">
        <Network :size="28" class="rg-empty-ico" aria-hidden="true" />
        <p v-if="!workspaceRoot">Open your server folder to see how your resources connect.</p>
        <p v-else>
          No resources found in this folder yet. A resource is a folder with an
          <code>fxmanifest.lua</code> file in it.
        </p>
      </div>

      <div
        v-else
        ref="canvasEl"
        class="rg-canvas"
        @wheel.prevent="onWheel"
        @pointerdown="onPointerDown"
        @pointermove="onPointerMove"
        @pointerup="onPointerUp"
        @pointerleave="onPointerUp"
        @scroll="onCanvasScroll"
      >
        <div v-if="resources.length === 0" class="rg-empty over">
          <p>No resources match "{{ search.trim() }}".</p>
        </div>

        <div class="rg-stage" :style="{ transform: `translate(${panX}px, ${panY}px) scale(${zoom})` }">
          <svg class="rg-svg" :width="stageSize.w" :height="stageSize.h" aria-hidden="true">
            <defs>
              <marker id="rg-arrow" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto">
                <path class="rg-arrowhead" d="M0,1 L7,4 L0,7 Z" />
              </marker>
              <marker id="rg-arrow-hi" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto">
                <path class="rg-arrowhead hi" d="M0,1 L7,4 L0,7 Z" />
              </marker>
            </defs>
            <path
              v-for="e in layoutEdges"
              :key="e.id"
              class="rg-edge"
              :class="{ hi: e.highlighted }"
              :d="e.path"
              fill="none"
              :marker-end="e.highlighted ? 'url(#rg-arrow-hi)' : 'url(#rg-arrow)'"
            />
          </svg>

          <button
            v-for="n in layoutNodes"
            :key="n.res.name"
            type="button"
            class="rg-node"
            :class="{ selected: selectedNode?.res.name === n.res.name }"
            :style="{ left: n.x + 'px', top: n.y + 'px', width: n.w + 'px', borderTopColor: n.accent }"
            :aria-pressed="selectedNode?.res.name === n.res.name"
            @pointerdown.stop
            @click="selectedName = n.res.name"
            @focus="revealNode($event, n)"
          >
            <span class="rn-head">
              <strong class="rn-name">{{ n.res.name }}</strong>
              <span class="rn-files">{{ fileCountLabel(n.res.file_count) }}</span>
            </span>
            <span class="rn-cat">{{ n.res.category || '\u00a0' }}</span>
            <span class="rn-badges">
              <span class="rn-pill" :class="n.res.has_rdr3_warning ? 'ok' : 'warn'">
                <CheckCircle2 v-if="n.res.has_rdr3_warning" :size="10" aria-hidden="true" />
                <AlertTriangle v-else :size="10" aria-hidden="true" />
                {{ n.res.has_rdr3_warning ? 'Ready for RedM' : 'Missing RedM warning line' }}
              </span>
              <span v-if="n.res.lua54" class="rn-pill">Lua 5.4</span>
              <span v-if="n.res.has_nui" class="rn-pill nui">Interface</span>
            </span>
          </button>
        </div>

        <p class="rg-legend">
          An arrow points from a resource to the ones that need it. Drag to move around, scroll to zoom.
        </p>
      </div>

      <!-- Right Resource Inspector -->
      <aside v-if="hasResources && selectedNode" class="rg-inspector" :aria-label="`Details for ${selectedNode.res.name}`">
        <div class="ri-head">
          <div>
            <h3>{{ selectedNode.res.name }}</h3>
            <p class="ri-path">{{ selectedNode.res.path }}</p>
          </div>
        </div>

        <div class="ri-actions">
          <button type="button" class="ri-btn primary" @click="openManifest(selectedNode.res)">
            <FileCode2 :size="12" aria-hidden="true" /> Open fxmanifest.lua
          </button>
          <button
            type="button"
            class="ri-btn"
            :disabled="serverRunning === false"
            :aria-describedby="serverRunning === false ? 'rg-restart-note' : undefined"
            title="Restart this resource on your running server"
            @click="emit('restart-resource', selectedNode.res.name)"
          >
            <RotateCw :size="12" aria-hidden="true" /> Restart on Server
          </button>
        </div>
        <p v-if="serverRunning === false" id="rg-restart-note" class="ri-note">
          Your server is not running. Start it to restart resources from here.
        </p>

        <div class="ri-sec">
          <h4>Health</h4>
          <div class="ri-check" :class="selectedNode.res.has_rdr3_warning ? 'ok' : 'warn'">
            <CheckCircle2 v-if="selectedNode.res.has_rdr3_warning" :size="12" aria-hidden="true" />
            <AlertTriangle v-else :size="12" aria-hidden="true" />
            <span>
              {{
                selectedNode.res.has_rdr3_warning
                  ? 'Has the RedM warning line.'
                  : 'Missing the RedM warning line. Open fxmanifest.lua to add it.'
              }}
            </span>
          </div>
          <div class="ri-check" :class="selectedNode.res.lua54 ? 'ok' : 'warn'">
            <CheckCircle2 v-if="selectedNode.res.lua54" :size="12" aria-hidden="true" />
            <AlertTriangle v-else :size="12" aria-hidden="true" />
            <span>{{ selectedNode.res.lua54 ? 'Uses Lua 5.4.' : 'Uses the older Lua 5.3.' }}</span>
          </div>
        </div>

        <div class="ri-sec">
          <h4><Layers :size="12" aria-hidden="true" /> Needs ({{ selectedNode.res.dependencies.length }})</h4>
          <div v-if="selectedNode.res.dependencies.length === 0" class="ri-empty">Needs nothing else</div>
          <div v-else class="ri-chips">
            <template v-for="d in selectedNode.res.dependencies" :key="d">
              <button v-if="nodeByName.has(d)" type="button" class="ri-chip" :title="`Show ${d}`" @click="selectedName = d">
                {{ d }}
              </button>
              <span v-else class="ri-chip missing" title="Not shown in the graph: not in this folder, or hidden by the filter">
                {{ d }}
              </span>
            </template>
          </div>
        </div>

        <div class="ri-sec">
          <h4>Used by ({{ dependentsOfSelected.length }})</h4>
          <div v-if="dependentsOfSelected.length === 0" class="ri-empty">Nothing else uses this</div>
          <div v-else class="ri-chips">
            <button
              v-for="dep in dependentsOfSelected"
              :key="dep.name"
              type="button"
              class="ri-chip downstream"
              :title="`Show ${dep.name}`"
              @click="selectedName = dep.name"
            >
              {{ dep.name }}
            </button>
          </div>
        </div>

        <div v-if="eventsOfSelected.length" class="ri-sec">
          <h4>Events ({{ eventsOfSelected.length }})</h4>
          <div class="ri-events">
            <button
              v-for="(ev, idx) in eventsOfSelected"
              :key="idx"
              type="button"
              class="ri-ev"
              :title="`Open ${ev.name} in the editor`"
              @click="emit('open-file', ev.file_path, ev.line)"
            >
              <span class="ri-ev-kind">{{ eventKindLabel(ev.kind) }}</span>
              <span class="ri-ev-name">{{ ev.name }}</span>
              <span class="ri-ev-ln">line {{ ev.line }}</span>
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
/* The box has no ring of its own: its frame shows where the keyboard is. */
.rg-search:focus-within {
  border-color: var(--acc);
  outline: 2px solid var(--acc);
  outline-offset: 1px;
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
.rg-btn:focus-visible,
.ri-btn:focus-visible,
.ri-chip:focus-visible,
.ri-ev:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.rg-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 32px;
  text-align: center;
  color: var(--text-3);
  font-size: 13px;
  line-height: 1.5;
}
.rg-empty p { margin: 0; max-width: 420px; }
.rg-empty code { font-family: var(--font-mono); color: var(--text-2); }
.rg-empty.over { position: absolute; inset: 0; z-index: 2; pointer-events: none; }
.rg-empty-ico { color: var(--faint); }
.rg-legend {
  position: absolute;
  left: 12px;
  bottom: 10px;
  margin: 0;
  padding: 3px 8px;
  border-radius: 6px;
  background: var(--bg-1);
  border: 1px solid var(--border);
  font-size: 11px;
  color: var(--text-3);
  pointer-events: none;
}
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
.rg-edge { stroke: var(--faint); stroke-opacity: 0.6; stroke-width: 1.5; }
.rg-edge.hi { stroke: var(--acc); stroke-opacity: 1; stroke-width: 2.4; }
.rg-arrowhead { fill: var(--faint); fill-opacity: 0.8; }
.rg-arrowhead.hi { fill: var(--acc); fill-opacity: 1; }
.rg-node {
  position: absolute;
  display: block;
  background: var(--bg-1);
  border: 1px solid var(--border);
  border-top: 3px solid var(--accent);
  border-radius: 9px;
  padding: 9px 11px;
  color: var(--text-1);
  font: inherit;
  text-align: left;
  cursor: pointer;
  box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
  transition: border-color 0.15s, transform 0.15s;
}
.rg-node:hover { border-color: var(--border-strong); transform: translateY(-1px); }
.rg-node:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 2px;
}
.rg-node.selected {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--acc-soft), 0 10px 24px rgba(0, 0, 0, 0.5);
}
.rn-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}
.rn-name { font-size: 12.5px; font-family: var(--font-mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.rn-files { flex-shrink: 0; font-size: 10px; color: var(--text-3); }
.rn-cat { display: block; font-size: 10.5px; color: var(--text-3); margin-top: 2px; }
.rn-badges { display: flex; gap: 4px; margin-top: 7px; flex-wrap: wrap; }
.rn-pill {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 9.5px;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--bg-2);
  color: var(--text-2);
}
.rn-pill.ok { background: var(--ok-bg); color: var(--ok); }
.rn-pill.warn { background: var(--warn-bg); color: var(--warn); }
.rn-pill.nui { background: var(--info-bg); color: var(--info); }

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
.ri-btn.primary { background: var(--accent); border-color: var(--accent); color: var(--on-acc); }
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
.ri-check { align-items: flex-start; line-height: 1.4; }
.ri-check svg { flex-shrink: 0; margin-top: 2px; }
.ri-check.ok { color: var(--ok); }
.ri-check.warn { color: var(--warn); }
.ri-note { margin: -6px 0 0; font-size: 11px; line-height: 1.4; color: var(--text-3); }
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
button.ri-chip:hover { border-color: var(--accent); color: var(--accent); }
.ri-chip.missing { cursor: default; border-style: dashed; color: var(--text-3); }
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
.ri-ev-kind { flex-shrink: 0; color: var(--gold); font-family: var(--font-sans); font-size: 10px; }
.ri-ev-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ri-ev-ln { flex-shrink: 0; color: var(--text-3); font-family: var(--font-sans); }
</style>
