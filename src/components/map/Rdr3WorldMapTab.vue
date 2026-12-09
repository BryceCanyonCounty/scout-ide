<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import L from 'leaflet';
import 'leaflet/dist/leaflet.css';
import {
  MapPin,
  Pentagon,
  Circle,
  Square,
  MousePointer2,
  Plus,
  Trash2,
  Copy,
  Check,
  CornerDownLeft,
  Compass,
  FileSearch,
  Layers,
  CheckCircle2,
  X,
  Undo2,
  Redo2,
  Code2,
  ExternalLink,
  RefreshCw,
} from 'lucide-vue-next';
import {
  BLIP_SPRITES,
  computePolyMetrics,
  estimateRdr3Z,
  formatSingleFeatureForCode,
  getBoxCorners,
  mapFeatures,
  mapRedoStack,
  mapStudioState,
  mapUndoStack,
  parseSpatialFeaturesFromLua,
  RDR2_LAT_OFFSET,
  RDR2_LNG_OFFSET,
  RDR2_SCALE,
  RDR3_LANDMARKS,
  redoMapEdit,
  snapshotMapHistory,
  undoMapEdit,
  type BlipItem,
  type BoxZoneItem,
  type CircleZoneItem,
  type Landmark,
  type MapFeature,
  type PolyZoneItem,
  type TileTheme,
} from './mapStudioModel';

const props = defineProps<{
  activeFilePath?: string | null;
  activeFileContent?: string | null;
  activeFileName?: string | null;
  /** Inside Resource Studio, whose header already has the code view. */
  embedded?: boolean;
}>();

const emit = defineEmits<{
  (e: 'insert-code', code: string): void;
  (e: 'jump-to-code', payload: { filePath: string; line: number }): void;
  (e: 'patch-code-feature', payload: { filePath: string; rawSnippet: string; replacement: string; line: number }): void;
  (e: 'toast', msg: string): void;
}>();

function gameToLatLng(x: number, y: number): L.LatLngExpression {
  const nx = Number.isFinite(Number(x)) ? Number(x) : 0;
  const ny = Number.isFinite(Number(y)) ? Number(y) : 0;
  return [RDR2_SCALE * ny + RDR2_LAT_OFFSET, RDR2_SCALE * nx + RDR2_LNG_OFFSET];
}

function fmtNum(v: unknown, digits = 0): string {
  const n = Number(v);
  return (Number.isFinite(n) ? n : 0).toFixed(digits);
}

function latLngToGame(latlng: L.LatLng): { x: number; y: number } {
  return {
    x: Math.round(((latlng.lng - RDR2_LNG_OFFSET) / RDR2_SCALE) * 100) / 100,
    y: Math.round(((latlng.lat - RDR2_LAT_OFFSET) / RDR2_SCALE) * 100) / 100,
  };
}

const TILE_LAYERS: Record<TileTheme, { label: string; url: string; maxNativeZoom: number }> = {
  detailed: {
    label: 'Detailed',
    url: 'https://map-tiles.b-cdn.net/assets/rdr3/webp/detailed/{z}/{x}_{y}.webp',
    maxNativeZoom: 6,
  },
  dark: {
    label: 'Dark',
    url: 'https://map-tiles.b-cdn.net/assets/rdr3/webp/darkmode/{z}/{x}_{y}.webp',
    maxNativeZoom: 6,
  },
  default: {
    label: 'RDR2 Original',
    url: 'https://s.rsg.sc/sc/images/games/RDR2/map/game/{z}/{x}/{y}.jpg',
    maxNativeZoom: 5,
  },
  black: {
    label: 'Minimal',
    url: 'https://map-tiles.b-cdn.net/assets/rdr3/webp/black/{z}/{x}_{y}.webp',
    maxNativeZoom: 6,
  },
};

const mapHostEl = ref<HTMLElement | null>(null);
const cursorCoords = ref({ x: -280.4, y: 790.2, z: 118.4 });
const landmarkSearch = ref('');
const copied = ref(false);
const codeDrawerOpen = ref(false);
const draftPolyPoints = ref<Array<{ x: number; y: number }>>([]);

const selectedFeature = computed(
  () => mapFeatures.value.find((f) => f.id === mapStudioState.selectedId) ?? null
);

const selectedPolyMetrics = computed(() => {
  const f = selectedFeature.value;
  if (!f || f.kind !== 'polyzone') return null;
  return computePolyMetrics(f.points);
});

const filteredLandmarks = computed(() => {
  const q = landmarkSearch.value.trim().toLowerCase();
  if (!q) return RDR3_LANDMARKS;
  return RDR3_LANDMARKS.filter(
    (l) => l.name.toLowerCase().includes(q) || l.region.toLowerCase().includes(q)
  );
});

// ---------- Leaflet Instance + Zero-Tear 60fps Interactive Dragging ----------
let map: L.Map | null = null;
let currentTileLayer: L.TileLayer | null = null;
let overlayGroup: L.LayerGroup | null = null;
let draftGroup: L.LayerGroup | null = null;
let isDraggingOnMap = false; // CRITICAL: prevents Vue deep watch from tearing down Leaflet markers mid-drag!

function applyTileLayer(theme: TileTheme) {
  if (!map) return;
  if (currentTileLayer) map.removeLayer(currentTileLayer);
  const spec = TILE_LAYERS[theme];
  const mapBoundary = L.latLngBounds(L.latLng(-144, 0), L.latLng(0, 176));
  currentTileLayer = L.tileLayer(spec.url, {
    noWrap: true,
    bounds: mapBoundary,
    minZoom: 2,
    maxZoom: 7,
    maxNativeZoom: spec.maxNativeZoom,
    tileSize: 256,
  }).addTo(map);
}

function makePinIcon(color: string, label: string, selected: boolean) {
  return L.divIcon({
    className: 'scout-map-pin-wrap',
    html: `<div class="scout-pin ${selected ? 'sel' : ''}" style="--pin:${color}"><span class="dot"></span><span class="lbl">${label}</span></div>`,
    iconSize: [20, 20],
    iconAnchor: [10, 10],
  });
}

function makeVertexIcon(index: number) {
  return L.divIcon({
    className: 'scout-vertex-wrap',
    html: `<div class="scout-vertex" title="Drag vertex #${index + 1} · Right-click to delete">${index + 1}</div>`,
    iconSize: [20, 20],
    iconAnchor: [10, 10],
  });
}

function makeMidpointIcon() {
  return L.divIcon({
    className: 'scout-mid-wrap',
    html: `<div class="scout-mid" title="Click or drag to insert a new vertex here">+</div>`,
    iconSize: [16, 16],
    iconAnchor: [8, 8],
  });
}

function makeMoveCenterIcon(label: string) {
  return L.divIcon({
    className: 'scout-move-wrap',
    html: `<div class="scout-move" title="Drag to move entire ${label}">✥</div>`,
    iconSize: [24, 24],
    iconAnchor: [12, 12],
  });
}

function makeRadiusHandleIcon(radius: number) {
  return L.divIcon({
    className: 'scout-rad-wrap',
    html: `<div class="scout-rad" title="Drag to resize radius (${radius}m)">↔</div>`,
    iconSize: [22, 22],
    iconAnchor: [11, 11],
  });
}

