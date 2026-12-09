<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  Square,
  Type,
  AlignLeft,
  MousePointerClick,
  Activity,
  TextCursorInput,
  Tag,
  Minus,
  Copy,
  Trash2,
  ArrowUp,
  ArrowDown,
  AlignHorizontalJustifyStart,
  AlignHorizontalJustifyCenter,
  AlignHorizontalJustifyEnd,
  AlignVerticalJustifyStart,
  AlignVerticalJustifyCenter,
  AlignVerticalJustifyEnd,
  Layers,
  Sparkles,
  FileCode2,
  Cpu,
  Undo2,
  Redo2,
  Group,
  Ungroup,
} from 'lucide-vue-next';
import {
  createDefaultWidget,
  nextWidgetId,
  nuiClipboard,
  nuiRedoStack,
  nuiUndoStack,
  NUI_TEMPLATES,
  redoNuiDesign,
  snapshotNuiHistory,
  undoNuiDesign,
  type NuiFontChoice,
  type NuiWidget,
  type NuiWidgetType,
} from './nuiDesignerModel';

const props = defineProps<{
  modelValue: NuiWidget[];
  resourceName: string;
  backdrop: 'frontier' | 'dark' | 'checker';
  snapGrid: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', widgets: NuiWidget[]): void;
  (e: 'push-html'): void;
  (e: 'generate-lua'): void;
  (e: 'wire-all'): void;
  (e: 'switch-preview'): void;
}>();

const STAGE_W = 800;
const STAGE_H = 460;
const GRID_SIZE = 8;

const selectedIds = ref<string[]>(
  props.modelValue[1] ? [props.modelValue[1].id] : props.modelValue[0] ? [props.modelValue[0].id] : []
);
const editingId = ref<string | null>(null);
const inlineInputRef = ref<HTMLInputElement | null>(null);
const viewportEl = ref<HTMLElement | null>(null);
const stageEl = ref<HTMLElement | null>(null);
const stageScale = ref(1);
const panX = ref(0);
const panY = ref(0);
const isPanning = ref(false);
const guideX = ref<number | null>(null);
const guideY = ref<number | null>(null);
const marquee = ref<{ x: number; y: number; w: number; h: number } | null>(null);

