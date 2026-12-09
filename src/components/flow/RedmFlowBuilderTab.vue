<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  Workflow,
  Database,
  Plus,
  Trash2,
  Zap,
  Layers,
  Send,
  FileCode2,
  Sparkles,
  Table2,
  KeyRound,
  Cpu,
  Search,
  ZoomIn,
  ZoomOut,
  Maximize,
  LayoutGrid,
  Code2,
  X,
  Copy,
  Check,
  Undo2,
  Redo2,
  ChevronRight,
} from 'lucide-vue-next';
import { ctxShort, ctxTitle } from '@/composables/useContextBadge';
import {
  compileFlowToLua,
  compileServerDbLua,
  compileSqlSchema,
  createFlowNode,
  FLOW_NODE_CATALOG,
  FLOW_TEMPLATES,
  flowEdges,
  flowNodes,
  flowStudioState,
  type FlowEdge,
  type FlowNode,
  type FlowNodeCategory,
  type FlowNodeKind,
  sqlTables,
} from './flowModel';

const props = defineProps<{
  resourceName: string;
  /** Inside Resource Studio, whose header already has the view switch, framework, code view and save. */
  embedded?: boolean;
}>();

const emit = defineEmits<{
  (e: 'open-generated-file', payload: { path: string; name: string; content: string; context: string }): void;
  (e: 'wire-manifest', payload: { dbDriver: 'oxmysql' | 'feathersql'; includeNui?: boolean }): void;
  (e: 'toast', msg: string): void;
}>();

const NODE_W = 224;
const NODE_H = 88;

// Viewport Pan & Zoom (Middle-Click Drag / Right-Click Drag / Space+Drag / Scroll Wheel!)
const canvasEl = ref<HTMLElement | null>(null);
const panX = ref(48);
const panY = ref(68);
const zoom = ref(1);
const isPanning = ref(false);
const spaceHeld = ref(false);

// Selection & Rubberband Drag-to-Select Marquee
const selectedNodeIds = ref<string[]>([]);
const activeNodeId = ref<string | null>(null);
const marquee = ref<{ x: number; y: number; w: number; h: number } | null>(null);

// Live Drag-to-Wire Connection Preview
const draftWire = ref<{ fromId: string; x1: number; y1: number; x2: number; y2: number } | null>(null);

// Floating Drawers (so canvas stays 100% full-bleed until you need a drawer!)
const nodeBrowserOpen = ref(false);
const browserTab = ref<'nodes' | 'templates'>('nodes');
const browserCategory = ref<'all' | FlowNodeCategory>('all');
const browserSearch = ref('');
const browserInputRef = ref<HTMLInputElement | null>(null);
const chainFromNodeId = ref<string | null>(null);

// Full-Width Slide-Up Code Drawer (no more cramped 250px squished code column!)
const codeDrawerOpen = ref(false);
const codeDrawerTab = ref<'server' | 'client' | 'schema' | 'db'>('server');
const copiedCode = ref(false);

// Flow Undo / Redo History
const undoStack = ref<Array<{ nodes: FlowNode[]; edges: FlowEdge[] }>>([]);
const redoStack = ref<Array<{ nodes: FlowNode[]; edges: FlowEdge[] }>>([]);

function pushHistory() {
  undoStack.value.push({
    nodes: JSON.parse(JSON.stringify(flowNodes.value)),
    edges: JSON.parse(JSON.stringify(flowEdges.value)),
  });
  if (undoStack.value.length > 40) undoStack.value.shift();
  redoStack.value = [];
}

function undoFlow() {
  const prev = undoStack.value.pop();
  if (!prev) return;
  redoStack.value.push({
    nodes: JSON.parse(JSON.stringify(flowNodes.value)),
    edges: JSON.parse(JSON.stringify(flowEdges.value)),
  });
  flowNodes.value = prev.nodes;
  flowEdges.value = prev.edges;
}

function redoFlow() {
  const next = redoStack.value.pop();
  if (!next) return;
  undoStack.value.push({
    nodes: JSON.parse(JSON.stringify(flowNodes.value)),
    edges: JSON.parse(JSON.stringify(flowEdges.value)),
  });
  flowNodes.value = next.nodes;
  flowEdges.value = next.edges;
}

// SQL Table Designer State
const selectedTableId = ref<string | null>(sqlTables.value[0]?.id ?? null);
const newTableName = ref('');

const selectedNode = computed(
  () => flowNodes.value.find((n) => n.id === activeNodeId.value) ?? null
);
const selectedTable = computed(
  () => sqlTables.value.find((t) => t.id === selectedTableId.value) ?? null
);

const filteredCatalog = computed(() => {
  const q = browserSearch.value.trim().toLowerCase();
  return FLOW_NODE_CATALOG.filter((item) => {
    if (browserCategory.value !== 'all' && item.category !== browserCategory.value) return false;
    if (!q) return true;
    return (
      item.title.toLowerCase().includes(q) ||
      item.subtitle.toLowerCase().includes(q) ||
      item.category.toLowerCase().includes(q)
    );
  });
});

const compiledFlow = computed(() =>
  compileFlowToLua(
    flowNodes.value,
    flowStudioState.framework,
    flowStudioState.dbDriver,
    props.resourceName
  )
);
const compiledSql = computed(() => compileSqlSchema(sqlTables.value));
const compiledDbLua = computed(() => compileServerDbLua(sqlTables.value, flowStudioState.dbDriver));

const activeDrawerCode = computed(() => {
  if (codeDrawerTab.value === 'server') return compiledFlow.value.serverLua;
  if (codeDrawerTab.value === 'client') return compiledFlow.value.clientLua;
  if (codeDrawerTab.value === 'schema') return compiledSql.value;
  return compiledDbLua.value;
});

function screenToWorld(clientX: number, clientY: number) {
  const rect = canvasEl.value?.getBoundingClientRect();
  if (!rect) return { x: 0, y: 0 };
  return {
    x: (clientX - rect.left - panX.value) / zoom.value,
    y: (clientY - rect.top - panY.value) / zoom.value,
  };
}

function fitView() {
  if (!canvasEl.value || flowNodes.value.length === 0) {
    panX.value = 48;
    panY.value = 68;
    zoom.value = 1;
    return;
  }
  const rect = canvasEl.value.getBoundingClientRect();
  const minX = Math.min(...flowNodes.value.map((n) => n.x));
  const minY = Math.min(...flowNodes.value.map((n) => n.y));
  const maxX = Math.max(...flowNodes.value.map((n) => n.x + NODE_W));
  const maxY = Math.max(...flowNodes.value.map((n) => n.y + NODE_H));
  const contentW = Math.max(200, maxX - minX);
  const contentH = Math.max(120, maxY - minY);
  const pad = 72;
  const nextZoom = Math.min(
    1.15,
    Math.max(0.45, Math.min((rect.width - pad * 2) / contentW, (rect.height - pad * 2) / contentH))
  );
  zoom.value = Math.round(nextZoom * 100) / 100;
  panX.value = Math.round((rect.width - contentW * zoom.value) / 2 - minX * zoom.value);
  panY.value = Math.round((rect.height - contentH * zoom.value) / 2 - minY * zoom.value);
}