function renderOverlays() {
  if (!map || !overlayGroup || isDraggingOnMap) return;
  overlayGroup.clearLayers();

  for (const feat of mapFeatures.value) {
    const isSel = feat.id === mapStudioState.selectedId;

    // 1. BLIP MARKER (60fps Draggable)
    if (feat.kind === 'blip') {
      const marker = L.marker(gameToLatLng(feat.x, feat.y), {
        draggable: true,
        icon: makePinIcon(feat.color, feat.label, isSel),
      });
      marker.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      marker.on('dragstart', () => {
        isDraggingOnMap = true;
        snapshotMapHistory();
        mapStudioState.selectedId = feat.id;
      });
      marker.on('drag', () => {
        const g = latLngToGame(marker.getLatLng());
        feat.x = g.x;
        feat.y = g.y;
      });
      marker.on('dragend', () => {
        const g = latLngToGame(marker.getLatLng());
        feat.x = g.x;
        feat.y = g.y;
        feat.z = estimateRdr3Z(g.x, g.y);
        isDraggingOnMap = false;
        renderOverlays();
      });
      marker.addTo(overlayGroup);
    }

    // 2. CIRCLE ZONE (Draggable Center + Live Draggable Outer Radius Edge Handle!)
    else if (feat.kind === 'circle') {
      const circle = L.circle(gameToLatLng(feat.x, feat.y), {
        radius: Math.max(5, feat.radius) * RDR2_SCALE,
        color: feat.color,
        weight: isSel ? 2.5 : 1.6,
        fillColor: feat.color,
        fillOpacity: isSel ? 0.28 : 0.15,
        dashArray: isSel ? undefined : '5 4',
      });
      circle.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      circle.addTo(overlayGroup);

      // Center move handle
      const centerHandle = L.marker(gameToLatLng(feat.x, feat.y), {
        draggable: true,
        icon: makePinIcon(feat.color, `${feat.name} (${feat.radius}m)`, isSel),
      });
      centerHandle.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      centerHandle.on('dragstart', () => {
        isDraggingOnMap = true;
        snapshotMapHistory();
        mapStudioState.selectedId = feat.id;
      });
      centerHandle.on('drag', () => {
        const ll = centerHandle.getLatLng();
        circle.setLatLng(ll);
        const g = latLngToGame(ll);
        feat.x = g.x;
        feat.y = g.y;
      });
      centerHandle.on('dragend', () => {
        const g = latLngToGame(centerHandle.getLatLng());
        feat.x = g.x;
        feat.y = g.y;
        feat.z = estimateRdr3Z(g.x, g.y);
        isDraggingOnMap = false;
        renderOverlays();
      });
      centerHandle.addTo(overlayGroup);

      // Outer edge radius handle (when selected!)
      if (isSel) {
        const radMarker = L.marker(gameToLatLng(feat.x + feat.radius, feat.y), {
          draggable: true,
          icon: makeRadiusHandleIcon(feat.radius),
        });
        radMarker.on('dragstart', () => {
          isDraggingOnMap = true;
          snapshotMapHistory();
        });
        radMarker.on('drag', () => {
          const g = latLngToGame(radMarker.getLatLng());
          const nextR = Math.max(5, Math.round(Math.hypot(g.x - feat.x, g.y - feat.y)));
          feat.radius = nextR;
          circle.setRadius(nextR * RDR2_SCALE);
        });
        radMarker.on('dragend', () => {
          isDraggingOnMap = false;
          renderOverlays();
        });
        radMarker.addTo(overlayGroup);
      }
    }

    // 3. BOX ZONE (Rotated Rectangle + Draggable Center Handle!)
    else if (feat.kind === 'box') {
      const corners = getBoxCorners(feat);
      const poly = L.polygon(
        corners.map((c) => gameToLatLng(c.x, c.y)),
        {
          color: feat.color,
          weight: isSel ? 2.5 : 1.6,
          fillColor: feat.color,
          fillOpacity: isSel ? 0.28 : 0.15,
        }
      );
      poly.bindTooltip(`${feat.name} (${feat.width}×${feat.length}m · ${feat.heading}°)`, { sticky: true });
      poly.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      poly.addTo(overlayGroup);

      const moveHandle = L.marker(gameToLatLng(feat.x, feat.y), {
        draggable: true,
        icon: isSel ? makeMoveCenterIcon(feat.name) : makePinIcon(feat.color, feat.name, false),
      });
      moveHandle.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      moveHandle.on('dragstart', () => {
        isDraggingOnMap = true;
        snapshotMapHistory();
        mapStudioState.selectedId = feat.id;
      });
      moveHandle.on('drag', () => {
        const g = latLngToGame(moveHandle.getLatLng());
        feat.x = g.x;
        feat.y = g.y;
        const updated = getBoxCorners(feat);
        poly.setLatLngs(updated.map((c) => gameToLatLng(c.x, c.y)));
      });
      moveHandle.on('dragend', () => {
        feat.z = estimateRdr3Z(feat.x, feat.y);
        isDraggingOnMap = false;
        renderOverlays();
      });
      moveHandle.addTo(overlayGroup);
    }

    // 4. POLYZONE (60fps Vertex Dragging + Midpoint '+' Insert Handles + Centroid Whole-Zone Move!)
    else if (feat.kind === 'polyzone' && feat.points.length >= 3) {
      const latlngs = feat.points.map((p) => gameToLatLng(p.x, p.y));
      const poly = L.polygon(latlngs, {
        color: feat.color,
        weight: isSel ? 2.6 : 1.6,
        fillColor: feat.color,
        fillOpacity: isSel ? 0.28 : 0.15,
      });
      poly.bindTooltip(`${feat.name} (${feat.points.length} pts)`, { sticky: true });
      poly.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      poly.addTo(overlayGroup);

      if (isSel) {
        // A. Whole-Polygon Centroid Move Handle (✥)
        const cx = feat.points.reduce((acc, p) => acc + p.x, 0) / feat.points.length;
        const cy = feat.points.reduce((acc, p) => acc + p.y, 0) / feat.points.length;
        const centroidMarker = L.marker(gameToLatLng(cx, cy), {
          draggable: true,
          icon: makeMoveCenterIcon(feat.name),
        });
        let origPts: Array<{ x: number; y: number }> = [];
        let origCenter = { x: cx, y: cy };
        centroidMarker.on('dragstart', () => {
          isDraggingOnMap = true;
          snapshotMapHistory();
          origPts = feat.points.map((p) => ({ ...p }));
          origCenter = latLngToGame(centroidMarker.getLatLng());
        });
        centroidMarker.on('drag', () => {
          const cur = latLngToGame(centroidMarker.getLatLng());
          const dx = cur.x - origCenter.x;
          const dy = cur.y - origCenter.y;
          feat.points.forEach((p, idx) => {
            p.x = Math.round((origPts[idx].x + dx) * 100) / 100;
            p.y = Math.round((origPts[idx].y + dy) * 100) / 100;
          });
          poly.setLatLngs(feat.points.map((p) => gameToLatLng(p.x, p.y)));
        });
        centroidMarker.on('dragend', () => {
          isDraggingOnMap = false;
          renderOverlays();
        });
        centroidMarker.addTo(overlayGroup);

        // B. Edge Midpoint '+' Handles (Click or Drag to Insert New Vertex!)
        feat.points.forEach((pt, idx) => {
          const nextPt = feat.points[(idx + 1) % feat.points.length];
          const mx = (pt.x + nextPt.x) / 2;
          const my = (pt.y + nextPt.y) / 2;
          const midMarker = L.marker(gameToLatLng(mx, my), {
            draggable: true,
            icon: makeMidpointIcon(),
          });
          let insertedIdx = -1;
          midMarker.on('click', (ev) => {
            L.DomEvent.stopPropagation(ev);
            snapshotMapHistory();
            feat.points.splice(idx + 1, 0, {
              x: Math.round(mx * 100) / 100,
              y: Math.round(my * 100) / 100,
            });
            renderOverlays();
          });
          midMarker.on('dragstart', () => {
            isDraggingOnMap = true;
            snapshotMapHistory();
            insertedIdx = idx + 1;
            feat.points.splice(insertedIdx, 0, {
              x: Math.round(mx * 100) / 100,
              y: Math.round(my * 100) / 100,
            });
          });
          midMarker.on('drag', () => {
            if (insertedIdx === -1) return;
            const g = latLngToGame(midMarker.getLatLng());
            feat.points[insertedIdx] = g;
            poly.setLatLngs(feat.points.map((p) => gameToLatLng(p.x, p.y)));
          });
          midMarker.on('dragend', () => {
            insertedIdx = -1;
            isDraggingOnMap = false;
            renderOverlays();
          });
          midMarker.addTo(overlayGroup!);
        });

        // C. Numbered Draggable Vertex Handles (1, 2, 3...) + Right-Click to Delete Vertex!
        feat.points.forEach((pt, idx) => {
          const vm = L.marker(gameToLatLng(pt.x, pt.y), {
            draggable: true,
            icon: makeVertexIcon(idx),
            zIndexOffset: 200,
          });
          vm.on('dragstart', () => {
            isDraggingOnMap = true;
            snapshotMapHistory();
          });
          vm.on('drag', () => {
            const g = latLngToGame(vm.getLatLng());
            feat.points[idx].x = g.x;
            feat.points[idx].y = g.y;
            poly.setLatLngs(feat.points.map((p) => gameToLatLng(p.x, p.y)));
          });
          vm.on('dragend', () => {
            const g = latLngToGame(vm.getLatLng());
            feat.points[idx].x = g.x;
            feat.points[idx].y = g.y;
            isDraggingOnMap = false;
            renderOverlays();
          });
          vm.on('contextmenu', (ev) => {
            L.DomEvent.stopPropagation(ev);
            if (feat.points.length <= 3) {
              emit('toast', 'A PolyZone needs at least 3 vertices');
              return;
            }
            snapshotMapHistory();
            feat.points.splice(idx, 1);
            renderOverlays();
          });
          vm.addTo(overlayGroup!);
        });
      }
    }
  }
}