function startPanViewport(ev: PointerEvent) {
  ev.preventDefault();
  isPanning.value = true;
  const startX = ev.clientX;
  const startY = ev.clientY;
  const ox = panX.value;
  const oy = panY.value;
  function onMove(e: PointerEvent) {
    panX.value = ox + (e.clientX - startX);
    panY.value = oy + (e.clientY - startY);
  }
  function onUp() {
    isPanning.value = false;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  }
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

function onViewportPointerDown(ev: PointerEvent) {
  if (ev.button === 1 || ev.button === 2) {
    startPanViewport(ev);
    return;
  }
  if (ev.target === viewportEl.value) {
    selectedIds.value = [];
    editingId.value = null;
  }
}

function onViewportWheel(ev: WheelEvent) {
  ev.preventDefault();
  const delta = ev.deltaY < 0 ? 0.08 : -0.08;
  stageScale.value = Math.min(1.6, Math.max(0.35, Math.round((stageScale.value + delta) * 100) / 100));
}

function resetCanvasView() {
  panX.value = 0;
  panY.value = 0;
  recomputeStageScale();
}

function startStageMarquee(ev: PointerEvent) {
  if (ev.button === 1 || ev.button === 2) {
    startPanViewport(ev);
    return;
  }
  if (ev.button !== 0 || !stageEl.value) return;
  editingId.value = null;
  const rect = stageEl.value.getBoundingClientRect();
  const s = stageScale.value || 1;
  const startX = (ev.clientX - rect.left) / s;
  const startY = (ev.clientY - rect.top) / s;
  const additive = ev.shiftKey;
  const initialSet = new Set(additive ? selectedIds.value : []);
  let dragged = false;

  function onMove(e: PointerEvent) {
    const curX = (e.clientX - rect.left) / s;
    const curY = (e.clientY - rect.top) / s;
    const x = Math.min(startX, curX);
    const y = Math.min(startY, curY);
    const w = Math.abs(curX - startX);
    const h = Math.abs(curY - startY);
    if (!dragged && (w > 4 || h > 4)) dragged = true;
    if (!dragged) return;
    marquee.value = { x, y, w, h };

    const hit = new Set(initialSet);
    for (const item of props.modelValue) {
      const overlaps =
        item.x < x + w &&
        item.x + item.w > x &&
        item.y < y + h &&
        item.y + item.h > y;
      if (overlaps) hit.add(item.id);
    }
    selectedIds.value = Array.from(hit);
  }

  function onUp() {
    if (!dragged && !additive) {
      selectedIds.value = [];
    }
    marquee.value = null;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  }
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

const primarySelectedId = computed(() => selectedIds.value[selectedIds.value.length - 1] ?? null);
const selectedWidget = computed(
  () => props.modelValue.find((w) => w.id === primarySelectedId.value) ?? null
);
const selectedWidgets = computed(() =>
  props.modelValue.filter((w) => selectedIds.value.includes(w.id))
);

const canGroup = computed(() => selectedIds.value.length >= 2);
const canUngroup = computed(() => selectedWidgets.value.some((w) => Boolean(w.groupId)));

let resizeObs: ResizeObserver | null = null;
function recomputeStageScale() {
  if (!viewportEl.value) return;
  const availW = Math.max(240, viewportEl.value.clientWidth - 28);
  const availH = Math.max(180, viewportEl.value.clientHeight - 44);
  stageScale.value = Math.min(1, Math.max(0.38, Math.min(availW / STAGE_W, availH / STAGE_H)));
}

const sortedLayers = computed(() => [...props.modelValue].sort((a, b) => b.z - a.z));

const PALETTE_ITEMS: Array<{ type: NuiWidgetType; label: string; icon: unknown }> = [
  { type: 'panel', label: 'Panel', icon: Square },
  { type: 'heading', label: 'Heading', icon: Type },
  { type: 'text', label: 'Text', icon: AlignLeft },
  { type: 'button', label: 'Button', icon: MousePointerClick },
  { type: 'progress', label: 'Stat Bar', icon: Activity },
  { type: 'input', label: 'Input', icon: TextCursorInput },
  { type: 'badge', label: 'Badge', icon: Tag },
  { type: 'divider', label: 'Divider', icon: Minus },
];

function updateWidgets(next: NuiWidget[], recordHistory = false) {
  if (recordHistory) snapshotNuiHistory(props.modelValue);
  emit('update:modelValue', next);
}

function selectWidget(w: NuiWidget, additive = false) {
  const groupMembers = w.groupId
    ? props.modelValue.filter((x) => x.groupId === w.groupId).map((x) => x.id)
    : [w.id];
  if (additive) {
    const set = new Set(selectedIds.value);
    const already = groupMembers.every((id) => set.has(id));
    if (already) {
      groupMembers.forEach((id) => set.delete(id));
    } else {
      groupMembers.forEach((id) => set.add(id));
    }
    selectedIds.value = Array.from(set);
  } else {
    selectedIds.value = groupMembers;
  }
}

function patchSelected(patch: Partial<NuiWidget>, recordHistory = true) {
  if (!primarySelectedId.value) return;
  updateWidgets(
    props.modelValue.map((w) => (w.id === primarySelectedId.value ? { ...w, ...patch } : w)),
    recordHistory
  );
}

function snap(v: number): number {
  return props.snapGrid ? Math.round(v / GRID_SIZE) * GRID_SIZE : Math.round(v);
}

function addWidget(type: NuiWidgetType, x?: number, y?: number) {
  const maxZ = props.modelValue.reduce((acc, w) => Math.max(acc, w.z), 0);
  const w = createDefaultWidget(
    type,
    x !== undefined ? snap(x) : snap(80 + (props.modelValue.length % 6) * 20),
    y !== undefined ? snap(y) : snap(80 + (props.modelValue.length % 6) * 18),
    type === 'panel' ? 1 : maxZ + 1
  );
  updateWidgets([...props.modelValue, w], true);
  selectedIds.value = [w.id];
}

function applyTemplate(tplId: string) {
  const tpl = NUI_TEMPLATES.find((t) => t.id === tplId);
  if (!tpl) return;
  const fresh = tpl.build();
  updateWidgets(fresh, true);
  selectedIds.value = fresh[1] ? [fresh[1].id] : fresh[0] ? [fresh[0].id] : [];
  editingId.value = null;
}

function groupSelected() {
  if (selectedIds.value.length < 2) return;
  const gid = `grp_${Date.now().toString(36)}`;
  const idSet = new Set(selectedIds.value);
  updateWidgets(
    props.modelValue.map((w) => (idSet.has(w.id) ? { ...w, groupId: gid } : w)),
    true
  );
}

function ungroupSelected() {
  const gids = new Set(selectedWidgets.value.map((w) => w.groupId).filter(Boolean));
  if (gids.size === 0) return;
  updateWidgets(
    props.modelValue.map((w) => (w.groupId && gids.has(w.groupId) ? { ...w, groupId: undefined } : w)),
    true
  );
}

function copySelected() {
  if (selectedWidgets.value.length === 0) return;
  nuiClipboard.value = JSON.parse(JSON.stringify(selectedWidgets.value));
}

function pasteClipboard() {
  if (nuiClipboard.value.length === 0) return;
  const maxZ = props.modelValue.reduce((acc, w) => Math.max(acc, w.z), 0);
  const groupRemap = new Map<string, string>();
  const clones = nuiClipboard.value.map((src, idx) => {
    let nextGroup = src.groupId;
    if (src.groupId) {
      if (!groupRemap.has(src.groupId)) {
        groupRemap.set(src.groupId, `grp_${Date.now().toString(36)}_${idx}`);
      }
      nextGroup = groupRemap.get(src.groupId);
    }
    return {
      ...src,
      id: nextWidgetId(src.type),
      name: `${src.name} Copy`,
      x: Math.min(STAGE_W - Math.min(src.w, 60), src.x + 16),
      y: Math.min(STAGE_H - Math.min(src.h, 30), src.y + 16),
      z: maxZ + idx + 1,
      groupId: nextGroup,
    };
  });
  updateWidgets([...props.modelValue, ...clones], true);
  selectedIds.value = clones.map((c) => c.id);
}

function duplicateSelected() {
  copySelected();
  pasteClipboard();
}

function deleteSelected(specificId?: string) {
  const toDelete = new Set(specificId ? [specificId] : selectedIds.value);
  if (toDelete.size === 0) return;
  const next = props.modelValue.filter((w) => !toDelete.has(w.id));
  updateWidgets(next, true);
  selectedIds.value = selectedIds.value.filter((id) => !toDelete.has(id));
}

function bumpZ(delta: number) {
  const idSet = new Set(selectedIds.value);
  if (idSet.size === 0) return;
  updateWidgets(
    props.modelValue.map((w) => (idSet.has(w.id) ? { ...w, z: Math.max(1, w.z + delta) } : w)),
    true
  );
}

function alignSelected(mode: 'left' | 'centerX' | 'right' | 'top' | 'centerY' | 'bottom') {
  const w = selectedWidget.value;
  if (!w) return;
  if (mode === 'left') patchSelected({ x: 24 });
  if (mode === 'centerX') patchSelected({ x: Math.round((STAGE_W - w.w) / 2) });
  if (mode === 'right') patchSelected({ x: Math.max(0, STAGE_W - w.w - 24) });
  if (mode === 'top') patchSelected({ y: 24 });
  if (mode === 'centerY') patchSelected({ y: Math.round((STAGE_H - w.h) / 2) });
  if (mode === 'bottom') patchSelected({ y: Math.max(0, STAGE_H - w.h - 24) });
}

// ---------- Drag from Palette onto Canvas ----------
function onPaletteDragStart(ev: DragEvent, type: NuiWidgetType) {
  ev.dataTransfer?.setData('application/x-scout-widget', type);
}

function onStageDrop(ev: DragEvent) {
  const type = ev.dataTransfer?.getData('application/x-scout-widget') as NuiWidgetType | undefined;
  if (!type || !stageEl.value) return;
  const rect = stageEl.value.getBoundingClientRect();
  const s = stageScale.value || 1;
  const x = Math.max(0, Math.min(STAGE_W - 100, (ev.clientX - rect.left) / s - 60));
  const y = Math.max(0, Math.min(STAGE_H - 40, (ev.clientY - rect.top) / s - 20));
  addWidget(type, x, y);
}

// ---------- Direct Canvas Drag-to-Move (Group & Multi-Select Aware!) ----------
function startMove(ev: PointerEvent, w: NuiWidget) {
  if (ev.button === 1 || ev.button === 2) {
    startPanViewport(ev);
    return;
  }
  if (editingId.value === w.id) return;
  ev.stopPropagation();

  if (ev.shiftKey) {
    selectWidget(w, true);
    return;
  }
  if (!selectedIds.value.includes(w.id)) {
    selectWidget(w, false);
  }

  const movingIds = new Set(selectedIds.value);
  const startPositions = new Map<string, { x: number; y: number }>();
  props.modelValue.forEach((item) => {
    if (movingIds.has(item.id)) startPositions.set(item.id, { x: item.x, y: item.y });
  });

  const startX = ev.clientX;
  const startY = ev.clientY;
  const anchorOrig = startPositions.get(w.id) ?? { x: w.x, y: w.y };
  let moved = false;
  const snapshotBefore = JSON.parse(JSON.stringify(props.modelValue)) as NuiWidget[];

  function onMove(e: PointerEvent) {
    const s = stageScale.value || 1;
    let dx = (e.clientX - startX) / s;
    let dy = (e.clientY - startY) / s;
    if (!moved && (Math.abs(dx) > 2 || Math.abs(dy) > 2)) {
      moved = true;
      snapshotNuiHistory(snapshotBefore);
    }
    if (!moved) return;

    let nx = snap(anchorOrig.x + dx);
    let ny = snap(anchorOrig.y + dy);

    const cx = nx + w.w / 2;
    const cy = ny + w.h / 2;
    if (Math.abs(cx - STAGE_W / 2) <= 6) {
      nx = Math.round(STAGE_W / 2 - w.w / 2);
      guideX.value = STAGE_W / 2;
    } else {
      guideX.value = null;
    }
    if (Math.abs(cy - STAGE_H / 2) <= 6) {
      ny = Math.round(STAGE_H / 2 - w.h / 2);
      guideY.value = STAGE_H / 2;
    } else {
      guideY.value = null;
    }

    const appliedDx = nx - anchorOrig.x;
    const appliedDy = ny - anchorOrig.y;

    updateWidgets(
      props.modelValue.map((item) => {
        const orig = startPositions.get(item.id);
        if (!orig) return item;
        return {
          ...item,
          x: Math.max(0, Math.min(STAGE_W - Math.min(item.w, 40), orig.x + appliedDx)),
          y: Math.max(0, Math.min(STAGE_H - Math.min(item.h, 16), orig.y + appliedDy)),
        };
      }),
      false
    );
  }

  function onUp() {
    guideX.value = null;
    guideY.value = null;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  }
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

// ---------- Direct 8-Handle Resize ----------
type HandleDir = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';
const HANDLES: HandleDir[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

function startResize(ev: PointerEvent, w: NuiWidget, dir: HandleDir) {
  ev.stopPropagation();
  ev.preventDefault();
  selectedIds.value = [w.id];
  const startX = ev.clientX;
  const startY = ev.clientY;
  const { x: ox, y: oy, w: ow, h: oh } = w;
  snapshotNuiHistory(props.modelValue);

  function onMove(e: PointerEvent) {
    const s = stageScale.value || 1;
    const dx = (e.clientX - startX) / s;
    const dy = (e.clientY - startY) / s;
    let nx = ox;
    let ny = oy;
    let nw = ow;
    let nh = oh;

    if (dir.includes('e')) nw = Math.max(24, snap(ow + dx));
    if (dir.includes('s')) nh = Math.max(w.type === 'divider' ? 2 : 18, snap(oh + dy));
    if (dir.includes('w')) {
      const candW = Math.max(24, snap(ow - dx));
      nx = ox + (ow - candW);
      nw = candW;
    }
    if (dir.includes('n')) {
      const candH = Math.max(w.type === 'divider' ? 2 : 18, snap(oh - dy));
      ny = oy + (oh - candH);
      nh = candH;
    }

    updateWidgets(
      props.modelValue.map((item) =>
        item.id === w.id ? { ...item, x: nx, y: ny, w: nw, h: nh } : item
      ),
      false
    );
  }

  function onUp() {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
  }
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
}

function startInlineEdit(w: NuiWidget) {
  if (w.type === 'panel' || w.type === 'divider') return;
  snapshotNuiHistory(props.modelValue);
  editingId.value = w.id;
  nextTick(() => {
    inlineInputRef.value?.focus();
    inlineInputRef.value?.select();
  });
}

function widgetStyle(w: NuiWidget) {
  const fontMap: Record<NuiFontChoice, string> = {
    serif: "Georgia, 'Times New Roman', serif",
    slab: "'Alfa Slab One', Georgia, serif",
    mono: "'JetBrains Mono Variable', ui-monospace, Consolas, monospace",
    sans: "'Inter Variable', system-ui, sans-serif",
  };
  const shadowMap: Record<NuiWidget['shadow'], string> = {
    none: 'none',
    soft: '0 12px 32px rgba(0, 0, 0, 0.45)',
    frontier: '0 24px 60px rgba(0, 0, 0, 0.62), inset 0 1px 0 rgba(255, 255, 255, 0.06)',
  };
  return {
    left: `${w.x}px`,
    top: `${w.y}px`,
    width: `${w.w}px`,
    height: `${w.h}px`,
    zIndex: w.z,
    opacity: w.opacity,
    background: w.bg,
    color: w.color,
    fontFamily: fontMap[w.font],
    fontSize: `${w.fontSize}px`,
    fontWeight: w.fontWeight,
    textAlign: w.textAlign,
    border: `${w.borderWidth}px solid ${w.borderColor}`,
    borderRadius: `${w.radius}px`,
    boxShadow: shadowMap[w.shadow],
  };
}

// Counter-scale selection toolbar & resize handles so icons are ALWAYS razor-sharp & full size!
const invScale = computed(() => 1 / Math.max(0.38, stageScale.value));

// Canvas keyboard shortcuts: Ctrl+Z, Ctrl+Y, Ctrl+C, Ctrl+V, Ctrl+D, Ctrl+G, Ctrl+Shift+G, Arrows, Del
function onKeyDown(ev: KeyboardEvent) {
  const target = ev.target as HTMLElement | null;
  if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return;

  const mod = ev.ctrlKey || ev.metaKey;
  const k = ev.key.toLowerCase();

  if (mod && !ev.shiftKey && k === 'z') {
    ev.preventDefault();
    undoNuiDesign();
    return;
  }
  if ((mod && k === 'y') || (mod && ev.shiftKey && k === 'z')) {
    ev.preventDefault();
    redoNuiDesign();
    return;
  }
  if (mod && k === 'c' && selectedIds.value.length > 0) {
    ev.preventDefault();
    copySelected();
    return;
  }
  if (mod && k === 'v' && nuiClipboard.value.length > 0) {
    ev.preventDefault();
    pasteClipboard();
    return;
  }
  if (mod && !ev.shiftKey && k === 'g' && canGroup.value) {
    ev.preventDefault();
    groupSelected();
    return;
  }
  if (mod && ev.shiftKey && k === 'g' && canUngroup.value) {
    ev.preventDefault();
    ungroupSelected();
    return;
  }
  if (mod && k === 'd' && selectedIds.value.length > 0) {
    ev.preventDefault();
    duplicateSelected();
    return;
  }

  if (selectedIds.value.length === 0) return;
  const idSet = new Set(selectedIds.value);
  const step = ev.shiftKey ? GRID_SIZE : 1;

  if (ev.key === 'ArrowLeft') {
    ev.preventDefault();
    updateWidgets(
      props.modelValue.map((item) => (idSet.has(item.id) ? { ...item, x: Math.max(0, item.x - step) } : item)),
      true
    );
  } else if (ev.key === 'ArrowRight') {
    ev.preventDefault();
    updateWidgets(
      props.modelValue.map((item) => (idSet.has(item.id) ? { ...item, x: Math.min(STAGE_W - 20, item.x + step) } : item)),
      true
    );
  } else if (ev.key === 'ArrowUp') {
    ev.preventDefault();
    updateWidgets(
      props.modelValue.map((item) => (idSet.has(item.id) ? { ...item, y: Math.max(0, item.y - step) } : item)),
      true
    );
  } else if (ev.key === 'ArrowDown') {
    ev.preventDefault();
    updateWidgets(
      props.modelValue.map((item) => (idSet.has(item.id) ? { ...item, y: Math.min(STAGE_H - 10, item.y + step) } : item)),
      true
    );
  } else if (ev.key === 'Delete' || ev.key === 'Backspace') {
    ev.preventDefault();
    deleteSelected();
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeyDown);
  recomputeStageScale();
  if (viewportEl.value && typeof ResizeObserver !== 'undefined') {
    resizeObs = new ResizeObserver(recomputeStageScale);
    resizeObs.observe(viewportEl.value);
  }
});
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown);
  resizeObs?.disconnect();
});
</script>