function autoArrangeNodes() {
  if (flowNodes.value.length === 0) return;
  pushHistory();
  // Topological column layout (Triggers -> Framework -> Database -> Actions)
  const colOrder: Record<FlowNodeCategory, number> = {
    trigger: 0,
    framework: 1,
    database: 2,
    action: 3,
  };
  const cols: FlowNode[][] = [[], [], [], []];
  for (const n of flowNodes.value) {
    cols[colOrder[n.category]].push(n);
  }
  cols.forEach((group, cIdx) => {
    group.forEach((n, rIdx) => {
      n.x = 48 + cIdx * 280;
      n.y = 70 + rIdx * 136;
    });
  });
  nextTick(fitView);
}

function openNodeBrowser(fromNodeId: string | null = null, tab: 'nodes' | 'templates' = 'nodes') {
  chainFromNodeId.value = fromNodeId;
  browserTab.value = tab;
  browserSearch.value = '';
  nodeBrowserOpen.value = true;
  nextTick(() => browserInputRef.value?.focus());
}

function loadTemplate(tplId: string) {
  const tpl = FLOW_TEMPLATES.find((t) => t.id === tplId);
  if (!tpl) return;
  pushHistory();
  const built = tpl.build();
  // Space nodes cleanly for generous readability
  built.nodes.forEach((n) => {
    n.x = Math.round(n.x * 1.15);
  });
  flowNodes.value = built.nodes;
  flowEdges.value = built.edges;
  activeNodeId.value = null;
  selectedNodeIds.value = [];
  nodeBrowserOpen.value = false;
  nextTick(fitView);
}

function addNodeFromBrowser(kind: FlowNodeKind) {
  pushHistory();
  const anchor = chainFromNodeId.value
    ? flowNodes.value.find((n) => n.id === chainFromNodeId.value)
    : selectedNode.value;
  let x = 140;
  let y = 140;
  if (anchor) {
    x = anchor.x + 280;
    y = anchor.y;
  } else if (canvasEl.value) {
    const rect = canvasEl.value.getBoundingClientRect();
    const center = screenToWorld(rect.left + rect.width / 2, rect.top + rect.height / 2);
    x = Math.round((center.x - NODE_W / 2) / 16) * 16;
    y = Math.round((center.y - NODE_H / 2) / 16) * 16;
  }

  const node = createFlowNode(kind, x, y);
  flowNodes.value = [...flowNodes.value, node];
  if (anchor) {
    flowEdges.value = [
      ...flowEdges.value,
      { id: `e_${Date.now()}`, from: anchor.id, to: node.id },
    ];
  }
  activeNodeId.value = node.id;
  selectedNodeIds.value = [node.id];
  nodeBrowserOpen.value = false;
  chainFromNodeId.value = null;
}

function deleteSelectedNodes(specificId?: string) {
  const ids = new Set(specificId ? [specificId] : selectedNodeIds.value.length ? selectedNodeIds.value : activeNodeId.value ? [activeNodeId.value] : []);
  if (ids.size === 0) return;
  pushHistory();
  flowNodes.value = flowNodes.value.filter((n) => !ids.has(n.id));
  flowEdges.value = flowEdges.value.filter((e) => !ids.has(e.from) && !ids.has(e.to));
  selectedNodeIds.value = selectedNodeIds.value.filter((id) => !ids.has(id));
  if (activeNodeId.value && ids.has(activeNodeId.value)) activeNodeId.value = null;
}

// ---------- Canvas Pan (Middle/Right/Space Drag) & Marquee (Left Drag) ----------
function onCanvasPointerDown(ev: PointerEvent) {
  // Middle mouse (1), Right mouse (2), or Space + Left mouse => Smooth Pan!
  if (ev.button === 1 || ev.button === 2 || (ev.button === 0 && spaceHeld.value)) {
    ev.preventDefault();
    isPanning.value = true;
    const startX = ev.clientX;
    const startY = ev.clientY;
    const origPanX = panX.value;
    const origPanY = panY.value;

    function onMove(e: PointerEvent) {
      panX.value = origPanX + (e.clientX - startX);
      panY.value = origPanY + (e.clientY - startY);
    }
    function onUp() {
      isPanning.value = false;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    }
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    return;
  }

  // Left click on empty canvas => Rubberband Drag-to-Select Marquee!
  if (ev.button === 0) {
    const startW = screenToWorld(ev.clientX, ev.clientY);
    let dragged = false;

    function onMove(e: PointerEvent) {
      const curW = screenToWorld(e.clientX, e.clientY);
      const x = Math.min(startW.x, curW.x);
      const y = Math.min(startW.y, curW.y);
      const w = Math.abs(curW.x - startW.x);
      const h = Math.abs(curW.y - startW.y);
      if (!dragged && (w > 5 || h > 5)) dragged = true;
      if (!dragged) return;
      marquee.value = { x, y, w, h };

      const hits: string[] = [];
      for (const n of flowNodes.value) {
        if (n.x < x + w && n.x + NODE_W > x && n.y < y + h && n.y + NODE_H > y) {
          hits.push(n.id);
        }
      }
      selectedNodeIds.value = hits;
      activeNodeId.value = hits.length === 1 ? hits[0] : null;
    }

    function onUp() {
      if (!dragged) {
        selectedNodeIds.value = [];
        activeNodeId.value = null;
        nodeBrowserOpen.value = false;
      }
      marquee.value = null;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    }
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  }
}

function onCanvasWheel(ev: WheelEvent) {
  ev.preventDefault();
  if (!canvasEl.value) return;
  const rect = canvasEl.value.getBoundingClientRect();
  const mouseX = ev.clientX - rect.left;
  const mouseY = ev.clientY - rect.top;
  const worldBeforeX = (mouseX - panX.value) / zoom.value;
  const worldBeforeY = (mouseY - panY.value) / zoom.value;

  const factor = ev.deltaY < 0 ? 1.1 : 0.91;
  const nextZ = Math.min(1.8, Math.max(0.4, Math.round(zoom.value * factor * 100) / 100));
  zoom.value = nextZ;
  panX.value = Math.round(mouseX - worldBeforeX * nextZ);
  panY.value = Math.round(mouseY - worldBeforeY * nextZ);
}