function renderDraftPoly() {
  if (!draftGroup) return;
  draftGroup.clearLayers();
  if (draftPolyPoints.value.length === 0) return;

  const latlngs = draftPolyPoints.value.map((p) => gameToLatLng(p.x, p.y));
  if (latlngs.length >= 2) {
    L.polyline(latlngs, { color: '#e76b6b', weight: 2.2, dashArray: '5 4' }).addTo(draftGroup);
  }
  if (latlngs.length >= 3) {
    L.polygon(latlngs, { color: '#e76b6b', weight: 1.5, fillColor: '#e76b6b', fillOpacity: 0.2 }).addTo(
      draftGroup
    );
  }
  draftPolyPoints.value.forEach((pt, i) => {
    L.marker(gameToLatLng(pt.x, pt.y), { icon: makeVertexIcon(i), interactive: false }).addTo(
      draftGroup!
    );
  });
}

function finishDraftPoly() {
  if (draftPolyPoints.value.length < 3) {
    emit('toast', 'Click at least 3 points on the map to create a PolyZone');
    return;
  }
  snapshotMapHistory();
  const first = draftPolyPoints.value[0];
  const baseZ = estimateRdr3Z(first.x, first.y);
  const id = `poly_${Date.now()}`;
  mapFeatures.value.push({
    id,
    kind: 'polyzone',
    name: `scout_zone_${mapFeatures.value.filter((f) => f.kind === 'polyzone').length + 1}`,
    color: '#6fb98a',
    points: [...draftPolyPoints.value],
    minZ: Math.round((baseZ - 6) * 10) / 10,
    maxZ: Math.round((baseZ + 20) * 10) / 10,
    debugPoly: true,
  });
  draftPolyPoints.value = [];
  mapStudioState.selectedId = id;
  mapStudioState.activeTool = 'select';
  emit('toast', 'Created PolyZone! Drag vertices, + midpoints, or ✥ center to refine.');
}

function cancelDraftPoly() {
  draftPolyPoints.value = [];
  mapStudioState.activeTool = 'select';
}

function flyToLandmark(lm: Landmark) {
  map?.flyTo(gameToLatLng(lm.x, lm.y), 5, { duration: 0.6 });
}

function flyToFeature(f: MapFeature) {
  mapStudioState.selectedId = f.id;
  if (!map) return;
  if (f.kind === 'polyzone' && f.points.length >= 3) {
    const bounds = L.latLngBounds(f.points.map((p) => gameToLatLng(p.x, p.y)));
    map.fitBounds(bounds.pad(0.5), { maxZoom: 6 });
  } else if (f.kind === 'box') {
    const bounds = L.latLngBounds(getBoxCorners(f).map((p) => gameToLatLng(p.x, p.y)));
    map.fitBounds(bounds.pad(0.6), { maxZoom: 6 });
  } else if (f.kind === 'blip' || f.kind === 'circle') {
    map.flyTo(gameToLatLng(f.x, f.y), 5, { duration: 0.5 });
  }
}

function removeFeature(id: string) {
  snapshotMapHistory();
  mapFeatures.value = mapFeatures.value.filter((f) => f.id !== id);
  if (mapStudioState.selectedId === id) mapStudioState.selectedId = mapFeatures.value[0]?.id ?? null;
}

function addPolyVertex() {
  const f = selectedFeature.value;
  if (!f || f.kind !== 'polyzone' || f.points.length < 2) return;
  snapshotMapHistory();
  const a = f.points[f.points.length - 1];
  const b = f.points[0];
  f.points.push({
    x: Math.round(((a.x + b.x) / 2) * 100) / 100,
    y: Math.round(((a.y + b.y) / 2) * 100) / 100,
  });
}

function removePolyVertex(idx: number) {
  const f = selectedFeature.value;
  if (!f || f.kind !== 'polyzone' || f.points.length <= 3) return;
  snapshotMapHistory();
  f.points.splice(idx, 1);
}