<template>
  <div class="designer-shell">
    <!-- Left Column: Templates + Component Palette + Layers -->
    <aside class="palette-pane">
      <div class="pane-sec">
        <div class="sec-head"><Sparkles :size="13" /> Templates</div>
        <div class="tpl-list">
          <button
            v-for="tpl in NUI_TEMPLATES"
            :key="tpl.id"
            class="tpl-btn"
            :title="tpl.desc"
            @click="applyTemplate(tpl.id)"
          >
            {{ tpl.label }}
          </button>
        </div>
      </div>

      <div class="pane-sec">
        <div class="sec-head">Components</div>
        <div class="comp-grid">
          <button
            v-for="item in PALETTE_ITEMS"
            :key="item.type"
            class="comp-tile"
            draggable="true"
            @dragstart="onPaletteDragStart($event, item.type)"
            @click="addWidget(item.type)"
          >
            <component :is="item.icon" :size="17" class="comp-ico" />
            <span>{{ item.label }}</span>
          </button>
        </div>
      </div>

      <div class="pane-sec layers-sec">
        <div class="sec-head"><Layers :size="13" /> Layers ({{ modelValue.length }})</div>
        <div class="layers-list">
          <div
            v-for="layer in sortedLayers"
            :key="layer.id"
            class="layer-row"
            :class="{ active: selectedIds.includes(layer.id) }"
            title="Click to select · Shift+Click to multi-select"
            @click="selectWidget(layer, $event.shiftKey)"
          >
            <span class="layer-kind mono">{{ layer.type.slice(0, 3) }}</span>
            <span class="layer-name">{{ layer.name }}</span>
            <span v-if="layer.groupId" class="grp-dot" title="Grouped element">G</span>
            <button class="layer-del" title="Delete layer" @click.stop="deleteSelected(layer.id)">
              <Trash2 :size="13" />
            </button>
          </div>
        </div>
      </div>
    </aside>

    <!-- Center Freeform Wix/Xcode Interactive Canvas + Crisp Action Bar -->
    <div class="canvas-col">
      <!-- Crisp High-Visibility Canvas Action Bar (Undo / Redo / Group / Ungroup / Copy / Duplicate) -->
      <div class="canvas-action-bar">
        <div class="cab-group">
          <button
            class="cab-btn"
            :disabled="nuiUndoStack.length === 0"
            title="Undo (Ctrl+Z)"
            @click="undoNuiDesign"
          >
            <Undo2 :size="15" />
            <span>Undo</span>
          </button>
          <button
            class="cab-btn"
            :disabled="nuiRedoStack.length === 0"
            title="Redo (Ctrl+Y)"
            @click="redoNuiDesign"
          >
            <Redo2 :size="15" />
            <span>Redo</span>
          </button>
        </div>

        <div class="cab-div"></div>

        <div class="cab-group">
          <button
            class="cab-btn"
            :disabled="!canGroup"
            title="Group Selected Elements (Shift+Click multiple, then Ctrl+G)"
            @click="groupSelected"
          >
            <Group :size="15" />
            <span>Group</span>
          </button>
          <button
            class="cab-btn"
            :disabled="!canUngroup"
            title="Ungroup Elements (Ctrl+Shift+G)"
            @click="ungroupSelected"
          >
            <Ungroup :size="15" />
            <span>Ungroup</span>
          </button>
        </div>

        <div class="cab-spacer"></div>
        <button class="cab-btn" title="Fit & Reset Canvas Pan/Zoom" @click="resetCanvasView">
          Fit {{ Math.round(stageScale * 100) }}%
        </button>
        <span class="cab-hint">
          {{ selectedIds.length > 1 ? `${selectedIds.length} selected` : 'Middle-drag pan · Drag box to select' }}
        </span>
      </div>

      <div
        ref="viewportEl"
        class="canvas-viewport"
        :class="[`bg-${backdrop}`, { panning: isPanning }]"
        @pointerdown="onViewportPointerDown"
        @wheel="onViewportWheel"
        @contextmenu.prevent
      >
        <div
          class="stage-scale-box"
          :style="{
            width: `${Math.round(STAGE_W * stageScale)}px`,
            height: `${Math.round(STAGE_H * stageScale)}px`,
            transform: `translate(${panX}px, ${panY}px)`,
          }"
        >
          <div
            ref="stageEl"
            class="design-stage"
            :class="{ 'show-grid': snapGrid }"
            :style="{
              width: `${STAGE_W}px`,
              height: `${STAGE_H}px`,
              transform: `scale(${stageScale})`,
              transformOrigin: 'top left',
            }"
            @dragover.prevent
            @drop.prevent="onStageDrop"
            @pointerdown.self="startStageMarquee"
          >
            <span class="stage-badge mono">RedM 16:9 · {{ STAGE_W }}×{{ STAGE_H }}</span>

            <!-- Rubberband Drag-to-Select Marquee Box -->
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

            <!-- Smart Center Alignment Guides -->
            <div v-if="guideX !== null" class="smart-guide-x" :style="{ left: `${guideX}px` }"></div>
            <div v-if="guideY !== null" class="smart-guide-y" :style="{ top: `${guideY}px` }"></div>

            <!-- Rendered Draggable / Resizable Widgets -->
            <div
              v-for="w in modelValue"
              :key="w.id"
              class="stage-widget"
              :class="[
                `wt-${w.type}`,
                {
                  selected: selectedIds.includes(w.id),
                  grouped: Boolean(w.groupId),
                },
              ]"
              :style="widgetStyle(w)"
              @pointerdown="startMove($event, w)"
              @dblclick.stop="startInlineEdit(w)"
            >
              <!-- Inline Double-Click Text Editor -->
              <input
                v-if="editingId === w.id"
                ref="inlineInputRef"
                class="inline-text-edit"
                :value="w.text"
                @input="patchSelected({ text: ($event.target as HTMLInputElement).value }, false)"
                @blur="editingId = null"
                @keydown.enter="editingId = null"
                @keydown.esc="editingId = null"
                @pointerdown.stop
              />

              <!-- Widget Content Renderers -->
              <template v-else-if="w.type === 'progress'">
                <div
                  class="prog-fill"
                  :style="{ width: `${w.progressValue ?? 75}%`, background: w.accentColor || '#e76b6b' }"
                ></div>
                <span class="prog-lbl">{{ w.text }} · {{ w.progressValue ?? 75 }}%</span>
              </template>

              <template v-else-if="w.type === 'input'">
                <span class="input-ph">{{ w.text || w.placeholder || 'Input…' }}</span>
              </template>

              <template v-else-if="w.type !== 'panel' && w.type !== 'divider'">
                <span class="w-text">{{ w.text }}</span>
              </template>

              <!-- Counter-Scaled Razor-Sharp Selection Toolbar + 8 Resize Handles -->
              <template v-if="primarySelectedId === w.id && editingId !== w.id">
                <div
                  class="sel-toolbar"
                  :style="{ transform: `scale(${invScale})`, transformOrigin: 'bottom left' }"
                  @pointerdown.stop
                >
                  <span class="mono sel-dims">{{ w.x }},{{ w.y }} · {{ w.w }}×{{ w.h }}</span>
                  <button title="Bring Forward" @click.stop="bumpZ(1)"><ArrowUp :size="15" /></button>
                  <button title="Send Backward" @click.stop="bumpZ(-1)"><ArrowDown :size="15" /></button>
                  <button title="Duplicate (Ctrl+D)" @click.stop="duplicateSelected"><Copy :size="15" /></button>
                  <button
                    v-if="canGroup"
                    title="Group Selected (Ctrl+G)"
                    @click.stop="groupSelected"
                  >
                    <Group :size="15" />
                  </button>
                  <button
                    v-else-if="canUngroup"
                    title="Ungroup (Ctrl+Shift+G)"
                    @click.stop="ungroupSelected"
                  >
                    <Ungroup :size="15" />
                  </button>
                  <button title="Delete (Del)" class="del" @click.stop="deleteSelected()"><Trash2 :size="15" /></button>
                </div>
                <span
                  v-for="dir in HANDLES"
                  :key="dir"
                  class="rs-handle"
                  :class="`h-${dir}`"
                  :style="{ transform: `scale(${invScale})` }"
                  @pointerdown.stop="startResize($event, w, dir)"
                ></span>
              </template>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Right Column: Apple Xcode / Framer Property Inspector -->
    <aside class="inspector-pane">
      <div class="insp-actions-top">
        <button class="sync-btn primary" title="Write compiled HTML/CSS/JS to web/index.html tab" @click="emit('push-html')">
          <FileCode2 :size="14" /> Sync HTML
        </button>
        <button class="sync-btn" title="Generate matching RedM client/nui_bridge.lua" @click="emit('generate-lua')">
          <Cpu :size="14" /> Gen Lua
        </button>
        <button
          class="sync-btn wire-full"
          title="Dummy-proof 1-click: generates web/index.html + client/nui_bridge.lua + wires ui_page & scripts into fxmanifest.lua!"
          @click="emit('wire-all')"
        >
          <Sparkles :size="14" /> 1-Click Wire NUI + fxmanifest
        </button>
      </div>

      <div v-if="!selectedWidget" class="insp-empty">
        <p class="insp-empty-title">Visual NUI Canvas</p>
        <p>Click any element on the stage to customize geometry, typography, colors, or RedM <code>SendNUIMessage</code> &amp; <code>RegisterNUICallback</code> wiring.</p>
        <p class="hint">Tip: Hold <strong>Shift</strong> to multi-select &amp; group (<code>Ctrl+G</code>), or <code>Ctrl+Z</code> / <code>Ctrl+Y</code> to undo/redo.</p>
      </div>

      <div v-else class="insp-scroll">
        <div class="insp-group">
          <div class="sec-head">
            <span>Element</span>
            <span v-if="selectedWidget.groupId" class="grp-pill">Grouped</span>
          </div>
          <input
            class="field-in"
            :value="selectedWidget.name"
            placeholder="Layer name"
            @input="patchSelected({ name: ($event.target as HTMLInputElement).value })"
          />
          <div class="align-bar">
            <button title="Align Left" @click="alignSelected('left')"><AlignHorizontalJustifyStart :size="15" /></button>
            <button title="Center Horizontally" @click="alignSelected('centerX')"><AlignHorizontalJustifyCenter :size="15" /></button>
            <button title="Align Right" @click="alignSelected('right')"><AlignHorizontalJustifyEnd :size="15" /></button>
            <button title="Align Top" @click="alignSelected('top')"><AlignVerticalJustifyStart :size="15" /></button>
            <button title="Center Vertically" @click="alignSelected('centerY')"><AlignVerticalJustifyCenter :size="15" /></button>
            <button title="Align Bottom" @click="alignSelected('bottom')"><AlignVerticalJustifyEnd :size="15" /></button>
          </div>
          <div class="num-grid">
            <label><span>X</span><input type="number" :value="selectedWidget.x" @input="patchSelected({ x: Number(($event.target as HTMLInputElement).value) || 0 })" /></label>
            <label><span>Y</span><input type="number" :value="selectedWidget.y" @input="patchSelected({ y: Number(($event.target as HTMLInputElement).value) || 0 })" /></label>
            <label><span>W</span><input type="number" :value="selectedWidget.w" @input="patchSelected({ w: Math.max(12, Number(($event.target as HTMLInputElement).value) || 12) })" /></label>
            <label><span>H</span><input type="number" :value="selectedWidget.h" @input="patchSelected({ h: Math.max(2, Number(($event.target as HTMLInputElement).value) || 2) })" /></label>
            <label><span>R</span><input type="number" min="0" max="999" :value="selectedWidget.radius" @input="patchSelected({ radius: Number(($event.target as HTMLInputElement).value) || 0 })" /></label>
            <label><span>Z</span><input type="number" min="1" max="99" :value="selectedWidget.z" @input="patchSelected({ z: Math.max(1, Number(($event.target as HTMLInputElement).value) || 1) })" /></label>
          </div>
        </div>

        <div v-if="selectedWidget.type !== 'panel' && selectedWidget.type !== 'divider'" class="insp-group">
          <div class="sec-head">Content &amp; Typography</div>
          <input
            class="field-in"
            :value="selectedWidget.text"
            :placeholder="selectedWidget.type === 'input' ? 'Default value' : 'Display text'"
            @input="patchSelected({ text: ($event.target as HTMLInputElement).value })"
          />
          <input
            v-if="selectedWidget.type === 'input'"
            class="field-in"
            :value="selectedWidget.placeholder || ''"
            placeholder="Placeholder text…"
            @input="patchSelected({ placeholder: ($event.target as HTMLInputElement).value })"
          />
          <div class="row-2">
            <select
              class="field-in"
              :value="selectedWidget.font"
              @change="patchSelected({ font: ($event.target as HTMLSelectElement).value as NuiFontChoice })"
            >
              <option value="serif">Western Serif</option>
              <option value="slab">Frontier Slab</option>
              <option value="sans">Clean Sans</option>
              <option value="mono">JetBrains Mono</option>
            </select>
            <input
              type="number"
              min="9"
              max="48"
              class="field-in"
              :value="selectedWidget.fontSize"
              @input="patchSelected({ fontSize: Number(($event.target as HTMLInputElement).value) || 13 })"
            />
          </div>
          <div class="row-2">
            <select
              class="field-in"
              :value="selectedWidget.textAlign"
              @change="patchSelected({ textAlign: ($event.target as HTMLSelectElement).value as NuiWidget['textAlign'] })"
            >
              <option value="left">Align Left</option>
              <option value="center">Align Center</option>
              <option value="right">Align Right</option>
            </select>
            <label class="color-chip">
              <span>Text</span>
              <input type="color" :value="selectedWidget.color.startsWith('#') ? selectedWidget.color : '#ede8e1'" @input="patchSelected({ color: ($event.target as HTMLInputElement).value })" />
            </label>
          </div>
        </div>

        <div class="insp-group">
          <div class="sec-head">Appearance</div>
          <div class="row-2">
            <label class="color-chip">
              <span>Fill</span>
              <input type="color" :value="selectedWidget.bg.startsWith('#') ? selectedWidget.bg : '#1b1a18'" @input="patchSelected({ bg: ($event.target as HTMLInputElement).value })" />
            </label>
            <label class="color-chip">
              <span>Border</span>
              <input type="color" :value="selectedWidget.borderColor.startsWith('#') ? selectedWidget.borderColor : '#3a3631'" @input="patchSelected({ borderColor: ($event.target as HTMLInputElement).value })" />
            </label>
          </div>
          <div class="row-2">
            <select
              class="field-in"
              :value="selectedWidget.shadow"
              @change="patchSelected({ shadow: ($event.target as HTMLSelectElement).value as NuiWidget['shadow'] })"
            >
              <option value="none">Shadow: None</option>
              <option value="soft">Shadow: Soft</option>
              <option value="frontier">Shadow: Frontier</option>
            </select>
            <button class="clear-fill-btn" @click="patchSelected({ bg: 'transparent', borderWidth: 0 })">
              Transparent
            </button>
          </div>

          <template v-if="selectedWidget.type === 'progress'">
            <div class="row-2">
              <label class="range-lbl">
                <span>Fill {{ selectedWidget.progressValue ?? 75 }}%</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  :value="selectedWidget.progressValue ?? 75"
                  @input="patchSelected({ progressValue: Number(($event.target as HTMLInputElement).value) })"
                />
              </label>
              <label class="color-chip">
                <span>Bar</span>
                <input type="color" :value="selectedWidget.accentColor || '#e76b6b'" @input="patchSelected({ accentColor: ($event.target as HTMLInputElement).value })" />
              </label>
            </div>
          </template>
        </div>

        <!-- RedM NUI Event & Callback Wiring -->
        <div class="insp-group">
          <div class="sec-head">RedM NUI Wiring</div>
          <label class="wire-lbl">
            <span>SendNUIMessage Data Key</span>
            <input
              class="field-in mono"
              :value="selectedWidget.dataBindKey || ''"
              placeholder="e.g. cash, health, title"
              @input="patchSelected({ dataBindKey: ($event.target as HTMLInputElement).value })"
            />
          </label>
          <template v-if="selectedWidget.type === 'button'">
            <label class="wire-lbl">
              <span>RegisterNUICallback Endpoint</span>
              <input
                class="field-in mono"
                :value="selectedWidget.callbackName || ''"
                placeholder="e.g. selectItem, close"
                @input="patchSelected({ callbackName: ($event.target as HTMLInputElement).value })"
              />
            </label>
            <label class="wire-lbl">
              <span>Callback JSON Payload</span>
              <input
                class="field-in mono"
                :value="selectedWidget.callbackPayload || ''"
                placeholder='{"index":1}'
                @input="patchSelected({ callbackPayload: ($event.target as HTMLInputElement).value })"
              />
            </label>
          </template>
        </div>
      </div>
    </aside>
  </div>