// ---------- Drag Node(s) ----------
function startDragNode(ev: PointerEvent, node: FlowNode) {
  if (ev.button === 1 || ev.button === 2 || spaceHeld.value) {
    onCanvasPointerDown(ev);
    return;
  }
  ev.stopPropagation();

  if (ev.shiftKey) {
    if (selectedNodeIds.value.includes(node.id)) {
      selectedNodeIds.value = selectedNodeIds.value.filter((id) => id !== node.id);
    } else {
      selectedNodeIds.value = [...selectedNodeIds.value, node.id];
    }
    activeNodeId.value = node.id;
    return;
  }

  if (!selectedNodeIds.value.includes(node.id)) {
    selectedNodeIds.value = [node.id];
  }
  activeNodeId.value = node.id;

  const moving = flowNodes.value.filter((n) => selectedNodeIds.value.includes(n.id));
  const origins = new Map(moving.map((n) => [n.id, { x: n.x, y: n.y }]));
  const startX = ev.clientX;
  const startY = ev.clientY;
  let moved = false;

  function onMove(e: PointerEvent) {
    const dx = (e.clientX - startX) / zoom.value;
    const dy = (e.clientY - startY) / zoom.value;
    if (!moved && (Math.abs(dx) > 3 || Math.abs(dy) > 3)) {
      moved = true;
      pushHistory();
    }
    if (!moved) return;
    for (const n of moving) {
      const o = origins.get(n.id)!;
      n.x = Math.round((o.x + dx) / 16) * 16;
      n.y = Math.round((o.y + dy) / 16) * 16;
    }
  }
  function onUp() {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  }
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

// ---------- Drag Live Bezier Wire from Output Port to Input Port ----------
function startDragWire(ev: PointerEvent, fromNode: FlowNode) {
  ev.stopPropagation();
  ev.preventDefault();
  const x1 = fromNode.x + NODE_W;
  const y1 = fromNode.y + NODE_H / 2;
  let moved = false;
  const startScreenX = ev.clientX;
  const startScreenY = ev.clientY;

  draftWire.value = { fromId: fromNode.id, x1, y1, x2: x1 + 24, y2: y1 };

  function onMove(e: PointerEvent) {
    if (Math.hypot(e.clientX - startScreenX, e.clientY - startScreenY) > 6) moved = true;
    const pt = screenToWorld(e.clientX, e.clientY);
    if (draftWire.value) {
      draftWire.value.x2 = pt.x;
      draftWire.value.y2 = pt.y;
    }
  }

  function onUp(e: PointerEvent) {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);

    if (!moved) {
      // Quick click on '+' output handle opens the searchable Node Browser chained from this node!
      draftWire.value = null;
      openNodeBrowser(fromNode.id, 'nodes');
      return;
    }

    const pt = screenToWorld(e.clientX, e.clientY);
    const target = flowNodes.value.find(
      (n) =>
        n.id !== fromNode.id &&
        pt.x >= n.x - 24 &&
        pt.x <= n.x + NODE_W + 12 &&
        pt.y >= n.y - 16 &&
        pt.y <= n.y + NODE_H + 16
    );
    if (target) {
      const exists = flowEdges.value.some((ed) => ed.from === fromNode.id && ed.to === target.id);
      if (!exists) {
        pushHistory();
        flowEdges.value = [
          ...flowEdges.value,
          { id: `e_${Date.now()}`, from: fromNode.id, to: target.id },
        ];
      }
    }
    draftWire.value = null;
  }

  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
  const dx = Math.max(54, Math.abs(x2 - x1) * 0.48);
  return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
}

function edgePath(fromId: string, toId: string): string {
  const a = flowNodes.value.find((n) => n.id === fromId);
  const b = flowNodes.value.find((n) => n.id === toId);
  if (!a || !b) return '';
  return bezierPath(a.x + NODE_W, a.y + NODE_H / 2, b.x, b.y + NODE_H / 2);
}

function edgeMidpoint(fromId: string, toId: string) {
  const a = flowNodes.value.find((n) => n.id === fromId);
  const b = flowNodes.value.find((n) => n.id === toId);
  if (!a || !b) return { x: 0, y: 0 };
  return {
    x: (a.x + NODE_W + b.x) / 2,
    y: (a.y + b.y + NODE_H) / 2,
  };
}

function removeEdge(edgeId: string) {
  pushHistory();
  flowEdges.value = flowEdges.value.filter((e) => e.id !== edgeId);
}

// ---------- SQL Schema Helpers ----------
function createTable() {
  const clean = newTableName.value.trim().toLowerCase().replace(/[^a-z0-9_]/g, '_');
  if (!clean) return;
  const id = `tbl_${Date.now()}`;
  sqlTables.value.push({
    id,
    name: clean,
    description: 'Custom RedM table',
    columns: [
      { id: `c_${Date.now()}_1`, name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true },
      { id: `c_${Date.now()}_2`, name: 'char_id', type: 'VARCHAR(64)', notNull: true },
    ],
  });
  selectedTableId.value = id;
  newTableName.value = '';
}

function deleteTable(id: string) {
  sqlTables.value = sqlTables.value.filter((t) => t.id !== id);
  if (selectedTableId.value === id) selectedTableId.value = sqlTables.value[0]?.id ?? null;
}

function addColumn(preset?: { name: string; type: 'INT' | 'VARCHAR(64)' | 'VARCHAR(128)' | 'DECIMAL(10,2)' | 'BOOLEAN' | 'TEXT' | 'JSON' | 'TIMESTAMP'; defaultVal?: string }) {
  if (!selectedTable.value) return;
  selectedTable.value.columns.push({
    id: `col_${Date.now()}_${Math.random().toString(36).slice(2, 4)}`,
    name: preset?.name ?? `field_${selectedTable.value.columns.length + 1}`,
    type: preset?.type ?? 'VARCHAR(64)',
    notNull: true,
    defaultVal: preset?.defaultVal,
  });
}

function removeColumn(colId: string) {
  if (!selectedTable.value) return;
  selectedTable.value.columns = selectedTable.value.columns.filter((c) => c.id !== colId);
}

// ---------- Export & Copy ----------
function copyDrawerCode() {
  navigator.clipboard?.writeText(activeDrawerCode.value);
  copiedCode.value = true;
  emit('toast', 'Copied generated code');
  window.setTimeout(() => (copiedCode.value = false), 1400);
}

function openActiveDrawerFile() {
  if (codeDrawerTab.value === 'server') {
    emit('open-generated-file', { path: 'playground/server/flow.lua', name: 'flow.lua (server)', content: compiledFlow.value.serverLua, context: 'server' });
  } else if (codeDrawerTab.value === 'client') {
    emit('open-generated-file', { path: 'playground/client/flow.lua', name: 'flow.lua (client)', content: compiledFlow.value.clientLua, context: 'client' });
  } else if (codeDrawerTab.value === 'schema') {
    emit('open-generated-file', { path: 'playground/sql/schema.sql', name: 'schema.sql', content: compiledSql.value, context: 'sql' });
  } else {
    emit('open-generated-file', { path: 'playground/server/db.lua', name: 'db.lua', content: compiledDbLua.value, context: 'server' });
  }
}

function exportClientServerFlow() {
  emit('open-generated-file', { path: 'playground/client/flow.lua', name: 'flow.lua (client)', content: compiledFlow.value.clientLua, context: 'client' });
  emit('open-generated-file', { path: 'playground/server/flow.lua', name: 'flow.lua (server)', content: compiledFlow.value.serverLua, context: 'server' });
  emit('toast', `Generated client/flow.lua & server/flow.lua (${flowStudioState.framework.toUpperCase()} + ${flowStudioState.dbDriver})`);
}

function exportServerDb() {
  emit('open-generated-file', { path: 'playground/sql/schema.sql', name: 'schema.sql', content: compiledSql.value, context: 'sql' });
  emit('open-generated-file', { path: 'playground/server/db.lua', name: 'db.lua', content: compiledDbLua.value, context: 'server' });
  emit('toast', `Generated sql/schema.sql & server/db.lua (${flowStudioState.dbDriver})`);
}

// Keyboard shortcuts (Space to pan, Ctrl+Z/Y undo/redo, Delete removes selected, Tab opens Node Browser)
function onKeyDown(ev: KeyboardEvent) {
  const tag = (ev.target as HTMLElement | null)?.tagName;
  if (tag && ['INPUT', 'TEXTAREA', 'SELECT'].includes(tag)) return;
  if (ev.code === 'Space') {
    spaceHeld.value = true;
  } else if ((ev.ctrlKey || ev.metaKey) && !ev.shiftKey && ev.key.toLowerCase() === 'z') {
    ev.preventDefault();
    undoFlow();
  } else if ((ev.ctrlKey || ev.metaKey) && (ev.key.toLowerCase() === 'y' || (ev.shiftKey && ev.key.toLowerCase() === 'z'))) {
    ev.preventDefault();
    redoFlow();
  } else if (ev.key === 'Delete' || ev.key === 'Backspace') {
    if (selectedNodeIds.value.length || activeNodeId.value) {
      ev.preventDefault();
      deleteSelectedNodes();
    }
  } else if (ev.key === 'Escape') {
    nodeBrowserOpen.value = false;
    activeNodeId.value = null;
  }
}