function updateBlipSprite(spriteId: string) {
  const f = selectedFeature.value;
  if (!f || f.kind !== 'blip') return;
  const meta = BLIP_SPRITES.find((s) => s.id === spriteId);
  f.sprite = spriteId;
  if (meta) f.color = meta.color;
}

// 2-Way Code Sync: Import ALL PolyZones, BoxZones, CircleZones & vector3s from active Lua file!
function importFromActiveLua() {
  const src = props.activeFileContent ?? '';
  const fPath = props.activeFilePath || 'playground/client/welcome.lua';
  const fName = props.activeFileName || 'welcome.lua';
  if (!src.trim()) {
    emit('toast', 'Open a Lua file with vector3(...) or PolyZone:Create(...) first');
    return;
  }
  const parsed = parseSpatialFeaturesFromLua(src, fPath, fName);
  if (parsed.length === 0) {
    emit('toast', `No vector3 / PolyZone / CircleZone / BoxZone found in ${fName}`);
    return;
  }
  snapshotMapHistory();
  // Replace previous imports from the same file so repeated clicks never duplicate
  mapFeatures.value = [
    ...mapFeatures.value.filter((f) => f.source?.filePath !== fPath),
    ...parsed,
  ];
  mapStudioState.selectedId = parsed[0].id;
  flyToFeature(parsed[0]);
  emit('toast', `Linked ${parsed.length} spatial feature(s) from ${fName} — edit on map & click Update in Code!`);
}

function applySelectedBackToCode() {
  const f = selectedFeature.value;
  if (!f) return;
  const replacement = formatSingleFeatureForCode(f, mapStudioState.codeFormat);
  if (f.source) {
    emit('patch-code-feature', {
      filePath: f.source.filePath,
      rawSnippet: f.source.rawSnippet,
      replacement,
      line: f.source.startLine,
    });
    f.source.rawSnippet = replacement;
  } else {
    emit('insert-code', replacement + '\n');
  }
}

// ---------- Full RedM Lua Code Generator ----------
const generatedLua = computed(() => {
  const blips = mapFeatures.value.filter((f): f is BlipItem => f.kind === 'blip');
  const circles = mapFeatures.value.filter((f): f is CircleZoneItem => f.kind === 'circle');
  const boxes = mapFeatures.value.filter((f): f is BoxZoneItem => f.kind === 'box');
  const polys = mapFeatures.value.filter((f): f is PolyZoneItem => f.kind === 'polyzone');

  if (mapStudioState.codeFormat === 'polyzone') {
    const blocks: string[] = [
      `-- Auto-generated by Scout IDE RDR3 Map & PolyZone Studio`,
      ``,
    ];
    for (const pz of polys) {
      blocks.push(
        formatSingleFeatureForCode(pz, 'polyzone'),
        `${pz.name}:onPlayerInOut(function(isPointInside)`,
        `    print(isPointInside and '[PolyZone] Entered ${pz.name}' or '[PolyZone] Exited ${pz.name}')`,
        `end)`,
        ``
      );
    }
    for (const bx of boxes) {
      blocks.push(formatSingleFeatureForCode(bx, 'polyzone'), ``);
    }
    for (const cz of circles) {
      blocks.push(formatSingleFeatureForCode(cz, 'polyzone'), ``);
    }
    return blocks.join('\n');
  }

  if (mapStudioState.codeFormat === 'ox_lib') {
    const blocks: string[] = [`-- Auto-generated ox_lib Zones (RedM Lua 5.4)`, ``];
    for (const pz of polys) blocks.push(formatSingleFeatureForCode(pz, 'ox_lib'), ``);
    for (const bx of boxes) blocks.push(formatSingleFeatureForCode(bx, 'ox_lib'), ``);
    for (const cz of circles) blocks.push(formatSingleFeatureForCode(cz, 'ox_lib'), ``);
    return blocks.join('\n');
  }

  if (mapStudioState.codeFormat === 'bcc') {
    const rows = blips
      .map(
        (b) =>
          `    table.insert(activeBlips, BccUtils.Blips:SetBlip('${b.label.replace(/'/g, "\\'")}', '${b.sprite}', 0.2, ${b.x.toFixed(2)}, ${b.y.toFixed(2)}, ${b.z.toFixed(2)}))`
      )
      .join('\n');
    return `local BccUtils = exports['bcc-utils'].initiate()\nlocal activeBlips = {}\n\nCreateThread(function()\n${rows || '    -- Place a Blip on the map'}\nend)\n\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    for _, b in ipairs(activeBlips) do b:Remove() end\nend)\n`;
  }

  if (mapStudioState.codeFormat === 'config') {
    const bRows = blips
      .map((b) => `    { label = '${b.label.replace(/'/g, "\\'")}', sprite = '${b.sprite}', coords = vector4(${b.x.toFixed(2)}, ${b.y.toFixed(2)}, ${b.z.toFixed(2)}, ${b.heading}) },`)
      .join('\n');
    const zRows = polys
      .map((p) => `    ${p.name} = { minZ = ${p.minZ}, maxZ = ${p.maxZ}, points = { ${p.points.map((pt) => `vector2(${pt.x.toFixed(1)}, ${pt.y.toFixed(1)})`).join(', ')} } },`)
      .join('\n');
    return `Config.Blips = {\n${bRows}\n}\n\nConfig.Zones = {\n${zRows}\n}\n`;
  }

  const rows = blips
    .map(
      (b) => `    do\n        local blip = BlipAddForCoords(1664425300, ${b.x.toFixed(2)}, ${b.y.toFixed(2)}, ${b.z.toFixed(2)})\n        SetBlipSprite(blip, \`${b.sprite}\`, true)\n        Citizen.InvokeNative(0x9CB1A1623062F402, blip, '${b.label.replace(/'/g, "\\'")}')\n        activeBlips[#activeBlips + 1] = blip\n    end`
    )
    .join('\n');
  return `local activeBlips = {}\n\nCreateThread(function()\n${rows || '    -- Place a Blip on the map'}\nend)\n\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    for _, blip in ipairs(activeBlips) do\n        if DoesBlipExist(blip) then RemoveBlip(blip) end\n    end\nend)\n`;
});

function copyLua() {
  navigator.clipboard?.writeText(generatedLua.value);
  copied.value = true;
  emit('toast', 'Copied RDR3 Map / PolyZone Lua');
  window.setTimeout(() => (copied.value = false), 1400);
}

watch(() => mapStudioState.tileTheme, (t) => applyTileLayer(t));
watch([mapFeatures, () => mapStudioState.selectedId], () => renderOverlays(), { deep: true });
watch(draftPolyPoints, () => renderDraftPoly(), { deep: true });
watch(
  () => mapStudioState.focusRequestId,
  () => {
    if (selectedFeature.value) flyToFeature(selectedFeature.value);
  }
);