</template>

<style scoped>
.designer-shell {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 186px minmax(0, 1fr) 246px;
  overflow: hidden;
  background: var(--code);
}
.mono { font-family: var(--mono); }

.palette-pane,
.inspector-pane {
  display: flex;
  flex-direction: column;
  background: var(--bar);
  min-height: 0;
  overflow: hidden;
}
.palette-pane { border-right: 1px solid var(--line); }
.inspector-pane { border-left: 1px solid var(--line); }

.pane-sec {
  padding: 9px 10px;
  border-bottom: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.layers-sec {
  flex: 1;
  min-height: 0;
  border-bottom: none;
}
.sec-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 5px;
  font-size: 10.5px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--muted);
}

.tpl-list { display: flex; flex-direction: column; gap: 4px; }
.tpl-btn {
  text-align: left;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text2);
  font-size: 11.5px;
  cursor: pointer;
}
.tpl-btn:hover { border-color: var(--acc-border); color: var(--text); }

.comp-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 5px; }
.comp-tile {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 9px 4px;
  border-radius: 7px;
  border: 1px solid var(--line);
  background: var(--subtle);
  color: var(--text2);
  font-size: 11px;
  cursor: grab;
}
.comp-tile:hover { border-color: var(--acc-border); background: var(--surface); color: var(--text); }
.comp-ico { color: var(--acc); }