function onKeyUp(ev: KeyboardEvent) {
  if (ev.code === 'Space') spaceHeld.value = false;
}

onMounted(() => {
  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', onKeyUp);
  // Auto-tidy overlapping default layouts so every port is reachable on first open
  const overlaps = flowNodes.value.some((a, i) =>
    flowNodes.value.some((b, j) => j > i && Math.abs(a.x - b.x) < NODE_W + 24 && Math.abs(a.y - b.y) < NODE_H + 16)
  );
  if (overlaps) {
    autoArrangeNodes();
    undoStack.value = [];
  }
  nextTick(fitView);
});
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown);
  window.removeEventListener('keyup', onKeyUp);
});
</script>

<template>
  <div class="flow-studio">
    <!-- Clean Single-Row Studio Top Bar -->
    <header v-if="!embedded || flowStudioState.activeView === 'flow'" class="flow-bar">
      <div v-if="!embedded" class="seg">
        <button :class="{ active: flowStudioState.activeView === 'flow' }" @click="flowStudioState.activeView = 'flow'">
          <Workflow :size="14" /> Flow Canvas
        </button>
        <button :class="{ active: flowStudioState.activeView === 'sql' }" @click="flowStudioState.activeView = 'sql'">
          <Database :size="14" /> SQL Schema ({{ sqlTables.length }})
        </button>
      </div>

      <button
        v-if="flowStudioState.activeView === 'flow'"
        class="add-node-cta"
        @click="openNodeBrowser(activeNodeId, 'nodes')"
      >
        <Plus :size="14" /> Add Node
      </button>
      <button
        v-if="flowStudioState.activeView === 'flow'"
        class="tool-btn"
        @click="openNodeBrowser(null, 'templates')"
      >
        <Sparkles :size="13" /> Templates
      </button>

      <template v-if="!embedded">
      <div class="bar-div"></div>

      <div class="driver-pickers">
        <label class="inline-pick">
          <span>Framework</span>
          <select v-model="flowStudioState.framework">
            <option value="feather">Feather Core</option>
            <option value="vorp">VORP Core</option>
            <option value="bcc">BCC-Utils</option>
            <option value="rsg">RSG-Core</option>
          </select>
        </label>
        <label class="inline-pick">
          <span>DB</span>
          <select v-model="flowStudioState.dbDriver">
            <option value="oxmysql">oxmysql</option>
            <option value="feathersql">FeatherSQL</option>
          </select>
        </label>
      </div>

      <div class="spacer"></div>

      <button
        class="tool-btn"
        :class="{ active: codeDrawerOpen }"
        title="Toggle full-width Live Code Drawer (Client Lua, Server Lua, SQL, DB)"
        @click="codeDrawerOpen = !codeDrawerOpen"
      >
        <Code2 :size="14" /> Live Code
      </button>
      <button
        class="tool-btn"
        title="Auto-wire oxmysql/FeatherSQL & flow scripts into fxmanifest.lua"
        @click="emit('wire-manifest', { dbDriver: flowStudioState.dbDriver, includeNui: true })"
      >
        <Sparkles :size="13" /> Wire Manifest
      </button>
      <button v-if="flowStudioState.activeView === 'flow'" class="btn-primary" @click="exportClientServerFlow">
        <Code2 :size="14" /> Generate Lua
      </button>
      <button v-else class="btn-primary" @click="exportServerDb">
        <FileCode2 :size="14" /> Export SQL + DB
      </button>
      </template>
    </header>

    <!-- Main Studio Stage + Optional Full-Width Bottom Code Drawer -->
    <div class="studio-body">
      <!-- VIEW 1: Full-Bleed Infinite Pan/Zoom n8n Node Canvas -->
      <div
        v-if="flowStudioState.activeView === 'flow'"
        ref="canvasEl"
        class="flow-canvas"
        :class="{ panning: isPanning || spaceHeld }"
        @pointerdown="onCanvasPointerDown"
        @wheel="onCanvasWheel"
        @contextmenu.prevent
      >
        <!-- Infinite Transformed World Plane -->
        <div
          class="world-plane"
          :style="{ transform: `translate(${panX}px, ${panY}px) scale(${zoom})` }"
        >
          <!-- Rubberband Drag-to-Select Marquee -->
          <div
            v-if="marquee"
            class="marquee-box"
            :style="{
              left: `${marquee.x}px`,
              top: `${marquee.y}px`,
              width: `${marquee.w}px`,
              height: `${marquee.h}px`,
            }"
          ></div>

          <!-- Bezier Wires Layer -->
          <svg class="edges-svg">
            <g v-for="edge in flowEdges" :key="edge.id" class="edge-group" @click.stop="removeEdge(edge.id)">
              <path :d="edgePath(edge.from, edge.to)" class="edge-hit" />
              <path :d="edgePath(edge.from, edge.to)" class="edge-line" />
              <circle
                :cx="edgeMidpoint(edge.from, edge.to).x"
                :cy="edgeMidpoint(edge.from, edge.to).y"
                r="9"
                class="edge-del-bg"
              />
              <text
                :x="edgeMidpoint(edge.from, edge.to).x"
                :y="edgeMidpoint(edge.from, edge.to).y + 3.5"
                text-anchor="middle"
                class="edge-del-x"
              >
                ×
              </text>
            </g>

            <!-- Live Animated Wire Being Dragged -->
            <path
              v-if="draftWire"
              :d="bezierPath(draftWire.x1, draftWire.y1, draftWire.x2, draftWire.y2)"
              class="edge-draft"
            />
          </svg>

          <!-- Flow Nodes -->
          <div
            v-for="node in flowNodes"
            :key="node.id"
            class="flow-node"
            :class="[
              `cat-border-${node.category}`,
              {
                selected: selectedNodeIds.includes(node.id) || activeNodeId === node.id,
                'drop-ready': Boolean(draftWire && draftWire.fromId !== node.id),
              },
            ]"
            :style="{ left: `${node.x}px`, top: `${node.y}px`, width: `${NODE_W}px`, minHeight: `${NODE_H}px` }"
            @pointerdown="startDragNode($event, node)"
          >
            <!-- Left Input Handle -->
            <span class="port-in" title="Drop wire here to connect"></span>

            <div class="fn-head">
              <span class="fn-ico-box" :class="`bg-${node.category}`">
                <Zap v-if="node.category === 'trigger'" :size="14" />
                <Layers v-else-if="node.category === 'framework'" :size="14" />
                <Database v-else-if="node.category === 'database'" :size="14" />
                <Send v-else :size="14" />
              </span>
              <span class="fn-title">{{ node.title }}</span>
              <span class="ctx-badge" :class="`ctx-${node.side}`" :title="ctxTitle(node.side)">{{ ctxShort(node.side) }}</span>
            </div>

            <div class="fn-sub">{{ node.subtitle }}</div>

            <div class="fn-footer">
              <span class="fn-chip mono">
                {{
                  node.config.callbackName ||
                  node.config.table ||
                  node.config.item ||
                  node.config.command ||
                  (node.config.amount ? `${node.config.mode || 'remove'} $${node.config.amount}` : '') ||
                  node.config.action ||
                  flowStudioState.framework
                }}
              </span>
            </div>

            <!-- Right Output Handle: Drag to Connect OR Click to Chain New Node! -->
            <button
              class="port-out"
              title="Drag to connect to another node · Click to add next node"
              @pointerdown="startDragWire($event, node)"
            >
              <Plus :size="13" />
            </button>
          </div>
        </div>

        <!-- Floating Bottom-Left n8n Canvas Controls HUD -->
        <div class="canvas-hud" @pointerdown.stop>
          <button :disabled="undoStack.length === 0" title="Undo (Ctrl+Z)" @click="undoFlow"><Undo2 :size="15" /></button>
          <button :disabled="redoStack.length === 0" title="Redo (Ctrl+Y)" @click="redoFlow"><Redo2 :size="15" /></button>
          <div class="hud-div"></div>
          <button title="Zoom Out" @click="zoom = Math.max(0.4, +(zoom - 0.15).toFixed(2))"><ZoomOut :size="15" /></button>
          <span class="mono hud-pct">{{ Math.round(zoom * 100) }}%</span>
          <button title="Zoom In" @click="zoom = Math.min(1.8, +(zoom + 0.15).toFixed(2))"><ZoomIn :size="15" /></button>
          <div class="hud-div"></div>
          <button title="Fit All Nodes to View" @click="fitView"><Maximize :size="14" /> Fit</button>
          <button title="Auto-Arrange Cleanly" @click="autoArrangeNodes"><LayoutGrid :size="14" /> Arrange</button>
        </div>

        <div v-if="!codeDrawerOpen" class="canvas-help">
          Middle-drag / Right-drag / Space-drag to pan · Scroll to zoom · Left-drag box to multi-select · Drag <strong>+</strong> port to wire
        </div>

        <!-- Floating Searchable n8n Node Browser Drawer (Left Overlay — Zero Permanent Space Cost!) -->
        <aside v-if="nodeBrowserOpen" class="floating-browser" @pointerdown.stop>
          <div class="fb-head">
            <div class="fb-tabs">
              <button :class="{ active: browserTab === 'nodes' }" @click="browserTab = 'nodes'">Nodes</button>
              <button :class="{ active: browserTab === 'templates' }" @click="browserTab = 'templates'">Starter Flows</button>
            </div>
            <button class="icon-x" @click="nodeBrowserOpen = false"><X :size="15" /></button>
          </div>

          <template v-if="browserTab === 'nodes'">
            <div class="fb-search-wrap">
              <Search :size="14" class="muted" />
              <input
                ref="browserInputRef"
                v-model="browserSearch"
                placeholder="Search triggers, SQL, money, items…"
              />
            </div>

            <div class="fb-cats">
              <button :class="{ active: browserCategory === 'all' }" @click="browserCategory = 'all'">All</button>
              <button :class="{ active: browserCategory === 'trigger' }" @click="browserCategory = 'trigger'">Triggers</button>
              <button :class="{ active: browserCategory === 'framework' }" @click="browserCategory = 'framework'">Framework</button>
              <button :class="{ active: browserCategory === 'database' }" @click="browserCategory = 'database'">SQL</button>
              <button :class="{ active: browserCategory === 'action' }" @click="browserCategory = 'action'">Actions</button>
            </div>

            <div class="fb-list">
              <button
                v-for="item in filteredCatalog"
                :key="item.kind"
                class="fb-item"
                @click="addNodeFromBrowser(item.kind)"
              >
                <span class="fn-ico-box" :class="`bg-${item.category}`">
                  <Zap v-if="item.category === 'trigger'" :size="14" />
                  <Layers v-else-if="item.category === 'framework'" :size="14" />
                  <Database v-else-if="item.category === 'database'" :size="14" />
                  <Send v-else :size="14" />
                </span>
                <div class="fb-item-txt">
                  <strong>{{ item.title }}</strong>
                  <span>{{ item.subtitle }}</span>
                </div>
                <ChevronRight :size="14" class="muted" />
              </button>
            </div>
          </template>

          <div v-else class="fb-list">
            <button
              v-for="tpl in FLOW_TEMPLATES"
              :key="tpl.id"
              class="fb-tpl-card"
              @click="loadTemplate(tpl.id)"
            >
              <strong>{{ tpl.label }}</strong>
              <span>{{ tpl.desc }}</span>
            </button>
          </div>
        </aside>

        <!-- Floating Slide-Over Node Inspector (Right Overlay — ONLY Appears When a Node is Selected!) -->
        <aside v-if="selectedNode" class="floating-inspector" @pointerdown.stop>
          <div class="fi-head">
            <span class="fn-ico-box" :class="`bg-${selectedNode.category}`">
              <Zap v-if="selectedNode.category === 'trigger'" :size="14" />
              <Layers v-else-if="selectedNode.category === 'framework'" :size="14" />
              <Database v-else-if="selectedNode.category === 'database'" :size="14" />
              <Send v-else :size="14" />
            </span>
            <div class="fi-title-wrap">
              <strong>{{ selectedNode.title }}</strong>
              <span class="mono muted">{{ selectedNode.side.toUpperCase() }} · {{ selectedNode.category }}</span>
            </div>
            <button class="icon-x danger" title="Delete Node (Del)" @click="deleteSelectedNodes(selectedNode.id)">
              <Trash2 :size="15" />
            </button>
            <button class="icon-x" title="Close Inspector (Esc)" @click="activeNodeId = null">
              <X :size="15" />
            </button>
          </div>

          <div class="fi-body">
            <label class="fld">
              <span>Display Title</span>
              <input v-model="selectedNode.title" />
            </label>

            <!-- Human-Friendly Typed Controls per Node Kind -->
            <template v-if="selectedNode.kind === 'trigger_nui'">
              <label class="fld">
                <span>Visual NUI Button Callback Name</span>
                <input v-model="selectedNode.config.callbackName" class="mono" placeholder="selectItem" />
              </label>
              <label class="fld">
                <span>Server NetEvent Name</span>
                <input v-model="selectedNode.config.serverEvent" class="mono" placeholder="scout:flow:selectItem" />
              </label>
            </template>

            <template v-else-if="selectedNode.kind === 'trigger_prompt'">
              <label class="fld">
                <span>Prompt Label</span>
                <input v-model="selectedNode.config.label" />
              </label>
              <label class="fld">
                <span>RDR3 Control Key</span>
                <select v-model="selectedNode.config.controlHash" class="mono">
                  <option value="0x760A9C6F">[G] INPUT_INTERACT_OPTION1 (0x760A9C6F)</option>
                  <option value="0xCEFD9220">[E] INPUT_OPEN_DOOR (0xCEFD9220)</option>
                  <option value="0xE30CD707">[R] INPUT_RELOAD (0xE30CD707)</option>
                  <option value="0xD9D0E1C0">[SPACE] INPUT_JUMP (0xD9D0E1C0)</option>
                  <option value="0x4CC0E2FE">[B] INPUT_OPEN_SATCHEL (0x4CC0E2FE)</option>
                </select>
              </label>
              <label class="fld">
                <span>World Coordinates (x, y, z)</span>
                <input v-model="selectedNode.config.coords" class="mono" />
              </label>
              <label class="fld">
                <span>Activation Distance (meters)</span>
                <input v-model="selectedNode.config.distance" type="number" step="0.5" class="mono" />
              </label>
            </template>

            <template v-else-if="selectedNode.kind === 'fw_money'">
              <div class="fld-row">
                <label class="fld">
                  <span>Operation</span>
                  <select v-model="selectedNode.config.mode">
                    <option value="remove">Charge / Remove</option>
                    <option value="add">Reward / Add</option>
                  </select>
                </label>
                <label class="fld">
                  <span>Currency</span>
                  <select v-model="selectedNode.config.currency">
                    <option value="cash">Cash ($)</option>
                    <option value="gold">Gold Bars</option>
                  </select>
                </label>
              </div>
              <label class="fld">
                <span>Amount</span>
                <input v-model="selectedNode.config.amount" type="number" step="1" class="mono" />
              </label>
            </template>

            <template v-else-if="selectedNode.kind === 'fw_item'">
              <div class="fld-row">
                <label class="fld">
                  <span>Action</span>
                  <select v-model="selectedNode.config.mode">
                    <option value="add">Give Item</option>
                    <option value="remove">Take Item</option>
                  </select>
                </label>
                <label class="fld">
                  <span>Quantity</span>
                  <input v-model="selectedNode.config.count" type="number" min="1" class="mono" />
                </label>
              </div>
              <label class="fld">
                <span>Item ID</span>
                <input v-model="selectedNode.config.item" class="mono" />
              </label>
            </template>

            <template v-else-if="selectedNode.category === 'database'">
              <label class="fld">
                <span>Target SQL Table ({{ flowStudioState.dbDriver }})</span>
                <select v-model="selectedNode.config.table" class="mono">
                  <option v-for="t in sqlTables" :key="t.id" :value="t.name">{{ t.name }}</option>
                  <option v-if="!sqlTables.some((t) => t.name === selectedNode!.config.table)" :value="selectedNode.config.table">
                    {{ selectedNode.config.table }}
                  </option>
                </select>
              </label>
              <label v-if="selectedNode.config.columns !== undefined" class="fld">
                <span>Insert Columns (auto-parameterized ?)</span>
                <input v-model="selectedNode.config.columns" class="mono" />
              </label>
              <label v-if="selectedNode.config.whereCol !== undefined" class="fld">
                <span>Filter WHERE Column</span>
                <input v-model="selectedNode.config.whereCol" class="mono" />
              </label>
              <label v-if="selectedNode.config.setCol !== undefined" class="fld">
                <span>Set Column = Value</span>
                <div class="fld-row">
                  <input v-model="selectedNode.config.setCol" class="mono" placeholder="status" />
                  <input v-model="selectedNode.config.setVal" class="mono" placeholder="completed" />
                </div>
              </label>
            </template>

            <!-- Fallback Clean Inputs for Remaining Nodes -->
            <template v-else>
              <label v-for="key in Object.keys(selectedNode.config)" :key="key" class="fld">
                <span>{{ key }}</span>
                <input v-model="selectedNode.config[key]" class="mono" />
              </label>
            </template>

            <button class="chain-btn" @click="openNodeBrowser(selectedNode.id, 'nodes')">
              <Plus :size="14" /> Add Next Connected Step
            </button>
          </div>
        </aside>
      </div>

      <!-- VIEW 2: Full-Width Spacious Supabase-Style Visual SQL Schema Designer -->
      <div v-else class="sql-grid">
        <aside class="sql-rail">
          <div class="sec-head"><Table2 :size="13" /> Tables ({{ sqlTables.length }})</div>
          <div class="new-tbl-row">
            <input v-model="newTableName" placeholder="new_table_name…" @keydown.enter="createTable" />
            <button class="add-btn" title="Create Table" @click="createTable"><Plus :size="14" /></button>
          </div>
          <div class="tbl-list">
            <div
              v-for="tbl in sqlTables"
              :key="tbl.id"
              class="tbl-row"
              :class="{ active: selectedTableId === tbl.id }"
              @click="selectedTableId = tbl.id"
            >
              <Table2 :size="14" class="ico-database" />
              <span class="mono">{{ tbl.name }}</span>
              <span class="col-cnt">{{ tbl.columns.length }}</span>
              <button class="icon-x danger sm" @click.stop="deleteTable(tbl.id)"><Trash2 :size="12" /></button>
            </div>
          </div>
        </aside>

        <div class="sql-editor-pane">
          <template v-if="selectedTable">
            <div class="sql-tbl-head">
              <div class="sql-tbl-meta">
                <input v-model="selectedTable.name" class="tbl-title-in mono" />
                <input v-model="selectedTable.description" class="tbl-desc-in" placeholder="Describe what this table stores…" />
              </div>
              <div class="sql-head-btns">
                <button class="tool-btn" @click="codeDrawerOpen = true; codeDrawerTab = 'schema'">
                  <Code2 :size="13" /> View SQL
                </button>
                <button class="btn-primary" @click="addColumn()">
                  <Plus :size="14" /> Add Column
                </button>
              </div>
            </div>

            <!-- Quick-Add RedM Preset Columns -->
            <div class="preset-col-bar">
              <span class="muted">Quick-add RedM columns:</span>
              <button @click="addColumn({ name: 'char_id', type: 'VARCHAR(64)' })">+ char_id</button>
              <button @click="addColumn({ name: 'identifier', type: 'VARCHAR(64)' })">+ identifier</button>
              <button @click="addColumn({ name: 'coords', type: 'JSON' })">+ coords (JSON)</button>
              <button @click="addColumn({ name: 'metadata', type: 'JSON' })">+ metadata (JSON)</button>
              <button @click="addColumn({ name: 'created_at', type: 'TIMESTAMP', defaultVal: 'CURRENT_TIMESTAMP' })">+ created_at</button>
            </div>

            <div class="col-table">
              <div class="col-head-row">
                <span>Column Name</span>
                <span>SQL Data Type</span>
                <span>Default Value</span>
                <span>Constraints</span>
                <span></span>
              </div>
              <div v-for="col in selectedTable.columns" :key="col.id" class="col-row">
                <input v-model="col.name" class="mono" />
                <select v-model="col.type" class="mono">
                  <option value="INT">INT</option>
                  <option value="VARCHAR(64)">VARCHAR(64)</option>
                  <option value="VARCHAR(128)">VARCHAR(128)</option>
                  <option value="DECIMAL(10,2)">DECIMAL(10,2)</option>
                  <option value="BOOLEAN">BOOLEAN</option>
                  <option value="TEXT">TEXT</option>
                  <option value="JSON">JSON</option>
                  <option value="TIMESTAMP">TIMESTAMP</option>
                </select>
                <input v-model="col.defaultVal" class="mono" placeholder="NULL" />
                <div class="flag-pills">
                  <button :class="{ on: col.primary }" title="Primary Key" @click="col.primary = !col.primary">
                    <KeyRound :size="12" /> PK
                  </button>
                  <button :class="{ on: col.notNull }" title="NOT NULL" @click="col.notNull = !col.notNull">NN</button>
                  <button :class="{ on: col.autoInc }" title="AUTO_INCREMENT" @click="col.autoInc = !col.autoInc">AI</button>
                </div>
                <button class="icon-x danger sm" title="Remove column" @click="removeColumn(col.id)">
                  <Trash2 :size="13" />
                </button>
              </div>
            </div>
          </template>
        </div>
      </div>

      <!-- Spacious Full-Width Slide-Up Live Code Drawer (Readable, Zero Cramped Wrapping!) -->
      <section v-if="codeDrawerOpen" class="code-drawer">
        <div class="cd-head">
          <div class="cd-tabs">
            <button :class="{ active: codeDrawerTab === 'server' }" @click="codeDrawerTab = 'server'">
              server/flow.lua
            </button>
            <button :class="{ active: codeDrawerTab === 'client' }" @click="codeDrawerTab = 'client'">
              client/flow.lua
            </button>
            <button :class="{ active: codeDrawerTab === 'schema' }" @click="codeDrawerTab = 'schema'">
              sql/schema.sql
            </button>
            <button :class="{ active: codeDrawerTab === 'db' }" @click="codeDrawerTab = 'db'">
              server/db.lua ({{ flowStudioState.dbDriver }})
            </button>
          </div>
          <div class="cd-actions">
            <button class="tool-btn" @click="copyDrawerCode">
              <Check v-if="copiedCode" :size="13" class="ok" />
              <Copy v-else :size="13" />
              {{ copiedCode ? 'Copied' : 'Copy' }}
            </button>
            <button class="btn-primary" @click="openActiveDrawerFile">
              <FileCode2 :size="13" /> Open in Code Editor
            </button>
            <button class="icon-x" title="Close Code Drawer" @click="codeDrawerOpen = false">
              <X :size="15" />
            </button>
          </div>
        </div>
        <pre class="cd-pre mono">{{ activeDrawerCode }}</pre>
      </section>
    </div>
  </div>