function onMapKeyDown(ev: KeyboardEvent) {
  const tag = (ev.target as HTMLElement | null)?.tagName;
  if (tag && ['INPUT', 'TEXTAREA', 'SELECT'].includes(tag)) return;
  const mod = ev.ctrlKey || ev.metaKey;
  if (mod && !ev.shiftKey && ev.key.toLowerCase() === 'z') {
    ev.preventDefault();
    undoMapEdit();
  } else if (mod && (ev.key.toLowerCase() === 'y' || (ev.shiftKey && ev.key.toLowerCase() === 'z'))) {
    ev.preventDefault();
    redoMapEdit();
  } else if (ev.key === 'Escape' && mapStudioState.activeTool === 'polyzone') {
    cancelDraftPoly();
  }
}

let ro: ResizeObserver | null = null;
onMounted(() => {
  window.addEventListener('keydown', onMapKeyDown);
  if (!mapHostEl.value) return;
  const maxBounds = L.latLngBounds(L.latLng(-160, -20), L.latLng(16, 196));
  map = L.map(mapHostEl.value, {
    crs: L.CRS.Simple,
    minZoom: 2,
    maxZoom: 7,
    zoomSnap: 0.5,
    attributionControl: false,
    maxBounds,
    doubleClickZoom: false,
  });

  map.setView(gameToLatLng(-280.4, 790.2), 4.5);
  applyTileLayer(mapStudioState.tileTheme);

  overlayGroup = L.layerGroup().addTo(map);
  draftGroup = L.layerGroup().addTo(map);
  renderOverlays();
  if (selectedFeature.value) flyToFeature(selectedFeature.value);

  map.on('mousemove', (ev: L.LeafletMouseEvent) => {
    const g = latLngToGame(ev.latlng);
    cursorCoords.value = { x: g.x, y: g.y, z: estimateRdr3Z(g.x, g.y) };
  });

  map.on('click', (ev: L.LeafletMouseEvent) => {
    const g = latLngToGame(ev.latlng);
    const z = estimateRdr3Z(g.x, g.y);

    if (mapStudioState.activeTool === 'blip') {
      snapshotMapHistory();
      const sp = BLIP_SPRITES[mapFeatures.value.length % BLIP_SPRITES.length];
      const id = `blip_${Date.now()}`;
      mapFeatures.value.push({
        id,
        kind: 'blip',
        label: `${sp.label} ${mapFeatures.value.length + 1}`,
        sprite: sp.id,
        color: sp.color,
        x: g.x,
        y: g.y,
        z,
        heading: 0,
      });
      mapStudioState.selectedId = id;
      mapStudioState.activeTool = 'select';
    } else if (mapStudioState.activeTool === 'circle') {
      snapshotMapHistory();
      const id = `circle_${Date.now()}`;
      mapFeatures.value.push({
        id,
        kind: 'circle',
        name: `circle_zone_${mapFeatures.value.filter((f) => f.kind === 'circle').length + 1}`,
        color: '#e0a44a',
        x: g.x,
        y: g.y,
        z,
        radius: 45,
        debugPoly: true,
      });
      mapStudioState.selectedId = id;
      mapStudioState.activeTool = 'select';
    } else if (mapStudioState.activeTool === 'box') {
      snapshotMapHistory();
      const id = `box_${Date.now()}`;
      mapFeatures.value.push({
        id,
        kind: 'box',
        name: `box_zone_${mapFeatures.value.filter((f) => f.kind === 'box').length + 1}`,
        color: '#8ec1f2',
        x: g.x,
        y: g.y,
        z,
        length: 30,
        width: 20,
        heading: 0,
        minZ: Math.round((z - 4) * 10) / 10,
        maxZ: Math.round((z + 10) * 10) / 10,
        debugPoly: true,
      });
      mapStudioState.selectedId = id;
      mapStudioState.activeTool = 'select';
    } else if (mapStudioState.activeTool === 'polyzone') {
      draftPolyPoints.value.push({ x: g.x, y: g.y });
    }
  });

  map.on('dblclick', () => {
    if (mapStudioState.activeTool === 'polyzone' && draftPolyPoints.value.length >= 3) {
      finishDraftPoly();
    }
  });

  if (typeof ResizeObserver !== 'undefined') {
    ro = new ResizeObserver(() => map?.invalidateSize());
    ro.observe(mapHostEl.value);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onMapKeyDown);
  ro?.disconnect();
  map?.remove();
  map = null;
});
</script>

