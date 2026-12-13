<script setup lang="ts">
import LocalPresets from './LocalPresets.vue'
import ButtonConnection from './ButtonConnection.vue'
import {shopRequested} from '@/composables/useResourceProject'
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

const locale=ref('es')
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
  { type: 'input', label: 'Text Box', icon: TextCursorInput },
  { type: 'badge', label: 'Badge', icon: Tag },
  { type: 'divider', label: 'Divider', icon: Minus },
];

// Plain name and icon for each kind of element, used in the layers list and for screen readers.
function kindLabel(type: NuiWidgetType): string {
  return PALETTE_ITEMS.find((p) => p.type === type)?.label ?? 'Element';
}
function kindIcon(type: NuiWidgetType): unknown {
  return PALETTE_ITEMS.find((p) => p.type === type)?.icon ?? Square;
}
function elementLabel(w: NuiWidget): string {
  const text = w.text ? `, "${w.text}"` : '';
  return `${w.name}${text}, ${kindLabel(w.type)}${w.groupId ? ', in a group' : ''}`;
}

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
  if(tplId==='saloon-shop'){shopRequested.value++;return}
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

function insertPreset(source:string){
  try{
    const rows=JSON.parse(source)
    if(!Array.isArray(rows)||rows.length>100||rows.some(w=>!w||!PALETTE_ITEMS.some(p=>p.type===w.type)||typeof w.name!=='string'||![w.x,w.y,w.w,w.h].every(Number.isFinite)))return
    pasteClipboard(rows)
  }catch{return}
}
function pasteClipboard(source:NuiWidget[]=nuiClipboard.value) {
  if (source.length === 0) return;
  const maxZ = props.modelValue.reduce((acc, w) => Math.max(acc, w.z), 0);
  const groupRemap = new Map<string, string>();
  const clones = source.map((src, idx) => {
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

// ---------- Drag to move (moves the whole selection or group) ----------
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

// Counter-scale the selection toolbar and resize handles so they stay full size at any zoom.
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
    <!-- Left column: templates, elements to add, layers -->
    <aside class="palette-pane" aria-label="Templates, elements and layers">
      <div class="pane-sec">
        <div class="sec-head"><Sparkles :size="13" aria-hidden="true" /> Templates</div>
        <div class="tpl-list">
          <button
            v-for="tpl in NUI_TEMPLATES"
            :key="tpl.id"
            type="button"
            class="tpl-btn"
            :title="`${tpl.desc}. Replaces the current design. Undo with Ctrl+Z.`"
            @click="applyTemplate(tpl.id)"
          >
            {{ tpl.label }}
          </button>
        </div>
      </div>

      <div class="pane-sec">
        <LocalPresets kind="components" scope="shared" :value="JSON.stringify(selectedWidgets)" :disabled="!selectedWidgets.length" @use="insertPreset" />
        <div class="sec-head">Add an element</div>
        <div class="comp-grid">
          <button
            v-for="item in PALETTE_ITEMS"
            :key="item.type"
            type="button"
            class="comp-tile"
            draggable="true"
            :title="`Click to add a ${item.label.toLowerCase()}, or drag it onto the screen`"
            @dragstart="onPaletteDragStart($event, item.type)"
            @click="addWidget(item.type)"
          >
            <component :is="item.icon" :size="17" class="comp-ico" aria-hidden="true" />
            <span>{{ item.label }}</span>
          </button>
        </div>
      </div>

      <div class="pane-sec layers-sec">
        <div class="sec-head"><Layers :size="13" aria-hidden="true" /> Layers ({{ modelValue.length }})</div>
        <div class="layers-list">
          <p v-if="sortedLayers.length === 0" class="layers-empty">
            Nothing on the screen yet. Click an element above to add it, or pick a template.
          </p>
          <div
            v-for="layer in sortedLayers"
            :key="layer.id"
            class="layer-row"
            :class="{ active: selectedIds.includes(layer.id) }"
          >
            <button
              type="button"
              class="layer-pick"
              :aria-pressed="selectedIds.includes(layer.id)"
              :aria-label="elementLabel(layer)"
              title="Click to select. Shift+click to select more than one."
              @click="selectWidget(layer, $event.shiftKey)"
            >
              <span class="layer-kind" :title="kindLabel(layer.type)" aria-hidden="true">
                <component :is="kindIcon(layer.type)" :size="12" />
              </span>
              <span class="layer-name">{{ layer.name }}</span>
              <span v-if="layer.groupId" class="grp-dot" title="Part of a group">Group</span>
            </button>
            <button
              type="button"
              class="layer-del"
              :title="`Delete ${layer.name}`"
              :aria-label="`Delete ${layer.name}`"
              @click="deleteSelected(layer.id)"
            >
              <Trash2 :size="13" aria-hidden="true" />
            </button>
          </div>
        </div>
      </div>
    </aside>

    <!-- Center: the screen being designed, with its action bar -->
    <div class="canvas-col">
      <div class="canvas-action-bar">
        <div class="cab-group">
          <button
            type="button"
            class="cab-btn"
            :disabled="nuiUndoStack.length === 0"
            title="Undo (Ctrl+Z)"
            @click="undoNuiDesign"
          >
            <Undo2 :size="15" aria-hidden="true" />
            <span>Undo</span>
          </button>
          <button
            type="button"
            class="cab-btn"
            :disabled="nuiRedoStack.length === 0"
            title="Redo (Ctrl+Y)"
            @click="redoNuiDesign"
          >
            <Redo2 :size="15" aria-hidden="true" />
            <span>Redo</span>
          </button>
        </div>

        <div class="cab-div"></div>

        <div class="cab-group">
          <button
            type="button"
            class="cab-btn"
            :disabled="!canGroup"
            title="Group the selected elements so they move together (Ctrl+G). Shift+click to select more than one."
            @click="groupSelected"
          >
            <Group :size="15" aria-hidden="true" />
            <span>Group</span>
          </button>
          <button
            type="button"
            class="cab-btn"
            :disabled="!canUngroup"
            title="Ungroup (Ctrl+Shift+G)"
            @click="ungroupSelected"
          >
            <Ungroup :size="15" aria-hidden="true" />
            <span>Ungroup</span>
          </button>
        </div>

        <div class="cab-spacer"></div>
        <button
          type="button"
          class="cab-btn"
          title="Fit the whole screen in view"
          :aria-label="`Fit the whole screen in view. Zoom is ${Math.round(stageScale * 100)} percent.`"
          @click="resetCanvasView"
        >
          Fit {{ Math.round(stageScale * 100) }}%
        </button>
        <span
          class="cab-hint"
          role="status"
          title="Drag on empty space to select several elements. Hold the middle mouse button and drag to move the view. Scroll to zoom. Arrow keys nudge the selection."
        >
          {{ selectedIds.length > 1 ? `${selectedIds.length} selected` : 'Drag to select. Scroll to zoom.' }}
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
            <span class="stage-badge mono" title="Size of the design area, in pixels">{{ STAGE_W }} × {{ STAGE_H }}</span>

            <!-- Drag-to-select box -->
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

            <!-- Elements: drag to move, drag a handle to resize, double-click to edit the text -->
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
              role="button"
              tabindex="0"
              :aria-pressed="selectedIds.includes(w.id)"
              :aria-label="`${elementLabel(w)}. Press Enter to select, then use the arrow keys to move it.`"
              @pointerdown="startMove($event, w)"
              @dblclick.stop="startInlineEdit(w)"
              @keydown.enter.self.prevent="selectWidget(w, $event.shiftKey)"
              @keydown.space.self.prevent="selectWidget(w, $event.shiftKey)"
            >
              <!-- Text editor shown after a double-click -->
              <input
                v-if="editingId === w.id"
                ref="inlineInputRef"
                class="inline-text-edit"
                :aria-label="`Text for ${w.name}`"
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
                <span class="input-ph">{{ w.text || w.placeholder || 'Text box' }}</span>
              </template>

              <template v-else-if="w.type !== 'panel' && w.type !== 'divider'">
                <span class="w-text">{{ w.text }}</span>
              </template>

              <!-- Selection toolbar and eight resize handles, kept full size at any zoom -->
              <template v-if="primarySelectedId === w.id && editingId !== w.id">
                <div
                  class="sel-toolbar"
                  role="toolbar"
                  :aria-label="`Actions for ${w.name}`"
                  :style="{ transform: `scale(${invScale})`, transformOrigin: 'bottom left' }"
                  @pointerdown.stop
                  @keydown.enter.stop
                  @keydown.space.stop
                >
                  <span class="mono sel-dims" title="Position and size, in pixels">{{ w.x }},{{ w.y }} · {{ w.w }}×{{ w.h }}</span>
                  <button type="button" title="Bring forward" aria-label="Bring forward" @click.stop="bumpZ(1)"><ArrowUp :size="15" aria-hidden="true" /></button>
                  <button type="button" title="Send backward" aria-label="Send backward" @click.stop="bumpZ(-1)"><ArrowDown :size="15" aria-hidden="true" /></button>
                  <button type="button" title="Duplicate (Ctrl+D)" aria-label="Duplicate" @click.stop="duplicateSelected"><Copy :size="15" aria-hidden="true" /></button>
                  <button
                    v-if="canGroup"
                    type="button"
                    title="Group the selected elements (Ctrl+G)"
                    aria-label="Group the selected elements"
                    @click.stop="groupSelected"
                  >
                    <Group :size="15" aria-hidden="true" />
                  </button>
                  <button
                    v-else-if="canUngroup"
                    type="button"
                    title="Ungroup (Ctrl+Shift+G)"
                    aria-label="Ungroup"
                    @click.stop="ungroupSelected"
                  >
                    <Ungroup :size="15" aria-hidden="true" />
                  </button>
                  <button type="button" title="Delete (Del)" aria-label="Delete" class="del" @click.stop="deleteSelected()"><Trash2 :size="15" aria-hidden="true" /></button>
                </div>
                <span
                  v-for="dir in HANDLES"
                  :key="dir"
                  class="rs-handle"
                  :class="`h-${dir}`"
                  :style="{ transform: `scale(${invScale})` }"
                  aria-hidden="true"
                  @pointerdown.stop="startResize($event, w, dir)"
                ></span>
              </template>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Right column: settings for the selected element -->
    <aside class="inspector-pane" aria-label="Element settings">
      <div class="insp-actions-top">
        <button
          type="button"
          class="sync-btn primary"
          title="Opens web/index.html and client/nui_bridge.lua, the Lua that drives it, in the editor and adds both to fxmanifest.lua."
          @click="emit('wire-all')"
        >
          <FileCode2 :size="14" aria-hidden="true" /> Create Interface Files
        </button>
      </div>

      <div v-if="!selectedWidget" class="insp-empty">
        <p class="insp-empty-title">Nothing selected</p>
        <p>Click an element to change its size, text and colors, or what happens when it is clicked.</p>
        <p class="hint">
          Hold <span class="kbd">Shift</span> and click to select more than one.
          <span class="kbd">Ctrl+G</span> groups them. <span class="kbd">Ctrl+Z</span> undoes a change.
        </p>
      </div>

      <div v-else class="insp-scroll">
        <div class="insp-group">
          <div class="sec-head">
            <span>Element</span>
            <span v-if="selectedWidget.groupId" class="grp-pill">In a group</span>
          </div>
          <label class="wire-lbl">
            <span>Name in the layers list</span>
            <input
              class="field-in"
              :value="selectedWidget.name"
              @input="patchSelected({ name: ($event.target as HTMLInputElement).value })"
            />
          </label>
          <div class="align-bar" role="group" aria-label="Place on the screen">
            <button type="button" title="Move to the left side" aria-label="Move to the left side" @click="alignSelected('left')"><AlignHorizontalJustifyStart :size="15" aria-hidden="true" /></button>
            <button type="button" title="Center left to right" aria-label="Center left to right" @click="alignSelected('centerX')"><AlignHorizontalJustifyCenter :size="15" aria-hidden="true" /></button>
            <button type="button" title="Move to the right side" aria-label="Move to the right side" @click="alignSelected('right')"><AlignHorizontalJustifyEnd :size="15" aria-hidden="true" /></button>
            <button type="button" title="Move to the top" aria-label="Move to the top" @click="alignSelected('top')"><AlignVerticalJustifyStart :size="15" aria-hidden="true" /></button>
            <button type="button" title="Center top to bottom" aria-label="Center top to bottom" @click="alignSelected('centerY')"><AlignVerticalJustifyCenter :size="15" aria-hidden="true" /></button>
            <button type="button" title="Move to the bottom" aria-label="Move to the bottom" @click="alignSelected('bottom')"><AlignVerticalJustifyEnd :size="15" aria-hidden="true" /></button>
          </div>
          <div class="num-grid">
            <label title="Distance from the left edge, in pixels"><span>Left</span><input type="number" :value="selectedWidget.x" @input="patchSelected({ x: Number(($event.target as HTMLInputElement).value) || 0 })" /></label>
            <label title="Distance from the top edge, in pixels"><span>Top</span><input type="number" :value="selectedWidget.y" @input="patchSelected({ y: Number(($event.target as HTMLInputElement).value) || 0 })" /></label>
            <label title="Width, in pixels"><span>Width</span><input type="number" :value="selectedWidget.w" @input="patchSelected({ w: Math.max(12, Number(($event.target as HTMLInputElement).value) || 12) })" /></label>
            <label title="Height, in pixels"><span>Height</span><input type="number" :value="selectedWidget.h" @input="patchSelected({ h: Math.max(2, Number(($event.target as HTMLInputElement).value) || 2) })" /></label>
            <label title="How round the corners are. 0 is square."><span>Corners</span><input type="number" min="0" max="999" :value="selectedWidget.radius" @input="patchSelected({ radius: Number(($event.target as HTMLInputElement).value) || 0 })" /></label>
            <label title="Stacking order. A higher number sits in front."><span>Order</span><input type="number" min="1" max="99" :value="selectedWidget.z" @input="patchSelected({ z: Math.max(1, Number(($event.target as HTMLInputElement).value) || 1) })" /></label>
          </div>
        </div>

        <div v-if="selectedWidget.type !== 'panel' && selectedWidget.type !== 'divider'" class="insp-group">
          <div class="sec-head">Text</div>
          <label class="wire-lbl">
            <span>{{ selectedWidget.type === 'input' ? 'Starting text' : 'Text shown' }}</span>
            <input
              class="field-in"
              :value="selectedWidget.text"
              @input="patchSelected({ text: ($event.target as HTMLInputElement).value })"
            />
          </label>
          <label v-if="selectedWidget.type === 'input'" class="wire-lbl">
            <span>Hint shown while the box is empty</span>
            <input
              class="field-in"
              :value="selectedWidget.placeholder || ''"
              @input="patchSelected({ placeholder: ($event.target as HTMLInputElement).value })"
            />
          </label>
          <div class="row-2">
            <label class="wire-lbl">
              <span>Font</span>
              <select
                class="field-in"
                :value="selectedWidget.font"
                @change="patchSelected({ font: ($event.target as HTMLSelectElement).value as NuiFontChoice })"
              >
                <option value="serif">Serif</option>
                <option value="slab">Slab serif</option>
                <option value="sans">Sans-serif</option>
                <option value="mono">Monospace</option>
              </select>
            </label>
            <label class="wire-lbl">
              <span>Text size</span>
              <input
                type="number"
                min="9"
                max="48"
                class="field-in"
                :value="selectedWidget.fontSize"
                @input="patchSelected({ fontSize: Number(($event.target as HTMLInputElement).value) || 13 })"
              />
            </label>
          </div>
          <div class="row-2">
            <label class="wire-lbl">
              <span>Line up</span>
              <select
                class="field-in"
                :value="selectedWidget.textAlign"
                @change="patchSelected({ textAlign: ($event.target as HTMLSelectElement).value as NuiWidget['textAlign'] })"
              >
                <option value="left">Left</option>
                <option value="center">Center</option>
                <option value="right">Right</option>
              </select>
            </label>
            <label class="color-chip">
              <span>Text color</span>
              <input type="color" :value="selectedWidget.color.startsWith('#') ? selectedWidget.color : '#ede8e1'" @input="patchSelected({ color: ($event.target as HTMLInputElement).value })" />
            </label>
          </div>
        </div>

        <div class="insp-group">
          <div class="sec-head">Look</div>
          <div class="row-2">
            <label class="color-chip">
              <span>Background</span>
              <input type="color" :value="selectedWidget.bg.startsWith('#') ? selectedWidget.bg : '#1b1a18'" @input="patchSelected({ bg: ($event.target as HTMLInputElement).value })" />
            </label>
            <label class="color-chip">
              <span>Border</span>
              <input type="color" :value="selectedWidget.borderColor.startsWith('#') ? selectedWidget.borderColor : '#3a3631'" @input="patchSelected({ borderColor: ($event.target as HTMLInputElement).value })" />
            </label>
          </div>
          <div class="row-2">
            <label class="wire-lbl">
              <span>Shadow</span>
              <select
                class="field-in"
                :value="selectedWidget.shadow"
                @change="patchSelected({ shadow: ($event.target as HTMLSelectElement).value as NuiWidget['shadow'] })"
              >
                <option value="none">None</option>
                <option value="soft">Soft</option>
                <option value="frontier">Deep</option>
              </select>
            </label>
            <button
              type="button"
              class="clear-fill-btn"
              title="Removes the background and the border"
              @click="patchSelected({ bg: 'transparent', borderWidth: 0 })"
            >
              No Background
            </button>
          </div>

          <template v-if="selectedWidget.type === 'progress'">
            <div class="row-2">
              <label class="range-lbl">
                <span>Filled {{ selectedWidget.progressValue ?? 75 }}%</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  :value="selectedWidget.progressValue ?? 75"
                  @input="patchSelected({ progressValue: Number(($event.target as HTMLInputElement).value) })"
                />
              </label>
              <label class="color-chip">
                <span>Bar color</span>
                <input type="color" :value="selectedWidget.accentColor || '#e76b6b'" @input="patchSelected({ accentColor: ($event.target as HTMLInputElement).value })" />
              </label>
            </div>
          </template>
        </div>

        <div class="insp-group">
          <div class="sec-head">Screen position</div>
          <div class="row-2">
            <label class="wire-lbl">Across
              <select class="field-in" :value="selectedWidget.pinX||'center'" @change="patchSelected({pinX:($event.target as HTMLSelectElement).value as NuiWidget['pinX']})">
                <option value="left">Left</option><option value="center">Center</option><option value="right">Right</option>
              </select>
            </label>
            <label class="wire-lbl">Down
              <select class="field-in" :value="selectedWidget.pinY||'center'" @change="patchSelected({pinY:($event.target as HTMLSelectElement).value as NuiWidget['pinY']})">
                <option value="top">Top</option><option value="center">Center</option><option value="bottom">Bottom</option>
              </select>
            </label>
          </div>
          <p class="fld-hint">Anchor inside the player’s safe area. Preview to check wide and narrow screens.</p>
          <details v-if="['heading','text','badge','button'].includes(selectedWidget.type)">
            <summary>Translate this text</summary>
            <label class="wire-lbl">Language tag<input class="field-in" v-model.trim="locale" maxlength="16" placeholder="es" /></label>
            <label class="wire-lbl">Translation<input class="field-in" :disabled="!/^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$/.test(locale)"
              :value="selectedWidget.translations?.[locale]||''" @input="patchSelected({translations:{...selectedWidget.translations,[locale]:($event.target as HTMLInputElement).value}})" /></label>
            <p class="fld-hint">Send <code>locale = '{{ locale }}'</code> with the open message. Empty text uses the original.</p>
          </details>
        </div>

        <!-- How the element talks to the resource's Lua -->
        <div class="insp-group">
          <div class="sec-head">Connect to your script</div>
          <p v-if="selectedWidget.type === 'panel' || selectedWidget.type === 'divider'" class="fld-hint">
            Panels and dividers are decoration. They show no values and send nothing to Lua.
          </p>
          <template v-else>
            <label class="wire-lbl">
              <span>Shows the value named</span>
              <input
                class="field-in mono"
                :value="selectedWidget.dataBindKey || ''"
                placeholder="cash"
                @input="patchSelected({ dataBindKey: ($event.target as HTMLInputElement).value })"
              />
            </label>
            <p class="fld-hint">
              Send it from Lua with
              <code>SendNUIMessage({ {{ selectedWidget.dataBindKey || 'cash' }} = ... })</code>.
              <template v-if="selectedWidget.type === 'input'">
                What the player types is also sent to Lua under this name when a button is clicked.
              </template>
            </p>
            <ButtonConnection v-if="selectedWidget.type==='button'" :key="selectedWidget.id" :widget="selectedWidget"
              :widgets="modelValue" :resource="resourceName" @patch="patchSelected($event)" />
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

/* One clear keyboard focus ring for everything in the designer. */
.designer-shell button:focus-visible,
.designer-shell select:focus-visible,
.designer-shell input:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.designer-shell .layers-list button:focus-visible { outline-offset: -2px; }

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
.layers-empty { margin: 0; font-size: 11.5px; line-height: 1.5; color: var(--muted); }
.layer-row {
  display: flex;
  align-items: center;
  gap: 2px;
  padding-right: 4px;
  border-radius: 5px;
  font-size: 11.5px;
  color: var(--text2);
}
.layer-row:hover { background: var(--subtle); }
/* Selected rows get a bar and bolder text as well as the colour. */
.layer-row.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
  box-shadow: inset 2px 0 0 var(--acc);
}
.layer-pick {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 6px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.layer-kind {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 2px;
  border-radius: 3px;
  background: var(--chip);
  color: var(--muted);
  flex-shrink: 0;
}
.layer-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.grp-dot {
  font-size: 9.5px;
  font-weight: 600;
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
.cab-hint {
  min-width: 0;
  font-size: 11px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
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
/* Keyboard focus on the stage: white, so it reads on every backdrop and differs from "selected". */
.stage-widget:focus-visible { outline: 2px solid #ffffff; outline-offset: 3px; }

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
  padding: 0 4px;
  border-radius: 4px;
}
.designer-shell .inline-text-edit:focus-visible { outline: 2px solid var(--acc); outline-offset: -2px; }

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
  grid-template-columns: 1fr;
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
.sync-btn.primary:hover { filter: brightness(1.08); }
.designer-shell .sync-btn.primary:focus-visible { outline-offset: 2px; }

.insp-empty { padding: 18px 14px; color: var(--muted); font-size: 12px; line-height: 1.55; }
.insp-empty-title { font-weight: 600; color: var(--text); margin: 0 0 6px; }
.insp-empty code { font-family: var(--mono); color: var(--text2); font-size: 11px; }
.insp-empty .hint { color: var(--muted); font-size: 11px; line-height: 1.9; margin-top: 10px; }
.fld-hint { margin: 0; font-size: 10.5px; line-height: 1.5; color: var(--muted); }
.fld-hint code { font-family: var(--mono); font-size: 10px; color: var(--text2); word-break: break-all; }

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

.num-grid { display: grid; grid-template-columns: repeat(2, 1fr); gap: 5px; }
.num-grid label {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 4px 6px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--code);
}
.num-grid span { font-size: 10.5px; color: var(--muted); white-space: nowrap; }
/* The ring goes on the whole cell, so the bare number field needs none of its own. */
.num-grid label:focus-within { border-color: var(--acc); outline: 2px solid var(--acc); outline-offset: 1px; }
.designer-shell .num-grid input:focus-visible { outline: none; }
.num-grid input {
  width: 100%;
  min-width: 0;
  border: none;
  background: transparent;
  color: var(--text);
  font-family: var(--mono);
  font-size: 11px;
  text-align: right;
}

.row-2 { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; align-items: end; }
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