.layers-list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 3px; }
.layer-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 6px;
  border-radius: 5px;
  cursor: pointer;
  font-size: 11.5px;
  color: var(--text2);
}
.layer-row:hover { background: var(--subtle); }
.layer-row.active { background: var(--acc-soft); color: var(--acc); }
.layer-kind {
  font-size: 9px;
  text-transform: uppercase;
  padding: 1px 4px;
  border-radius: 3px;
  background: var(--chip);
  color: var(--muted);
}
.layer-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.grp-dot {
  font-family: var(--mono);
  font-size: 9.5px;
  font-weight: 700;
  padding: 0 4px;
  border-radius: 4px;
  background: var(--info-bg);
  color: var(--info);
  border: 1px solid var(--info-line);
}
.grp-pill {
  font-family: var(--mono);
  font-size: 9.5px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--info-bg);
  color: var(--info);
  border: 1px solid var(--info-line);
}
.layer-del {
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 2px;
}
.layer-del:hover { color: var(--err); }

/* Center Column + High-Contrast Action Bar */
.canvas-col {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}
.canvas-action-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 10px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  flex-shrink: 0;
}
.cab-group { display: flex; align-items: center; gap: 4px; }
.cab-div { width: 1px; height: 18px; background: var(--line2); }
.cab-spacer { flex: 1; }
.cab-hint { font-size: 11px; color: var(--muted); font-family: var(--mono); white-space: nowrap; }
.cab-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 9px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 11.5px;
  font-weight: 500;
  cursor: pointer;
}
.cab-btn:hover:not(:disabled) { border-color: var(--acc-border); background: var(--surface); }
.cab-btn:disabled { opacity: 0.38; cursor: not-allowed; }