<template>
  <div class="map-workbench">
    <!-- Top GIS Map & PolyZone Studio Bar -->
    <header class="map-bar">
      <div class="bar-left">
        <div class="seg" title="Map Interaction Tool">
          <button :class="{ active: mapStudioState.activeTool === 'select' }" @click="mapStudioState.activeTool = 'select'">
            <MousePointer2 :size="14" /> Edit / Pan
          </button>
          <button :class="{ active: mapStudioState.activeTool === 'polyzone' }" @click="mapStudioState.activeTool = 'polyzone'">
            <Pentagon :size="14" /> PolyZone
          </button>
          <button :class="{ active: mapStudioState.activeTool === 'box' }" @click="mapStudioState.activeTool = 'box'">
            <Square :size="14" /> BoxZone
          </button>
          <button :class="{ active: mapStudioState.activeTool === 'circle' }" @click="mapStudioState.activeTool = 'circle'">
            <Circle :size="14" /> CircleZone
          </button>
          <button :class="{ active: mapStudioState.activeTool === 'blip' }" @click="mapStudioState.activeTool = 'blip'">
            <MapPin :size="14" /> Blip
          </button>
        </div>

        <div class="bar-div"></div>

        <button class="tool-btn" :disabled="mapUndoStack.length === 0" title="Undo (Ctrl+Z)" @click="undoMapEdit">
          <Undo2 :size="14" />
        </button>
        <button class="tool-btn" :disabled="mapRedoStack.length === 0" title="Redo (Ctrl+Y)" @click="redoMapEdit">
          <Redo2 :size="14" />
        </button>
      </div>

      <div class="bar-right">
        <div class="seg" title="Real RDR2 Map Tile Layer">
          <button
            v-for="(spec, key) in TILE_LAYERS"
            :key="key"
            :class="{ active: mapStudioState.tileTheme === key }"
            @click="mapStudioState.tileTheme = key as TileTheme"
          >
            {{ spec.label }}
          </button>
        </div>

        <button class="tool-btn" title="Bring in every coordinate and zone from the Lua file you have open, and keep them linked" @click="importFromActiveLua">
          <FileSearch :size="14" /> Import from Open File
        </button>
        <button
          v-if="!embedded"
          class="tool-btn"
          :class="{ active: codeDrawerOpen }"
          title="Toggle full-width Live Lua Export Drawer"
          @click="codeDrawerOpen = !codeDrawerOpen"
        >
          <Code2 :size="14" /> Live Lua
        </button>
      </div>
    </header>

    <div class="map-body">
      <div class="map-grid">
        <!-- Left Rail: Layers + Quick Town Jump -->
        <aside class="map-rail">
          <div class="rail-sec">
            <div class="sec-head"><Layers :size="13" /> Zones &amp; Blips ({{ mapFeatures.length }})</div>
            <div class="marker-list">
              <div
                v-for="f in mapFeatures"
                :key="f.id"
                class="marker-row"
                :class="{ active: mapStudioState.selectedId === f.id }"
                @click="flyToFeature(f)"
              >
                <span class="pin-dot" :style="{ background: f.color }"></span>
                <div class="m-meta">
                  <strong>{{ f.kind === 'blip' ? f.label : f.name }}</strong>
                  <span class="mono muted">
                    {{
                      f.kind === 'polyzone'
                        ? `Poly · ${f.points.length} pts`
                        : f.kind === 'box'
                          ? `Box · ${fmtNum(f.width)}×${fmtNum(f.length)}m`
                          : f.kind === 'circle'
                            ? `Circle · ${fmtNum(f.radius)}m`
                            : `${fmtNum(f.x)}, ${fmtNum(f.y)}`
                    }}
                    <template v-if="f.source"> · Ln {{ f.source.startLine }}</template>
                  </span>
                </div>
                <button class="del-btn" title="Delete layer" @click.stop="removeFeature(f.id)">
                  <Trash2 :size="13" />
                </button>
              </div>
            </div>
          </div>

          <div class="rail-sec landmarks-sec">
            <div class="sec-head">Jump to RDR3 Town</div>
            <input v-model="landmarkSearch" class="rail-search" placeholder="Valentine, Saint Denis…" />
            <div class="lm-list">
              <button
                v-for="lm in filteredLandmarks"
                :key="lm.name"
                class="lm-row"
                @click="flyToLandmark(lm)"
              >
                <Compass :size="13" class="acc" />
                <span>{{ lm.name }}</span>
                <span class="lm-reg">{{ lm.region }}</span>
              </button>
            </div>
          </div>
        </aside>

        <!-- Center Real Leaflet RDR2 Map Stage -->
        <div class="map-stage" :class="`tool-${mapStudioState.activeTool}`">
          <div ref="mapHostEl" class="leaflet-host"></div>

          <!-- Live Calibrated Coordinate HUD -->
          <div class="coord-float mono">
            vector3({{ cursorCoords.x.toFixed(2) }}, {{ cursorCoords.y.toFixed(2) }}, {{ cursorCoords.z.toFixed(1) }})
          </div>

          <div v-if="selectedFeature?.kind === 'polyzone'" class="edit-tip">
            Drag numbered vertices to reshape · Drag/click <strong>+</strong> to add corner · Drag <strong>✥</strong> to move zone · Right-click vertex to delete
          </div>

          <!-- Floating PolyZone Drawing Banner -->
          <div v-if="mapStudioState.activeTool === 'polyzone'" class="draw-banner">
            <span>Click map points to trace PolyZone ({{ draftPolyPoints.length }} pts)</span>
            <button class="banner-ok" :disabled="draftPolyPoints.length < 3" @click="finishDraftPoly">
              <CheckCircle2 :size="14" /> Finish Zone
            </button>
            <button class="banner-cancel" @click="cancelDraftPoly">
              <X :size="14" /> Cancel
            </button>
          </div>
        </div>

        <!-- Right Feature Inspector (Compact, High-Utility, 2-Way Code Linked!) -->
        <aside class="map-insp">
          <div v-if="!selectedFeature" class="insp-empty">
            Click any Blip, PolyZone, BoxZone, or CircleZone on the map to inspect &amp; edit its coordinates.
          </div>

          <div v-else class="insp-scroll">
            <!-- 2-Way Code Link Banner (when imported from a Lua file!) -->
            <div v-if="selectedFeature.source" class="code-link-card">
              <div class="clc-top">
                <span class="mono ok">{{ selectedFeature.source.fileName }}:{{ selectedFeature.source.startLine }}</span>
                <button
                  class="mini-link-btn"
                  title="Jump directly to this line in the Code Editor"
                  @click="emit('jump-to-code', { filePath: selectedFeature.source.filePath, line: selectedFeature.source.startLine })"
                >
                  <ExternalLink :size="12" /> Jump
                </button>
              </div>
              <button class="btn-ok full" @click="applySelectedBackToCode">
                <RefreshCw :size="13" /> Update in {{ selectedFeature.source.fileName }}
              </button>
            </div>

            <div class="sec-head">
              <span>{{ selectedFeature.kind.toUpperCase() }}</span>
              <input v-model="selectedFeature.color" type="color" class="color-dot" title="Zone / Pin Color" />
            </div>

            <!-- Blip Inspector -->
            <template v-if="selectedFeature.kind === 'blip'">
              <label class="fld">
                <span>Label</span>
                <input v-model="selectedFeature.label" />
              </label>
              <label class="fld">
                <span>RedLookup Blip Sprite</span>
                <select :value="selectedFeature.sprite" @change="updateBlipSprite(($event.target as HTMLSelectElement).value)">
                  <option v-for="sp in BLIP_SPRITES" :key="sp.id" :value="sp.id">
                    {{ sp.label }} ({{ sp.id }})
                  </option>
                </select>
              </label>
              <div class="coord-grid">
                <label class="fld"><span>X</span><input v-model.number="selectedFeature.x" type="number" step="0.1" /></label>
                <label class="fld"><span>Y</span><input v-model.number="selectedFeature.y" type="number" step="0.1" /></label>
                <label class="fld"><span>Z</span><input v-model.number="selectedFeature.z" type="number" step="0.1" /></label>
                <label class="fld"><span>Heading</span><input v-model.number="selectedFeature.heading" type="number" step="1" /></label>
              </div>
            </template>

            <!-- CircleZone Inspector -->
            <template v-else-if="selectedFeature.kind === 'circle'">
              <label class="fld">
                <span>CircleZone Name</span>
                <input v-model="selectedFeature.name" class="mono" />
              </label>
              <label class="fld">
                <span>Radius ({{ selectedFeature.radius }}m — or drag ↔ handle on map)</span>
                <input v-model.number="selectedFeature.radius" type="range" min="5" max="350" step="5" />
              </label>
              <div class="coord-grid">
                <label class="fld"><span>X</span><input v-model.number="selectedFeature.x" type="number" step="0.1" /></label>
                <label class="fld"><span>Y</span><input v-model.number="selectedFeature.y" type="number" step="0.1" /></label>
                <label class="fld"><span>Z</span><input v-model.number="selectedFeature.z" type="number" step="0.1" /></label>
              </div>
              <label class="chk-row">
                <input v-model="selectedFeature.debugPoly" type="checkbox" />
                <span>Show <code>debugPoly</code> wireframe</span>
              </label>
            </template>

            <!-- BoxZone Inspector -->
            <template v-else-if="selectedFeature.kind === 'box'">
              <label class="fld">
                <span>BoxZone Name</span>
                <input v-model="selectedFeature.name" class="mono" />
              </label>
              <div class="coord-grid">
                <label class="fld"><span>Width (m)</span><input v-model.number="selectedFeature.width" type="number" min="2" step="1" /></label>
                <label class="fld"><span>Length (m)</span><input v-model.number="selectedFeature.length" type="number" min="2" step="1" /></label>
                <label class="fld"><span>minZ</span><input v-model.number="selectedFeature.minZ" type="number" step="1" /></label>
                <label class="fld"><span>maxZ</span><input v-model.number="selectedFeature.maxZ" type="number" step="1" /></label>
              </div>
              <label class="fld">
                <span>Heading Rotation ({{ selectedFeature.heading }}°)</span>
                <input v-model.number="selectedFeature.heading" type="range" min="0" max="360" step="1" />
              </label>
              <label class="chk-row">
                <input v-model="selectedFeature.debugPoly" type="checkbox" />
                <span>Show <code>debugPoly</code> wireframe</span>
              </label>
            </template>

            <!-- PolyZone Inspector + Editable Vertex Coords & Area Metrics -->
            <template v-else>
              <label class="fld">
                <span>PolyZone Name</span>
                <input v-model="selectedFeature.name" class="mono" />
              </label>

              <div v-if="selectedPolyMetrics" class="metric-strip mono">
                <span>{{ selectedPolyMetrics.area.toLocaleString() }} m²</span>
                <span>·</span>
                <span>{{ selectedPolyMetrics.perimeter }}m perim</span>
                <span>·</span>
                <span>{{ selectedFeature.points.length }} pts</span>
              </div>

              <div class="coord-grid">
                <label class="fld"><span>minZ</span><input v-model.number="selectedFeature.minZ" type="number" step="1" /></label>
                <label class="fld"><span>maxZ</span><input v-model.number="selectedFeature.maxZ" type="number" step="1" /></label>
              </div>
              <label class="chk-row">
                <input v-model="selectedFeature.debugPoly" type="checkbox" />
                <span>Enable in-game <code>debugPoly</code></span>
              </label>

              <div class="vtx-head">
                <span>Vertices (Drag on map or edit X/Y)</span>
                <button class="mini-vtx-btn" @click="addPolyVertex"><Plus :size="12" /> Add</button>
              </div>
              <div class="vtx-list">
                <div v-for="(pt, pi) in selectedFeature.points" :key="pi" class="vtx-row">
                  <span class="vtx-idx mono">#{{ pi + 1 }}</span>
                  <input v-model.number="pt.x" type="number" step="0.5" class="vtx-num mono" />
                  <input v-model.number="pt.y" type="number" step="0.5" class="vtx-num mono" />
                  <button
                    v-if="selectedFeature.points.length > 3"
                    class="del-btn"
                    title="Delete vertex"
                    @click="removePolyVertex(pi)"
                  >
                    <Trash2 :size="12" />
                  </button>
                </div>
              </div>
            </template>

            <div class="insp-foot-actions">
              <button class="btn-primary full" @click="emit('insert-code', formatSingleFeatureForCode(selectedFeature, mapStudioState.codeFormat) + '\n')">
                <CornerDownLeft :size="13" /> Insert Selected in Editor
              </button>
            </div>
          </div>
        </aside>
      </div>

      <!-- Full-Width Slide-Up Live Lua Drawer (Zero Cramped Narrow Wrapping!) -->
      <section v-if="codeDrawerOpen" class="code-drawer">
        <div class="cd-head">
          <div class="fmt-seg">
            <button :class="{ active: mapStudioState.codeFormat === 'polyzone' }" @click="mapStudioState.codeFormat = 'polyzone'">PolyZone</button>
            <button :class="{ active: mapStudioState.codeFormat === 'ox_lib' }" @click="mapStudioState.codeFormat = 'ox_lib'">ox_lib Zones</button>
            <button :class="{ active: mapStudioState.codeFormat === 'native' }" @click="mapStudioState.codeFormat = 'native'">Native Blips</button>
            <button :class="{ active: mapStudioState.codeFormat === 'bcc' }" @click="mapStudioState.codeFormat = 'bcc'">BCC-Utils</button>
            <button :class="{ active: mapStudioState.codeFormat === 'config' }" @click="mapStudioState.codeFormat = 'config'">Config Table</button>
          </div>
          <div class="cd-actions">
            <button class="tool-btn" @click="copyLua">
              <Check v-if="copied" :size="13" class="ok" />
              <Copy v-else :size="13" />
              {{ copied ? 'Copied' : 'Copy All' }}
            </button>
            <button class="btn-primary" @click="emit('insert-code', generatedLua)">
              <CornerDownLeft :size="13" /> Insert All in Editor
            </button>
            <button class="del-btn" title="Close Code Drawer" @click="codeDrawerOpen = false">
              <X :size="15" />
            </button>
          </div>
        </div>
        <pre class="cd-pre mono">{{ generatedLua }}</pre>
      </section>
    </div>
  </div>