</template>

<style scoped>
.flow-studio {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--code);
}
.mono { font-family: var(--mono); }
.muted { color: var(--muted); }
.ok { color: var(--ok); }
.spacer { flex: 1; }

.flow-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 6px 12px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  flex-shrink: 0;
}
.bar-div { width: 1px; height: 20px; background: var(--line2); }
.seg {
  display: flex;
  gap: 2px;
  padding: 2px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.seg button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}
.seg button.active { background: var(--acc-soft); color: var(--acc); font-weight: 600; }

.add-node-cta {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 11px;
  border-radius: 7px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.add-node-cta:hover { background: var(--acc); color: var(--on-acc); }

.driver-pickers { display: flex; align-items: center; gap: 8px; }
.inline-pick { display: inline-flex; align-items: center; gap: 6px; font-size: 11.5px; color: var(--muted); }
.inline-pick select {
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 11.5px;
  outline: none;
}

.tool-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 12px;
  cursor: pointer;
}
.tool-btn:hover { border-color: var(--acc-border); }
.tool-btn.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); }
.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 12px;
  border-radius: 7px;
  border: none;
  background: var(--acc);
  color: var(--on-acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.studio-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  position: relative;
}

/* Full-Bleed Infinite Pan & Zoom Canvas */
.flow-canvas {
  flex: 1;
  min-height: 0;
  position: relative;
  overflow: hidden;
  background-color: #100f0e;
  background-image: radial-gradient(rgba(255, 255, 255, 0.11) 1px, transparent 1px);
  background-size: 22px 22px;
  cursor: default;
}
.flow-canvas.panning { cursor: grabbing !important; }