.canvas-viewport {
  flex: 1;
  display: grid;
  place-items: center;
  overflow: hidden;
  padding: 16px;
  min-width: 0;
  min-height: 0;
}
.canvas-viewport.panning { cursor: grabbing !important; }
.stage-scale-box { position: relative; flex-shrink: 0; }
.bg-dark { background: #0d0c0b; }
.bg-frontier {
  background: linear-gradient(180deg, #1c1a2b 0%, #3b2335 38%, #8a3a2e 72%, #241410 100%);
}
.bg-checker {
  background-color: #181716;
  background-image:
    linear-gradient(45deg, #22201e 25%, transparent 25%),
    linear-gradient(-45deg, #22201e 25%, transparent 25%),
    linear-gradient(45deg, transparent 75%, #22201e 75%),
    linear-gradient(-45deg, transparent 75%, #22201e 75%);
  background-size: 20px 20px;
  background-position: 0 0, 0 10px, 10px -10px, -10px 0;
}

.design-stage {
  position: relative;
  border-radius: 10px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  box-shadow: 0 24px 60px rgba(0, 0, 0, 0.52);
  user-select: none;
  flex-shrink: 0;
}
.design-stage.show-grid {
  background-image: radial-gradient(rgba(255, 255, 255, 0.14) 1px, transparent 1px);
  background-size: 16px 16px;
}
.stage-badge {
  position: absolute;
  top: 8px;
  right: 10px;
  font-size: 11px;
  color: rgba(255, 255, 255, 0.5);
  pointer-events: none;
}

.smart-guide-x { position: absolute; top: 0; bottom: 0; width: 1.5px; background: #e76b6b; z-index: 9998; pointer-events: none; }
.smart-guide-y { position: absolute; left: 0; right: 0; height: 1.5px; background: #e76b6b; z-index: 9998; pointer-events: none; }
.marquee-box {
  position: absolute;
  border: 1.5px dashed var(--acc);
  background: rgba(231, 107, 107, 0.16);
  border-radius: 4px;
  z-index: 9997;
  pointer-events: none;
}

.stage-widget {
  position: absolute;
  cursor: move;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0 8px;
  box-sizing: border-box;
}
.stage-widget.wt-heading,
.stage-widget.wt-text { justify-content: flex-start; padding: 0 4px; }
.stage-widget.wt-panel,
.stage-widget.wt-divider { padding: 0; }
.stage-widget.wt-input { justify-content: flex-start; padding: 0 10px; }
.stage-widget.wt-progress { overflow: hidden; padding: 0; }
.stage-widget:hover { outline: 1.5px dashed rgba(231, 107, 107, 0.65); }
.stage-widget.grouped { outline: 1.5px dashed rgba(142, 193, 242, 0.55); }
.stage-widget.selected { outline: 2.5px solid var(--acc); outline-offset: 1px; }

.w-text { width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; pointer-events: none; }
.stage-widget.wt-text .w-text { white-space: normal; line-height: 1.38; }
.input-ph { color: rgba(237, 232, 225, 0.45); font-size: 12px; pointer-events: none; }
.prog-fill { position: absolute; inset: 0 auto 0 0; opacity: 0.85; pointer-events: none; }
.prog-lbl { position: relative; z-index: 2; font-size: 11px; font-weight: 600; text-shadow: 0 1px 3px rgba(0, 0, 0, 0.8); pointer-events: none; }

.inline-text-edit {
  width: 100%;
  height: 100%;
  border: none;
  background: rgba(14, 13, 12, 0.88);
  color: inherit;
  font: inherit;
  text-align: inherit;
  outline: none;
  padding: 0 4px;
  border-radius: 4px;
}

/* Counter-scaled full-size floating toolbar — ALWAYS crisp & easy to click! */
.sel-toolbar {
  position: absolute;
  bottom: calc(100% + 10px);
  left: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 7px;
  border-radius: 8px;
  background: var(--surface);
  border: 1px solid var(--acc-border);
  box-shadow: var(--shadow);
  z-index: 9999;
  white-space: nowrap;
}
.sel-dims {
  font-size: 11px;
  font-weight: 600;
  color: var(--acc);
  padding-right: 7px;
  border-right: 1px solid var(--line2);
}
.sel-toolbar button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border: 1px solid transparent;
  border-radius: 6px;
  background: var(--subtle);
  color: var(--text);
  cursor: pointer;
}
.sel-toolbar button:hover { background: var(--chip); border-color: var(--acc-border); color: #ffffff; }
.sel-toolbar button.del:hover { color: var(--err); border-color: var(--err-line); }

/* Counter-scaled 8-point Resize Handles */
.rs-handle {
  position: absolute;
  width: 9px;
  height: 9px;
  border-radius: 2px;
  background: #ffffff;
  border: 1.5px solid var(--acc);
  z-index: 9999;
}
.h-nw { top: -5px; left: -5px; cursor: nwse-resize; }
.h-n { top: -5px; left: calc(50% - 4.5px); cursor: ns-resize; }
.h-ne { top: -5px; right: -5px; cursor: nesw-resize; }
.h-e { top: calc(50% - 4.5px); right: -5px; cursor: ew-resize; }
.h-se { bottom: -5px; right: -5px; cursor: nwse-resize; }
.h-s { bottom: -5px; left: calc(50% - 4.5px); cursor: ns-resize; }
.h-sw { bottom: -5px; left: -5px; cursor: nesw-resize; }
.h-w { top: calc(50% - 4.5px); left: -5px; cursor: ew-resize; }

/* Right Inspector */
.insp-actions-top {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
  padding: 8px 10px;
  border-bottom: 1px solid var(--line);
}
.sync-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 7px 8px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.sync-btn:hover { border-color: var(--acc-border); }
.sync-btn.primary { background: var(--acc); border-color: var(--acc); color: var(--on-acc); }
.sync-btn.wire-full {
  grid-column: 1 / -1;
  background: var(--ok-bg);
  border-color: var(--ok-line);
  color: var(--ok);
}
.sync-btn.wire-full:hover { filter: brightness(1.1); }

.insp-empty { padding: 18px 14px; color: var(--muted); font-size: 12px; line-height: 1.55; }
.insp-empty-title { font-weight: 600; color: var(--text); margin: 0 0 6px; }
.insp-empty code { font-family: var(--mono); color: var(--text2); font-size: 11px; }
.insp-empty .hint { color: var(--faint); font-size: 11px; margin-top: 10px; }

.insp-scroll { flex: 1; overflow-y: auto; padding: 10px; display: flex; flex-direction: column; gap: 12px; }
.insp-group { display: flex; flex-direction: column; gap: 7px; padding-bottom: 10px; border-bottom: 1px solid var(--line); }
.insp-group:last-child { border-bottom: none; }

.field-in {
  width: 100%;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 11.5px;
  outline: none;
}
.field-in:focus { border-color: var(--acc-border); }

.align-bar { display: grid; grid-template-columns: repeat(6, 1fr); gap: 4px; }
.align-bar button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 6px 4px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text2);
  cursor: pointer;
}
.align-bar button:hover { border-color: var(--acc-border); color: var(--text); background: var(--surface); }

.num-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 5px; }
.num-grid label {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 4px 6px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--code);
}
.num-grid span { font-family: var(--mono); font-size: 10px; color: var(--faint); }
.num-grid input {
  width: 100%;
  min-width: 0;
  border: none;
  background: transparent;
  color: var(--text);
  font-family: var(--mono);
  font-size: 11px;
  outline: none;
}

.row-2 { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; align-items: center; }
.color-chip {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 4px 7px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  font-size: 11px;
  color: var(--muted);
}
.color-chip input[type='color'] { width: 22px; height: 18px; border: none; padding: 0; background: transparent; cursor: pointer; }
.clear-fill-btn {
  padding: 6px 7px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--muted);
  font-size: 11px;
  cursor: pointer;
}
.clear-fill-btn:hover { color: var(--text); border-color: var(--acc-border); }
.range-lbl,
.wire-lbl { display: flex; flex-direction: column; gap: 3px; font-size: 10.5px; color: var(--muted); }
</style>