</template>

<style scoped>
.map-workbench {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--code);
}
.mono { font-family: var(--mono); }
.muted { color: var(--muted); }
.acc { color: var(--acc); }
.ok { color: var(--ok); }

.map-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  padding: 6px 12px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
  flex-shrink: 0;
}
.bar-left,
.bar-right { display: flex; align-items: center; gap: 7px; flex-wrap: wrap; }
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
  padding: 5px 9px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}
.seg button.active { background: var(--acc-soft); color: var(--acc); font-weight: 600; }

.tool-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 9px;
  border-radius: 7px;
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text);
  font-size: 11.5px;
  cursor: pointer;
}
.tool-btn:hover:not(:disabled) { border-color: var(--acc-border); }
.tool-btn:disabled { opacity: 0.35; cursor: not-allowed; }
.tool-btn.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); }

.map-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.map-grid {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 210px minmax(0, 1fr) 285px;
  overflow: hidden;
}
.map-rail,
.map-insp {
  display: flex;
  flex-direction: column;
  background: var(--bar);
  min-height: 0;
  overflow: hidden;
}
.map-rail { border-right: 1px solid var(--line); }
.map-insp { border-left: 1px solid var(--line); }

.rail-sec {
  padding: 10px;
  border-bottom: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.landmarks-sec { flex: 1; min-height: 0; border-bottom: none; }
.sec-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-size: 10.5px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--muted);
}

.marker-list { display: flex; flex-direction: column; gap: 4px; max-height: 220px; overflow-y: auto; }
.marker-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 8px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
  cursor: pointer;
}
.marker-row.active { border-color: var(--acc-border); background: var(--surface); }
.pin-dot { width: 9px; height: 9px; border-radius: 50%; flex-shrink: 0; }
.m-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.m-meta strong { font-size: 11.5px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.m-meta span { font-size: 10px; }
.del-btn { border: none; background: transparent; color: var(--muted); cursor: pointer; padding: 3px; }
.del-btn:hover { color: var(--err); }

.rail-search {
  width: 100%;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 11.5px;
  outline: none;
}
.lm-list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 3px; }
.lm-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 7px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--text2);
  font-size: 11.5px;
  cursor: pointer;
  text-align: left;
}
.lm-row:hover { background: var(--subtle); color: var(--text); }
.lm-reg { margin-left: auto; font-size: 10px; color: var(--faint); }