.world-plane {
  position: absolute;
  top: 0;
  left: 0;
  transform-origin: 0 0;
  width: 1px;
  height: 1px;
}

.marquee-box {
  position: absolute;
  border: 1.5px dashed var(--acc);
  background: rgba(231, 107, 107, 0.16);
  border-radius: 6px;
  z-index: 900;
  pointer-events: none;
}

.edges-svg {
  position: absolute;
  top: -2000px;
  left: -2000px;
  width: 6000px;
  height: 6000px;
  overflow: visible;
  pointer-events: none;
  transform: translate(2000px, 2000px);
}
.edge-group { pointer-events: stroke; cursor: pointer; }
.edge-hit { fill: none; stroke: transparent; stroke-width: 16; }
.edge-line { fill: none; stroke: rgba(231, 107, 107, 0.78); stroke-width: 2.4; transition: stroke 120ms; }
.edge-del-bg { fill: #1b1a18; stroke: var(--acc); stroke-width: 1.4; opacity: 0; transition: opacity 120ms; pointer-events: all; }
.edge-del-x { fill: #ffffff; font-size: 12px; font-weight: 700; opacity: 0; pointer-events: none; transition: opacity 120ms; }
.edge-group:hover .edge-line { stroke: #ffffff; stroke-width: 3; }
.edge-group:hover .edge-del-bg,
.edge-group:hover .edge-del-x { opacity: 1; }
.edge-draft { fill: none; stroke: var(--ok); stroke-width: 2.4; stroke-dasharray: 6 4; }

.flow-node {
  position: absolute;
  padding: 11px 13px;
  border-radius: 11px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45), var(--hairline);
  cursor: grab;
  display: flex;
  flex-direction: column;
  gap: 5px;
  user-select: none;
}
.flow-node:active { cursor: grabbing; }
.flow-node.selected { outline: 2px solid var(--acc); outline-offset: 2px; }
.flow-node.drop-ready:hover { outline: 2px solid var(--ok); outline-offset: 2px; }
.cat-border-trigger { border-top: 3px solid #e76b6b; }
.cat-border-framework { border-top: 3px solid #e0a44a; }
.cat-border-database { border-top: 3px solid #b48ce8; }
.cat-border-action { border-top: 3px solid #6fb98a; }

.fn-head { display: flex; align-items: center; gap: 7px; }
.fn-ico-box {
  width: 24px;
  height: 24px;
  border-radius: 6px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
.bg-trigger { background: rgba(231, 107, 107, 0.16); color: #f08a8a; }
.bg-framework { background: rgba(224, 164, 74, 0.16); color: #f0bc68; }
.bg-database { background: rgba(180, 140, 232, 0.16); color: #caa8f5; }
.bg-action { background: rgba(111, 185, 138, 0.16); color: #9fd8ae; }
.ico-database { color: #caa8f5; flex-shrink: 0; }

.fn-title { flex: 1; font-size: 12.5px; font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fn-sub { font-size: 11px; color: var(--muted); line-height: 1.35; }
.fn-footer { display: flex; align-items: center; gap: 6px; }
.fn-chip {
  font-size: 10.5px;
  color: var(--acc);
  background: var(--code);
  border: 1px solid var(--line);
  padding: 2px 7px;
  border-radius: 5px;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.port-in {
  position: absolute;
  left: -7px;
  top: calc(50% - 6px);
  width: 12px;
  height: 12px;
  border-radius: 50%;
  background: var(--bar);
  border: 2px solid var(--line2);
}
.port-out {
  position: absolute;
  right: -13px;
  top: calc(50% - 13px);
  width: 26px;
  height: 26px;
  border-radius: 50%;
  border: 1.5px solid var(--acc-border);
  background: var(--surface);
  color: var(--text);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: crosshair;
  box-shadow: var(--shadow-sm);
}
.port-out:hover { background: var(--acc); color: var(--on-acc); border-color: var(--acc); transform: scale(1.08); }

/* Floating Bottom-Left n8n Canvas Controls HUD */
.canvas-hud {
  position: absolute;
  bottom: 14px;
  left: 14px;
  z-index: 400;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 4px 6px;
  border-radius: 10px;
  background: rgba(24, 22, 20, 0.94);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
}
.canvas-hud button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 5px 8px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 11.5px;
  cursor: pointer;
}
.canvas-hud button:hover:not(:disabled) { background: var(--chip); }
.canvas-hud button:disabled { opacity: 0.35; cursor: not-allowed; }
.hud-div { width: 1px; height: 18px; background: var(--line2); margin: 0 2px; }
.hud-pct { font-size: 11px; color: var(--muted); min-width: 38px; text-align: center; }

.canvas-help {
  position: absolute;
  bottom: 16px;
  right: 16px;
  z-index: 350;
  padding: 5px 11px;
  border-radius: 8px;
  background: rgba(18, 17, 16, 0.86);
  border: 1px solid var(--line);
  color: var(--muted);
  font-size: 11px;
  pointer-events: none;
}

/* Floating Searchable Node Browser (Left Overlay) */
.floating-browser {
  position: absolute;
  top: 12px;
  left: 12px;
  bottom: 64px;
  width: 310px;
  z-index: 500;
  display: flex;
  flex-direction: column;
  border-radius: 12px;
  background: rgba(24, 22, 20, 0.97);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  overflow: hidden;
}
.fb-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 10px;
  border-bottom: 1px solid var(--line);
}
.fb-tabs { display: flex; gap: 4px; }
.fb-tabs button {
  padding: 4px 10px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.fb-tabs button.active { background: var(--acc-soft); color: var(--acc); }
.fb-search-wrap {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 8px 10px 6px;
  padding: 6px 9px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line2);
}
.fb-search-wrap input {
  flex: 1;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.fb-cats {
  display: flex;
  gap: 4px;
  padding: 0 10px 8px;
  flex-wrap: wrap;
}
.fb-cats button {
  padding: 3px 8px;
  border-radius: 999px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--muted);
  font-size: 10.5px;
  cursor: pointer;
}
.fb-cats button.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); font-weight: 600; }

.fb-list {
  flex: 1;
  overflow-y: auto;
  padding: 4px 10px 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.fb-item {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 9px;
  border-radius: 8px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text);
  cursor: pointer;
  text-align: left;
}
.fb-item:hover { border-color: var(--acc-border); background: var(--surface); }
.fb-item-txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.fb-item-txt strong { font-size: 12px; }
.fb-item-txt span { font-size: 10.5px; color: var(--muted); }

.fb-tpl-card {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 11px;
  border-radius: 9px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.fb-tpl-card:hover { border-color: var(--acc-border); background: var(--surface); }
.fb-tpl-card strong { font-size: 12.5px; color: var(--acc); }
.fb-tpl-card span { font-size: 11px; color: var(--muted); line-height: 1.4; }

/* Floating Slide-Over Node Inspector (Right Overlay — ONLY when selected) */
.floating-inspector {
  position: absolute;
  top: 12px;
  right: 12px;
  max-height: calc(100% - 66px);
  width: 310px;
  z-index: 500;
  display: flex;
  flex-direction: column;
  border-radius: 12px;
  background: rgba(24, 22, 20, 0.97);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  overflow: hidden;
}
.fi-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--line);
}
.fi-title-wrap { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.fi-title-wrap strong { font-size: 13px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.fi-title-wrap span { font-size: 10px; }
.fi-body {
  padding: 12px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.fld { display: flex; flex-direction: column; gap: 4px; font-size: 11px; color: var(--muted); }
.fld input,
.fld select {
  width: 100%;
  padding: 6px 9px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.fld input:focus,
.fld select:focus { border-color: var(--acc-border); }
.fld-row { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.chain-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 8px;
  border-radius: 8px;
  border: 1px dashed var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  margin-top: 4px;
}

.icon-x {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.icon-x:hover { background: var(--chip); color: var(--text); }
.icon-x.danger:hover { color: var(--err); }
.icon-x.sm { width: 22px; height: 22px; }

/* Full-Width Spacious SQL Schema Designer */
.sql-grid {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 230px minmax(0, 1fr);
  overflow: hidden;
}
.sql-rail {
  padding: 12px;
  background: var(--bar);
  border-right: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 9px;
  overflow-y: auto;
}
.sec-head {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--muted);
}
.new-tbl-row { display: flex; gap: 5px; }
.new-tbl-row input {
  flex: 1;
  min-width: 0;
  padding: 6px 9px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.add-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  border-radius: 7px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  cursor: pointer;
}
.tbl-list { display: flex; flex-direction: column; gap: 4px; }
.tbl-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 7px 9px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
  cursor: pointer;
  font-size: 12px;
}
.tbl-row.active { border-color: var(--acc-border); background: var(--surface); }
.tbl-row .mono { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.col-cnt { font-family: var(--mono); font-size: 10.5px; color: var(--faint); }

.sql-editor-pane {
  padding: 18px 22px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.sql-tbl-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
.sql-tbl-meta { flex: 1; min-width: 0; }
.sql-head-btns { display: flex; gap: 8px; flex-shrink: 0; }
.tbl-title-in {
  display: block;
  width: 100%;
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  color: var(--text);
  font-size: 18px;
  font-weight: 700;
  padding: 2px 6px;
  outline: none;
}
.tbl-title-in:focus { border-color: var(--line2); background: var(--surface); }
.tbl-desc-in {
  display: block;
  width: 100%;
  margin-top: 3px;
  background: transparent;
  border: none;
  color: var(--muted);
  font-size: 12.5px;
  padding: 2px 6px;
  outline: none;
}

.preset-col-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 11.5px;
}
.preset-col-bar button {
  padding: 3px 9px;
  border-radius: 999px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text2);
  font-family: var(--mono);
  font-size: 11px;
  cursor: pointer;
}
.preset-col-bar button:hover { border-color: var(--acc-border); color: var(--acc); }

.col-table { display: flex; flex-direction: column; gap: 6px; }
.col-head-row,
.col-row {
  display: grid;
  grid-template-columns: 1.3fr 1.2fr 1fr 142px 28px;
  align-items: center;
  gap: 8px;
}
.col-head-row {
  font-size: 10.5px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--faint);
  padding: 0 8px;
}
.col-row {
  padding: 7px 8px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line);
}
.col-row input,
.col-row select {
  width: 100%;
  min-width: 0;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  outline: none;
}
.flag-pills { display: flex; gap: 4px; }
.flag-pills button {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--muted);
  font-family: var(--mono);
  font-size: 10.5px;
  cursor: pointer;
}
.flag-pills button.on { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); font-weight: 700; }

/* Full-Width Spacious Slide-Up Code Drawer */
.code-drawer {
  height: 245px;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  background: var(--bar);
  border-top: 1px solid var(--acc-border);
  z-index: 600;
}
.cd-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 6px 12px;
  border-bottom: 1px solid var(--line);
}
.cd-tabs,
.cd-actions { display: flex; align-items: center; gap: 6px; }
.cd-tabs button {
  padding: 4px 10px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 11.5px;
  cursor: pointer;
}
.cd-tabs button.active { background: var(--code); border-color: var(--line2); color: var(--text); font-weight: 600; }
.cd-pre {
  flex: 1;
  margin: 0;
  padding: 12px 16px;
  background: var(--code);
  color: var(--text);
  font-size: 12px;
  line-height: 1.55;
  overflow: auto;
  white-space: pre;
}
</style>