/* Real Leaflet Stage */
.map-stage { position: relative; overflow: hidden; background: #141210; }
.leaflet-host { width: 100%; height: 100%; background: #141210; }
.map-stage.tool-blip .leaflet-host,
.map-stage.tool-polyzone .leaflet-host,
.map-stage.tool-box .leaflet-host,
.map-stage.tool-circle .leaflet-host { cursor: crosshair; }

.coord-float {
  position: absolute;
  bottom: 12px;
  left: 12px;
  z-index: 600;
  padding: 5px 11px;
  border-radius: 8px;
  background: rgba(18, 17, 16, 0.92);
  border: 1px solid var(--line2);
  color: var(--acc);
  font-size: 11.5px;
  box-shadow: var(--shadow-sm);
  pointer-events: none;
  white-space: nowrap;
}
.edit-tip {
  position: absolute;
  bottom: 12px;
  right: 12px;
  left: 300px;
  margin-left: auto;
  width: max-content;
  max-width: calc(100% - 312px);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  z-index: 600;
  padding: 5px 11px;
  border-radius: 8px;
  background: rgba(18, 17, 16, 0.9);
  border: 1px solid var(--line);
  color: var(--muted);
  font-size: 11px;
  pointer-events: none;
}
.draw-banner {
  position: absolute;
  top: 12px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 650;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  border-radius: 999px;
  background: rgba(24, 22, 20, 0.96);
  border: 1px solid var(--acc-border);
  box-shadow: var(--shadow);
  font-size: 12px;
  color: var(--text);
  white-space: nowrap;
}
.banner-ok {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 10px;
  border-radius: 999px;
  border: none;
  background: var(--ok);
  color: #102014;
  font-size: 11.5px;
  font-weight: 700;
  cursor: pointer;
}
.banner-ok:disabled { opacity: 0.4; cursor: not-allowed; }
.banner-cancel {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 4px 9px;
  border-radius: 999px;
  border: 1px solid var(--line2);
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  cursor: pointer;
}

/* Right Inspector */
.insp-empty { padding: 18px 14px; color: var(--muted); font-size: 12px; line-height: 1.5; }
.insp-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 12px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.code-link-card {
  padding: 9px 10px;
  border-radius: 9px;
  background: var(--ok-bg);
  border: 1px solid var(--ok-line);
  display: flex;
  flex-direction: column;
  gap: 7px;
}
.clc-top { display: flex; align-items: center; justify-content: space-between; gap: 6px; font-size: 11.5px; }
.mini-link-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 5px;
  border: 1px solid var(--ok-line);
  background: var(--code);
  color: var(--ok);
  font-size: 10.5px;
  cursor: pointer;
}
.btn-ok {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 6px 10px;
  border-radius: 7px;
  border: none;
  background: var(--ok);
  color: #0d1f12;
  font-size: 11.5px;
  font-weight: 700;
  cursor: pointer;
}

.metric-strip {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  padding: 5px 8px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--ok);
  font-size: 11px;
}
.color-dot { width: 24px; height: 22px; border: none; background: transparent; cursor: pointer; }
.fld { display: flex; flex-direction: column; gap: 3px; font-size: 11px; color: var(--muted); }
.fld input,
.fld select {
  width: 100%;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 11.5px;
  outline: none;
}
.coord-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
.chk-row { display: flex; align-items: center; gap: 6px; font-size: 11.5px; color: var(--text2); cursor: pointer; }
.chk-row code { font-family: var(--mono); color: var(--acc); }

.vtx-head { display: flex; align-items: center; justify-content: space-between; font-size: 11px; color: var(--muted); margin-top: 2px; }
.mini-vtx-btn {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 3px 8px;
  border-radius: 5px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 10.5px;
  font-weight: 600;
  cursor: pointer;
}
.vtx-list { display: flex; flex-direction: column; gap: 4px; max-height: 170px; overflow-y: auto; }
.vtx-row {
  display: grid;
  grid-template-columns: 24px 1fr 1fr 22px;
  align-items: center;
  gap: 4px;
}
.vtx-idx { color: var(--acc); font-size: 10.5px; font-weight: 700; }
.vtx-num {
  width: 100%;
  min-width: 0;
  padding: 4px 5px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 11px;
  outline: none;
}

.insp-foot-actions { margin-top: auto; padding-top: 8px; border-top: 1px solid var(--line); }
.btn-primary {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 7px 11px;
  border-radius: 7px;
  border: none;
  background: var(--acc);
  color: var(--on-acc);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.full { width: 100%; }

/* Full-Width Slide-Up Live Code Drawer */
.code-drawer {
  height: 230px;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  background: var(--bar);
  border-top: 1px solid var(--acc-border);
}
.cd-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 6px 12px;
  border-bottom: 1px solid var(--line);
}
.cd-actions { display: flex; align-items: center; gap: 6px; }
.fmt-seg { display: flex; gap: 2px; background: var(--subtle); padding: 2px; border-radius: 6px; border: 1px solid var(--line); }
.fmt-seg button {
  border: none;
  background: transparent;
  color: var(--muted);
  padding: 4px 9px;
  border-radius: 5px;
  font-size: 11px;
  cursor: pointer;
}
.fmt-seg button.active { background: var(--acc-soft); color: var(--acc); font-weight: 600; }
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

/* Leaflet Custom Markers & 60fps Interactive Handles */
:deep(.scout-map-pin-wrap),
:deep(.scout-vertex-wrap),
:deep(.scout-mid-wrap),
:deep(.scout-move-wrap),
:deep(.scout-rad-wrap) {
  background: transparent;
  border: none;
}
:deep(.scout-pin) { display: inline-flex; align-items: center; gap: 5px; }
:deep(.scout-pin .dot) {
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: var(--pin, #e76b6b);
  border: 2px solid #121110;
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.75);
  flex-shrink: 0;
}
:deep(.scout-pin.sel .dot) { box-shadow: 0 0 0 3px #ffffff, 0 2px 10px rgba(0, 0, 0, 0.85); }
:deep(.scout-pin .lbl) {
  padding: 2px 7px;
  border-radius: 5px;
  background: rgba(18, 17, 16, 0.9);
  border: 1px solid rgba(255, 255, 255, 0.18);
  color: #ffffff;
  font-family: var(--sans);
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
}
:deep(.scout-vertex) {
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: #ffffff;
  border: 2.5px solid #e76b6b;
  color: #121110;
  font-family: var(--mono);
  font-size: 10px;
  font-weight: 800;
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.75);
  cursor: grab;
}
:deep(.scout-vertex:hover) { transform: scale(1.16); background: #e76b6b; color: #ffffff; }
:deep(.scout-mid) {
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: rgba(18, 17, 16, 0.86);
  border: 1.5px solid #6fb98a;
  color: #9fd8ae;
  font-size: 12px;
  font-weight: 800;
  line-height: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: copy;
}
:deep(.scout-mid:hover) { transform: scale(1.22); background: #6fb98a; color: #0e1e12; }
:deep(.scout-move) {
  width: 24px;
  height: 24px;
  border-radius: 50%;
  background: rgba(18, 17, 16, 0.9);
  border: 2px solid #e0a44a;
  color: #f0bc68;
  font-size: 13px;
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.8);
  cursor: move;
}
:deep(.scout-rad) {
  width: 22px;
  height: 22px;
  border-radius: 50%;
  background: #e0a44a;
  border: 2px solid #121110;
  color: #121110;
  font-size: 12px;
  font-weight: 800;
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: ew-resize;
}
</style>
