<script setup lang="ts">
import MapActions from './MapActions.vue'
import {snap} from '@/core/studio/places'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import L from 'leaflet';
import { CoordinateGrid } from './offlineGrid';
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
  WifiOff,
} from 'lucide-vue-next';
import {
  BLIP_SPRITES,
  blipSpriteName,
  computePolyMetrics,
  escapeLuaString,
  estimateRdr3Z,
  formatSingleFeatureForCode,
  getBoxCorners,
  luaIdentifier,
  luaTableKey,
  MAP_LAYERS,
  mapFeatures,
  mapLayerInfo,
  mapLayerOf,
  pointRole,
  type MapLayer,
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
  canEditMapField,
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

/** A real number for generated Lua. An emptied input or a non-number becomes 0. */
function safeNum(v: unknown): number {
  const n = Number(v);
  return Number.isFinite(n) ? n : 0;
}

/** JS-driven map moves honour the system setting and the app's Animations: Off setting. */
function motionAllowed(): boolean {
  if (document.documentElement.dataset.motion === 'off') return false;
  return !(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false);
}

const FEATURE_KIND_LABEL: Record<MapFeature['kind'], string> = {
  blip: 'Blip',
  polyzone: 'Shape',
  box: 'Box',
  circle: 'Circle',
};

function featureTitle(f: MapFeature): string {
  return f.kind === 'blip' ? f.label : f.name;
}

function latLngToGame(latlng: L.LatLng): { x: number; y: number } {
  return {
    x: snap((latlng.lng - RDR2_LNG_OFFSET) / RDR2_SCALE,mapStudioState.snap),
    y: snap((latlng.lat - RDR2_LAT_OFFSET) / RDR2_SCALE,mapStudioState.snap),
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
  grid: { label: 'Offline grid', url: '', maxNativeZoom: 7 },
  black: {
    label: 'Minimal',
    url: 'https://map-tiles.b-cdn.net/assets/rdr3/webp/black/{z}/{x}_{y}.webp',
    maxNativeZoom: 6,
  },
};

const mapHostEl = ref<HTMLElement | null>(null);
const cursorCoords = ref<{x:number;y:number;z:number} | null>(null);
const landmarkSearch = ref('');
const copied = ref(false);
const codeDrawerOpen = ref(false);
const draftPolyPoints = ref<Array<{ x: number; y: number }>>([]);

const selectedFeature = computed(
  () => mapFeatures.value.find((f) => f.id === mapStudioState.selectedId) ?? null
);

// ---------- Filter: which kinds of thing the list and the map show ----------
/** One kind, or everything. Only kinds that are on the map get a chip. */
const groupFilter=ref('')
const groups=computed(()=>[...new Set(mapFeatures.value.map(f=>f.group).filter(Boolean))])
watch(groups,list=>{if(!list.includes(groupFilter.value))groupFilter.value=''})
const activeLayer = ref<MapLayer | 'all'>('all');
const listQuery = ref('');

const layerCounts = computed(() => {
  const counts = new Map<MapLayer, number>();
  for (const f of mapFeatures.value) counts.set(mapLayerOf(f), (counts.get(mapLayerOf(f)) ?? 0) + 1);
  return counts;
});
const presentLayers = computed(() => MAP_LAYERS.filter((l) => (layerCounts.value.get(l.id) ?? 0) > 0));

function isShown(f: MapFeature): boolean {
  return (!groupFilter.value || f.group===groupFilter.value)&&(activeLayer.value === 'all' || mapLayerOf(f) === activeLayer.value);
}

/** Whether an item matches the search box (name or model). Empty search matches everything. */
function matchesQuery(f: MapFeature): boolean {
  const q = listQuery.value.trim().toLowerCase();
  return !q || featureTitle(f).toLowerCase().includes(q) || (f.kind === 'blip' && (f.model ?? '').toLowerCase().includes(q));
}

/** What the list and the map show: the chosen kind, narrowed by the search box. */
const listedFeatures = computed(() => mapFeatures.value.filter((f) => isShown(f) && matchesQuery(f)));

/** Past this many markers, labels show only for the selected one and on hover, so they stay readable. */
const QUIET_LABELS_OVER = 24;
const labelsQuiet = computed(() => listedFeatures.value.length > QUIET_LABELS_OVER);

function chooseLayer(layer: MapLayer | 'all') {
  // Choosing the kind already shown goes back to everything.
  activeLayer.value = activeLayer.value === layer ? 'all' : layer;
}

// A kind that is no longer on the map cannot stay chosen.
watch(presentLayers, (layers) => {
  if (activeLayer.value !== 'all' && !layers.some((l) => l.id === activeLayer.value)) activeLayer.value = 'all';
});

/** "Ped · a_c_horse_arabian_white" for points read from code; plain kind for the rest. */
function featureKindLabel(f: MapFeature): string {
  if (f.kind !== 'blip') return FEATURE_KIND_LABEL[f.kind];
  return mapLayerInfo(pointRole(f)).one;
}

/** What a selected point is in game, in a sentence. Blips need none. */
function pointNote(f: BlipItem): string {
  const from = f.source ? ` in ${f.source.fileName}` : '';
  switch (pointRole(f)) {
    case 'ped':
      return `Your code${from} spawns a ped here. It is not a blip on the in-game map.`;
    case 'prop':
      return `Your code${from} places a prop here. It is not a blip on the in-game map.`;
    case 'vehicle':
      return `Your code${from} spawns a vehicle here. It is not a blip on the in-game map.`;
    case 'location':
      return `Your code${from} uses this position (to teleport, check distance or similar). Nothing appears here on the in-game map.`;
    default:
      return '';
  }
}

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

// The coordinate layer stays visible behind any tiles still loading.
const tilesUnavailable = ref(false);
let tilesLoaded = 0;
let tilesFailed = 0;

function applyTileLayer(theme: TileTheme) {
  if (!map) return;
  if (currentTileLayer) map.removeLayer(currentTileLayer);
  const spec = TILE_LAYERS[theme];
  const mapBoundary = L.latLngBounds(L.latLng(-144, 0), L.latLng(0, 176));
  tilesLoaded = 0;
  tilesFailed = 0;
  tilesUnavailable.value = false;
  currentTileLayer = null;
  if (theme === 'grid') return;
  const layer = L.tileLayer(spec.url, {
    zIndex: 2,
    noWrap: true,
    bounds: mapBoundary,
    minZoom: 2,
    maxZoom: 7,
    maxNativeZoom: spec.maxNativeZoom,
    tileSize: 256,
  });
  layer.on('loading', () => {
    if (layer !== currentTileLayer) return;
    tilesLoaded = 0;
    tilesFailed = 0;
  });
  // Some tiles at the edge of the map do not exist, so one failed batch is not proof of a problem
  // once this map style has shown a tile. After that, only warn when the PC reports being offline.
  let everLoaded = false;
  layer.on('tileload', () => {
    if (layer !== currentTileLayer) return;
    tilesLoaded++;
    everLoaded = true;
    tilesUnavailable.value = false;
  });
  layer.on('tileerror', () => {
    if (layer !== currentTileLayer) return;
    tilesFailed++;
  });
  layer.on('load', () => {
    if (layer !== currentTileLayer) return;
    const batchFailed = tilesFailed > 0 && tilesLoaded === 0;
    tilesUnavailable.value = batchFailed && (!everLoaded || navigator.onLine === false);
  });
  currentTileLayer = layer;
  layer.addTo(map);
}

function retryTiles() {
  tilesUnavailable.value = false;
  currentTileLayer?.redraw();
}

function onBackOnline() {
  if (tilesUnavailable.value) retryTiles();
}

// ---------- Map marker elements ----------
// SECURITY: Leaflet assigns a string `html` option (and a string tooltip) to innerHTML. Names and
// labels on the map are read from third-party Lua files, so they are untrusted. Every marker and
// tooltip below is built as DOM nodes and filled with textContent / the `title` property, which
// never parse markup. Do not pass a string containing a name to divIcon or bindTooltip.
const HEX_COLOR = /^#[0-9a-fA-F]{3,8}$/;

function safeColor(color: unknown, fallback = '#e76b6b'): string {
  return typeof color === 'string' && HEX_COLOR.test(color) ? color : fallback;
}

const SVG_NS = 'http://www.w3.org/2000/svg';
const ICON_MOVE = ['M12 2v20', 'm15 19-3 3-3-3', 'm19 9 3 3-3 3', 'M2 12h20', 'm5 9-3 3 3 3', 'm9 5 3-3 3 3'];
const ICON_RESIZE = ['m18 8 4 4-4 4', 'M2 12h20', 'm6 8-4 4 4 4'];
const ICON_PLUS = ['M5 12h14', 'M12 5v14'];

/** A small line icon made from fixed path data. */
function svgIcon(paths: string[], size: number): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', String(size));
  svg.setAttribute('height', String(size));
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '2.5');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');
  for (const d of paths) {
    const path = document.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', d);
    svg.appendChild(path);
  }
  return svg;
}

function handleEl(className: string, title: string, child?: Node | string): HTMLDivElement {
  const el = document.createElement('div');
  el.className = className;
  el.title = title;
  if (typeof child === 'string') el.textContent = child;
  else if (child) el.appendChild(child);
  return el;
}

/** Tooltip content as an element, so Leaflet appends it instead of parsing it. */
function tooltipEl(text: string): HTMLElement {
  const span = document.createElement('span');
  span.textContent = text;
  return span;
}

const REDLOOKUP_BLIP_IMG_BASE =
  'https://raw.githubusercontent.com/BryceCanyonCounty/rdr3-nativedb-data/master/blips/images';

function safeBlipImageUrl(sprite?: string): string | null {
  if (!sprite || !/^[a-z0-9_]+$/i.test(sprite)) return null;
  return `${REDLOOKUP_BLIP_IMG_BASE}/${sprite.toLowerCase()}.png`;
}

function makePinIcon(color: string, label: string, selected: boolean, sprite?: string, layer: MapLayer = 'blip') {
  const pin = document.createElement('div');
  // The layer gives peds, props, vehicles and plain locations their own marker shape.
  pin.className = `scout-pin layer-${layer}${selected ? ' sel' : ''}`;
  pin.style.setProperty('--pin', safeColor(color));

  const imgUrl = safeBlipImageUrl(sprite);
  if (imgUrl) {
    const badge = document.createElement('span');
    badge.className = 'blip-badge';
    const img = document.createElement('img');
    img.className = 'blip-img';
    img.src = imgUrl;
    img.alt = sprite || '';
    img.draggable = false;
    img.onerror = () => {
      badge.remove();
      const dot = document.createElement('span');
      dot.className = 'dot';
      pin.prepend(dot);
    };
    badge.appendChild(img);
    pin.appendChild(badge);
  } else {
    const dot = document.createElement('span');
    dot.className = 'dot';
    pin.appendChild(dot);
  }

  const lbl = document.createElement('span');
  lbl.className = 'lbl';
  lbl.textContent = label;
  pin.appendChild(lbl);
  // Read out even when a crowded map hides the visible label.
  pin.setAttribute('aria-label', label);
  return L.divIcon({
    className: 'scout-map-pin-wrap',
    html: pin,
    iconSize: [26, 26],
    iconAnchor: [13, 13],
  });
}

function makeVertexIcon(index: number) {
  const n = index + 1;
  return L.divIcon({
    className: 'scout-vertex-wrap',
    html: handleEl('scout-vertex', `Point ${n}. Drag to move it. Right-click to remove it.`, String(n)),
    iconSize: [26, 26],
    iconAnchor: [13, 13],
  });
}

function makeMidpointIcon() {
  return L.divIcon({
    className: 'scout-mid-wrap',
    html: handleEl('scout-mid', 'Click or drag to add a point here', svgIcon(ICON_PLUS, 10)),
    iconSize: [26, 26],
    iconAnchor: [13, 13],
  });
}

function makeMoveCenterIcon(label: string) {
  return L.divIcon({
    className: 'scout-move-wrap',
    html: handleEl('scout-move', `Drag to move ${label}`, svgIcon(ICON_MOVE, 14)),
    iconSize: [24, 24],
    iconAnchor: [12, 12],
  });
}

function makeRadiusHandleIcon(radius: number) {
  return L.divIcon({
    className: 'scout-rad-wrap',
    html: handleEl('scout-rad', `Drag to change the radius (${fmtNum(radius)} m)`, svgIcon(ICON_RESIZE, 13)),
    iconSize: [26, 26],
    iconAnchor: [13, 13],
  });
}

function renderOverlays() {
  if (!map || !overlayGroup || isDraggingOnMap) return;
  overlayGroup.clearLayers();

  for (const feat of mapFeatures.value) {
    if (!isShown(feat) || !matchesQuery(feat)) continue;
    const isSel = feat.id === mapStudioState.selectedId;
    const movable=canEditMapField(feat,'x')&&canEditMapField(feat,'y')

    // 1. BLIP MARKER (60fps Draggable with real RedLookup RDR3 blip sprite!)
    if (feat.kind === 'blip') {
      const marker = L.marker(gameToLatLng(feat.x, feat.y), {
        draggable: movable,
        icon: makePinIcon(feat.color, feat.label, isSel, feat.sprite, pointRole(feat)),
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
        if(!feat.source && feat.elevation!=='manual'&&feat.elevation!=='live') feat.z = estimateRdr3Z(g.x, g.y);
        isDraggingOnMap = false;
        renderOverlays();
      });
      marker.addTo(overlayGroup);
      if(isSel&&feat.radius&&Number.isFinite(feat.radius)){
        const outline=L.circle(gameToLatLng(feat.x,feat.y),{radius:feat.radius*RDR2_SCALE,color:feat.color,weight:2,fillOpacity:.15}).addTo(overlayGroup)
        if(canEditMapField(feat,'radius')){
          const handle=L.marker(gameToLatLng(feat.x+feat.radius,feat.y),{draggable:true,icon:makeRadiusHandleIcon(feat.radius)})
          handle.on('dragstart',()=>{snapshotMapHistory();isDraggingOnMap=true})
          handle.on('drag',()=>{
            const {x,y}=latLngToGame(handle.getLatLng())
            feat.radius=Math.max(.1,Math.min(500,Math.round(Math.hypot(x-feat.x,y-feat.y)*10)/10))
            outline.setRadius(feat.radius*RDR2_SCALE)
          })
          handle.on('dragend',()=>{isDraggingOnMap=false;renderOverlays()})
          handle.addTo(overlayGroup)
        }
      }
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
        draggable: movable,
        icon: makePinIcon(feat.color, `${feat.name} (${fmtNum(feat.radius)} m)`, isSel),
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
        if(!feat.source) feat.z = estimateRdr3Z(g.x, g.y);
        isDraggingOnMap = false;
        renderOverlays();
      });
      centerHandle.addTo(overlayGroup);

      // Outer edge radius handle (when selected!)
      if (isSel && canEditMapField(feat,'radius')) {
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
      poly.bindTooltip(
        tooltipEl(`${feat.name} (${fmtNum(feat.width)} × ${fmtNum(feat.length)} m, turned ${fmtNum(feat.heading)}°)`),
        { sticky: true }
      );
      poly.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      poly.addTo(overlayGroup);

      const moveHandle = L.marker(gameToLatLng(feat.x, feat.y), {
        draggable: movable,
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
        if(!feat.source) feat.z = estimateRdr3Z(feat.x, feat.y);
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
      poly.bindTooltip(tooltipEl(`${feat.name} (${feat.points.length} points)`), { sticky: true });
      poly.on('click', (ev) => {
        L.DomEvent.stopPropagation(ev);
        mapStudioState.selectedId = feat.id;
      });
      poly.addTo(overlayGroup);

      if (isSel) {
        // A. Whole-polygon move handle at the centroid
        const cx = feat.points.reduce((acc, p) => acc + p.x, 0) / feat.points.length;
        const cy = feat.points.reduce((acc, p) => acc + p.y, 0) / feat.points.length;
        const centroidMarker = L.marker(gameToLatLng(cx, cy), {
          draggable: movable,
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
          if(feat.source)return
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
            draggable: canEditMapField(feat,'points.'+idx+'.x')&&canEditMapField(feat,'points.'+idx+'.y'),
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
            if(feat.source)return
            L.DomEvent.stopPropagation(ev);
            if (feat.points.length <= 3) {
              emit('toast', 'A shape needs at least 3 points.');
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
    emit('toast', 'Click at least 3 points on the map to make a shape.');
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
  emit('toast', 'Zone created. Drag the points to adjust it.');
}

function cancelDraftPoly() {
  draftPolyPoints.value = [];
  mapStudioState.activeTool = 'select';
}

/** Move the map to a spot: a short glide normally, an instant jump when motion is turned down. */
function moveMapTo(target: L.LatLngExpression, zoom: number, duration: number) {
  if (!map) return;
  if (motionAllowed()) map.flyTo(target, zoom, { duration });
  else map.setView(target, zoom, { animate: false });
}

function flyToLandmark(lm: Landmark) {
  moveMapTo(gameToLatLng(lm.x, lm.y), 5, 0.6);
}

function flyToFeature(f: MapFeature) {
  mapStudioState.selectedId = f.id;
  if (!map) return;
  const animate = motionAllowed();
  if (f.kind === 'polyzone' && f.points.length >= 3) {
    const bounds = L.latLngBounds(f.points.map((p) => gameToLatLng(p.x, p.y)));
    map.fitBounds(bounds.pad(0.5), { maxZoom: 6, animate });
  } else if (f.kind === 'box') {
    const bounds = L.latLngBounds(getBoxCorners(f).map((p) => gameToLatLng(p.x, p.y)));
    map.fitBounds(bounds.pad(0.6), { maxZoom: 6, animate });
  } else if (f.kind === 'blip' || f.kind === 'circle') {
    moveMapTo(gameToLatLng(f.x, f.y), 5, 0.5);
  }
}

function removeFeature(id: string) {
  if(mapFeatures.value.find(f=>f.id===id)?.source){emit('toast','Remove imported locations in their source file.');return}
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
    emit('toast', 'Open a Lua file that has coordinates or zones first.');
    return;
  }
  const parsed = parseSpatialFeaturesFromLua(src, fPath, fName);
  if (parsed.length === 0) {
    emit('toast', `No coordinates or zones found in ${fName}.`);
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
  emit(
    'toast',
    parsed.length === 1
      ? `Found 1 place in ${fName}. Move it on the map, then press Update in ${fName}.`
      : `Found ${parsed.length} places in ${fName}. Move them on the map, then press Update in ${fName}.`
  );
}

function applySelectedBackToCode() {
  const f = selectedFeature.value;
  if (!f) return;
  // Replacing the snippet this came from: keep the variable the user's own code assigned it to.
  const replacement = formatSingleFeatureForCode(f, mapStudioState.codeFormat, {
    keepSourcePrefix: Boolean(f.source),
  });
  if (f.source) {
    emit('patch-code-feature', {
      filePath: f.source.filePath,
      rawSnippet: f.source.rawSnippet,
      replacement,
      line: f.source.startLine,
    });
  } else {
    emit('insert-code', replacement + '\n');
  }
}

/** Blip sprite names are plain identifiers. Anything else is dropped before it reaches Lua. */
function spriteName(sprite: unknown): string {
  return blipSpriteName(sprite);
}

// ---------- Full RedM Lua Code Generator ----------
// Every name, label and number below goes through escapeLuaString / luaIdentifier / fmtNum, so
// text from a file or the inspector cannot end a string or add code.
const generatedLua = computed(() => {
  // Only real blips: peds, props and plain positions read from code are not blips.
  const blips = mapFeatures.value.filter((f): f is BlipItem => f.kind === 'blip' && pointRole(f) === 'blip');
  const circles = mapFeatures.value.filter((f): f is CircleZoneItem => f.kind === 'circle');
  const boxes = mapFeatures.value.filter((f): f is BoxZoneItem => f.kind === 'box');
  const polys = mapFeatures.value.filter((f): f is PolyZoneItem => f.kind === 'polyzone');

  if (mapStudioState.codeFormat === 'polyzone') {
    const blocks: string[] = [
      `-- Auto-generated by Scout IDE RDR3 Map & PolyZone Studio`,
      ``,
    ];
    for (const pz of polys) {
      // Same variable name formatSingleFeatureForCode gives the zone; the name is escaped for the string.
      const zoneVar = luaIdentifier(pz.name);
      const zoneText = escapeLuaString(pz.name);
      blocks.push(
        formatSingleFeatureForCode(pz, 'polyzone'),
        `${zoneVar}:onPlayerInOut(function(isPointInside)`,
        `    print(isPointInside and '[PolyZone] Entered ${zoneText}' or '[PolyZone] Exited ${zoneText}')`,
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
          `    table.insert(activeBlips, BccUtils.Blips:SetBlip('${escapeLuaString(b.label)}', '${spriteName(b.sprite)}', 0.2, ${fmtNum(b.x, 2)}, ${fmtNum(b.y, 2)}, ${fmtNum(b.z, 2)}))`
      )
      .join('\n');
    return `local BccUtils = exports['bcc-utils'].initiate()\nlocal activeBlips = {}\n\nCreateThread(function()\n${rows || '    -- Place a Blip on the map'}\nend)\n\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    for _, b in ipairs(activeBlips) do b:Remove() end\nend)\n`;
  }

  if (mapStudioState.codeFormat === 'config') {
    const bRows = blips
      .map((b) => `    { label = '${escapeLuaString(b.label)}', sprite = '${spriteName(b.sprite)}', coords = vector4(${fmtNum(b.x, 2)}, ${fmtNum(b.y, 2)}, ${fmtNum(b.z, 2)}, ${safeNum(b.heading)}) },`)
      .join('\n');
    const zRows = polys
      .map((p) => `    ${luaTableKey(p.name)} = { minZ = ${safeNum(p.minZ)}, maxZ = ${safeNum(p.maxZ)}, points = { ${p.points.map((pt) => `vector2(${fmtNum(pt.x, 1)}, ${fmtNum(pt.y, 1)})`).join(', ')} } },`)
      .join('\n');
    return `Config.Blips = {\n${bRows}\n}\n\nConfig.Zones = {\n${zRows}\n}\n`;
  }

  const rows = blips
    .map(
      (b) => `    do\n        local blip = BlipAddForCoords(1664425300, ${fmtNum(b.x, 2)}, ${fmtNum(b.y, 2)}, ${fmtNum(b.z, 2)})\n        SetBlipSprite(blip, \`${spriteName(b.sprite)}\`, true)\n        Citizen.InvokeNative(0x9CB1A1623062F402, blip, '${escapeLuaString(b.label)}')\n        activeBlips[#activeBlips + 1] = blip\n    end`
    )
    .join('\n');
  return `local activeBlips = {}\n\nCreateThread(function()\n${rows || '    -- Place a Blip on the map'}\nend)\n\nAddEventHandler('onResourceStop', function(res)\n    if res ~= GetCurrentResourceName() then return end\n    for _, blip in ipairs(activeBlips) do\n        if DoesBlipExist(blip) then RemoveBlip(blip) end\n    end\nend)\n`;
});

async function copyLua() {
  try {
    await navigator.clipboard.writeText(generatedLua.value);
  } catch {
    emit('toast', 'Could not copy the code. Select it in the panel and press Ctrl+C.');
    return;
  }
  copied.value = true;
  emit('toast', 'Code copied.');
  window.setTimeout(() => (copied.value = false), 1400);
}

watch(() => mapStudioState.tileTheme, (t) => applyTileLayer(t));
watch([mapFeatures, () => mapStudioState.selectedId, activeLayer, groupFilter, listQuery], () => renderOverlays(), { deep: true });
watch(draftPolyPoints, () => renderDraftPoly(), { deep: true });
watch(
  () => mapStudioState.focusRequestId,
  () => {
    if (selectedFeature.value) flyToFeature(selectedFeature.value);
  }
);

function onMapKeyDown(ev: KeyboardEvent) {
  const target = ev.target as HTMLElement | null;
  const tag = target?.tagName;
  if (tag && ['INPUT', 'TEXTAREA', 'SELECT'].includes(tag)) return;
  if (target?.isContentEditable) return;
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
  window.addEventListener('online', onBackOnline);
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
  new CoordinateGrid({ tileSize: 256, minZoom: 2, maxZoom: 7, zIndex: 1, noWrap: true }).addTo(map);
  applyTileLayer(mapStudioState.tileTheme);

  overlayGroup = L.layerGroup().addTo(map);
  draftGroup = L.layerGroup().addTo(map);
  renderOverlays();
  if (selectedFeature.value) flyToFeature(selectedFeature.value);

  map.on('mouseout', () => { cursorCoords.value = null });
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
  window.removeEventListener('online', onBackOnline);
  ro?.disconnect();
  map?.remove();
  map = null;
  currentTileLayer = null;
});
</script>

<template>
  <div class="map-workbench">
    <!-- Top GIS Map & PolyZone Studio Bar -->
    <header class="map-bar">
      <div class="bar-left">
        <div class="seg" role="group" aria-label="Map tool">
          <button
            type="button"
            :class="{ active: mapStudioState.activeTool === 'select' }"
            :aria-pressed="mapStudioState.activeTool === 'select'"
            title="Select, move and edit what is on the map"
            @click="mapStudioState.activeTool = 'select'"
          >
            <MousePointer2 :size="14" /> Select
          </button>
          <button
            type="button"
            :class="{ active: mapStudioState.activeTool === 'polyzone' }"
            :aria-pressed="mapStudioState.activeTool === 'polyzone'"
            title="Draw a zone of any shape, point by point"
            @click="mapStudioState.activeTool = 'polyzone'"
          >
            <Pentagon :size="14" /> Shape
          </button>
          <button
            type="button"
            :class="{ active: mapStudioState.activeTool === 'box' }"
            :aria-pressed="mapStudioState.activeTool === 'box'"
            title="Click the map to place a box zone"
            @click="mapStudioState.activeTool = 'box'"
          >
            <Square :size="14" /> Box
          </button>
          <button
            type="button"
            :class="{ active: mapStudioState.activeTool === 'circle' }"
            :aria-pressed="mapStudioState.activeTool === 'circle'"
            title="Click the map to place a circle zone"
            @click="mapStudioState.activeTool = 'circle'"
          >
            <Circle :size="14" /> Circle
          </button>
          <button
            type="button"
            :class="{ active: mapStudioState.activeTool === 'blip' }"
            :aria-pressed="mapStudioState.activeTool === 'blip'"
            title="Click the map to place a blip (a map marker)"
            @click="mapStudioState.activeTool = 'blip'"
          >
            <MapPin :size="14" /> Blip
          </button>
        </div>

        <div class="bar-div"></div>

        <button
          type="button"
          class="tool-btn"
          :disabled="mapUndoStack.length === 0"
          title="Undo (Ctrl+Z)"
          aria-label="Undo"
          @click="undoMapEdit"
        >
          <Undo2 :size="14" />
        </button>
        <button
          type="button"
          class="tool-btn"
          :disabled="mapRedoStack.length === 0"
          title="Redo (Ctrl+Y)"
          aria-label="Redo"
          @click="redoMapEdit"
        >
          <Redo2 :size="14" />
        </button>
      </div>

      <div class="bar-right">
        <div class="seg" role="group" aria-label="Map style">
          <button
            v-for="(spec, key) in TILE_LAYERS"
            :key="key"
            type="button"
            :class="{ active: mapStudioState.tileTheme === key }"
            :aria-pressed="mapStudioState.tileTheme === key"
            @click="mapStudioState.tileTheme = key as TileTheme"
          >
            {{ spec.label }}
          </button>
        </div>

        <button
          type="button"
          class="tool-btn"
          title="Put every coordinate and zone from the Lua file you have open on the map, linked to its line"
          @click="importFromActiveLua"
        >
          <FileSearch :size="14" /> Import from Open File
        </button>
        <button
          v-if="!embedded"
          type="button"
          class="tool-btn"
          :class="{ active: codeDrawerOpen }"
          :aria-pressed="codeDrawerOpen"
          title="Show the Lua code for everything on the map"
          @click="codeDrawerOpen = !codeDrawerOpen"
        >
          <Code2 :size="14" /> Show Code
        </button>
      </div>
    </header>

    <div class="map-body">
      <div class="map-grid">
        <!-- Left Rail: Layers + Quick Town Jump -->
        <aside class="map-rail">
          <div class="rail-sec">
            <div class="sec-head"><span class="sec-title"><Layers :size="13" /> On the map ({{ listedFeatures.length === mapFeatures.length ? mapFeatures.length : `${listedFeatures.length} of ${mapFeatures.length}` }})</span></div>
            <p v-if="mapFeatures.length === 0" class="rail-empty">
              Nothing on the map yet. Pick a tool above, then click the map.
            </p>
            <template v-else>
              <!-- One chip per kind that is on the map; choose one to show only that kind. -->
              <label class="fld"><span>Snap to grid</span><select v-model.number="mapStudioState.snap"><option :value="0">Off</option><option v-for="n in [0.25,0.5,1,5,10]" :key="n" :value="n">{{ n }} m</option></select></label>
              <label v-if="groups.length" class="fld"><span>Group</span><select v-model="groupFilter"><option value="">All groups</option><option v-for="g in groups" :key="g">{{ g }}</option></select></label>
              <div v-if="presentLayers.length > 1" class="layer-chips" role="group" aria-label="Show on the map">
                <button
                  type="button"
                  class="layer-chip"
                  :class="{ on: activeLayer === 'all' }"
                  :aria-pressed="activeLayer === 'all'"
                  @click="activeLayer = 'all'"
                >
                  All
                </button>
                <button
                  v-for="l in presentLayers"
                  :key="l.id"
                  type="button"
                  class="layer-chip"
                  :class="{ on: activeLayer === l.id }"
                  :aria-pressed="activeLayer === l.id"
                  :title="activeLayer === l.id ? 'Show everything again' : `Show only ${l.label.toLowerCase()}`"
                  @click="chooseLayer(l.id)"
                >
                  <span class="pin-dot" :class="`layer-${l.id}`" :style="{ '--pin': l.color }"></span>
                  {{ l.label }} <span class="chip-count">{{ layerCounts.get(l.id) }}</span>
                </button>
              </div>
              <input
                v-if="mapFeatures.length > 6 || listQuery"
                v-model="listQuery"
                class="list-search"
                type="search"
                placeholder="Find by name or model…"
                aria-label="Find on the map by name or model"
              />
              <p v-if="listedFeatures.length === 0" class="rail-empty">Nothing matches “{{ listQuery.trim() }}”.</p>
            </template>
            <ul v-if="listedFeatures.length" class="marker-list">
              <li
                v-for="f in listedFeatures"
                :key="f.id"
                class="marker-row"
                :class="{ active: mapStudioState.selectedId === f.id }"
              >
                <button
                  type="button"
                  class="marker-main"
                  :aria-current="mapStudioState.selectedId === f.id ? 'true' : undefined"
                  :title="`Show ${featureTitle(f)} on the map`"
                  @click="flyToFeature(f)"
                >
                  <span class="pin-dot" :class="`layer-${mapLayerOf(f)}`" :style="{ '--pin': safeColor(f.color) }"></span>
                  <span class="m-meta">
                    <strong>{{ featureTitle(f) }}</strong>
                    <span class="mono muted">
                      {{
                        f.kind === 'polyzone'
                          ? `Shape · ${f.points.length} points`
                          : f.kind === 'box'
                            ? `Box · ${fmtNum(f.width)} × ${fmtNum(f.length)} m`
                            : f.kind === 'circle'
                              ? `Circle · ${fmtNum(f.radius)} m`
                              : `${featureKindLabel(f)}${f.model && f.model !== f.label ? ` · ${f.model}` : ''} · ${fmtNum(f.x)}, ${fmtNum(f.y)}`
                      }}
                      <template v-if="f.source"> · line {{ f.source.startLine }}</template>
                    </span>
                  </span>
                </button>
                <button
                  type="button"
                  class="del-btn"
                  title="Remove from the map"
                  :aria-label="`Remove ${featureTitle(f)} from the map`"
                  @click="removeFeature(f.id)"
                >
                  <Trash2 :size="13" />
                </button>
              </li>
            </ul>
          </div>

          <div class="rail-sec landmarks-sec">
            <div class="sec-head">Go to a Town</div>
            <input
              v-model="landmarkSearch"
              class="rail-search"
              aria-label="Search towns"
              placeholder="Valentine, Saint Denis…"
            />
            <div class="lm-list">
              <button
                v-for="lm in filteredLandmarks"
                :key="lm.name"
                type="button"
                class="lm-row"
                @click="flyToLandmark(lm)"
              >
                <Compass :size="13" class="acc" />
                <span>{{ lm.name }}</span>
                <span class="lm-reg">{{ lm.region }}</span>
              </button>
              <p v-if="filteredLandmarks.length === 0" class="rail-empty">
                No towns match. Try fewer letters.
              </p>
            </div>
          </div>
        </aside>

        <!-- Center Real Leaflet RDR2 Map Stage -->
        <div class="map-stage" :class="`tool-${mapStudioState.activeTool}`">
          <div ref="mapHostEl" class="leaflet-host" :class="{ 'labels-quiet': labelsQuiet }"></div>

          <!-- Live Calibrated Coordinate HUD -->
          <div v-if="cursorCoords" class="coord-float mono">
            Pointer · {{ fmtNum(cursorCoords.x, 2) }}, {{ fmtNum(cursorCoords.y, 2) }} · Z ≈ {{ fmtNum(cursorCoords.z, 1) }}
          </div>
          <div v-else-if="selectedFeature && selectedFeature.kind!=='polyzone'" class="coord-float mono">
            Selected · {{ fmtNum(selectedFeature.x, 2) }}, {{ fmtNum(selectedFeature.y, 2) }}<template v-if="selectedFeature.kind==='blip'">, {{ fmtNum(selectedFeature.z, 2) }}</template>
          </div>

          <div v-if="selectedFeature?.kind === 'polyzone'" class="edit-tip">
            Drag a numbered point to reshape · Click a plus to add a point · Drag the middle handle to move the zone · Right-click a point to remove it
          </div>

          <!-- The map picture could not be downloaded (offline, or the map server is down) -->
          <div v-if="tilesUnavailable" class="tile-warning" role="status">
            <WifiOff :size="16" class="tw-icon" />
            <span>
              Tiles unavailable. Showing the coordinate grid.
            </span>
            <button type="button" class="banner-cancel" @click="retryTiles">
              <RefreshCw :size="13" /> Try Again
            </button>
          </div>

          <!-- Floating PolyZone Drawing Banner -->
          <div v-if="mapStudioState.activeTool === 'polyzone'" class="draw-banner">
            <span aria-live="polite">
              Click the map to add points ({{ draftPolyPoints.length }} so far, at least 3)
            </span>
            <button type="button" class="banner-ok" :disabled="draftPolyPoints.length < 3" @click="finishDraftPoly">
              <CheckCircle2 :size="14" /> Finish Zone
            </button>
            <button type="button" class="banner-cancel" @click="cancelDraftPoly">
              <X :size="14" /> Cancel
            </button>
          </div>
        </div>

        <!-- Right Feature Inspector (Compact, High-Utility, 2-Way Code Linked!) -->
        <aside class="map-insp">
          <div v-if="!selectedFeature" class="insp-empty">
            Nothing selected. Click anything on the map or in the list to edit it.
          </div>

          <div v-else class="insp-scroll">
            <!-- 2-Way Code Link Banner (when imported from a Lua file!) -->
            <div v-if="selectedFeature.source" class="code-link-card">
              <div class="clc-top">
                <span class="mono ok">{{ selectedFeature.source.fileName }}, line {{ selectedFeature.source.startLine }}</span>
                <button
                  type="button"
                  class="mini-link-btn"
                  title="Open this line in the editor"
                  @click="emit('jump-to-code', { filePath: selectedFeature.source.filePath, line: selectedFeature.source.startLine })"
                >
                  <ExternalLink :size="12" /> Go to Line
                </button>
              </div>
              <div v-if="embedded" class="sync-auto-hint">
                Linked to {{ selectedFeature.source.fileName }}. Fields without a safe source link are view only. Review changes before saving.
              </div>
              <button
                v-else
                type="button"
                class="btn-ok full"
                title="Write the new position and size directly to this file on disk"
                @click="applySelectedBackToCode"
              >
                <RefreshCw :size="13" /> Review changes
              </button>
            </div>

            <div class="sec-head">
              <span>{{ featureKindLabel(selectedFeature) }}</span>
              <input
                v-model="selectedFeature.color" :disabled="!!selectedFeature.source"
                type="color"
                class="color-dot"
                title="Color on the map"
                aria-label="Color on the map"
              />
            </div>

            <!-- Blip Inspector -->
            <template v-if="selectedFeature.kind === 'blip'">
              <label class="fld">
                <span>Label</span>
                <input v-model="selectedFeature.label" :disabled="!canEditMapField(selectedFeature,'label')" />
              </label>
              <label v-if="selectedFeature.radius !== undefined" class="fld"><span>Interaction distance (m)</span>
                <input v-model.number="selectedFeature.radius" :disabled="!canEditMapField(selectedFeature,'radius')" type="number" min="0.1" step="0.1" />
              </label>
              <p v-if="pointNote(selectedFeature)" class="point-note">{{ pointNote(selectedFeature) }}</p>
              <label v-if="selectedFeature.model&&selectedFeature.source" class="fld">
                <span>Model</span>
                <input :value="selectedFeature.model" class="mono" readonly />
              </label>
              <label v-if="pointRole(selectedFeature) === 'blip'" class="fld">
                <span>Map Icon</span>
                <select :disabled="!canEditMapField(selectedFeature,'sprite')" :value="selectedFeature.sprite" @change="updateBlipSprite(($event.target as HTMLSelectElement).value)">
                  <option v-for="sp in BLIP_SPRITES" :key="sp.id" :value="sp.id">
                    {{ sp.label }} ({{ sp.id }})
                  </option>
                </select>
              </label>
              <div class="coord-grid">
                <label class="fld"><span>X</span><input v-model.number="selectedFeature.x" :disabled="!canEditMapField(selectedFeature,'x')" type="number" step="0.1" /></label>
                <label class="fld"><span>Y</span><input v-model.number="selectedFeature.y" :disabled="!canEditMapField(selectedFeature,'y')" type="number" step="0.1" /></label>
                <label class="fld"><span>Z</span><input v-model.number="selectedFeature.z" @change="selectedFeature.elevation='manual'" :disabled="!canEditMapField(selectedFeature,'z')" type="number" step="0.1" /></label>
                <label class="fld"><span>Heading</span><input v-model.number="selectedFeature.heading" :disabled="!canEditMapField(selectedFeature,'heading')" type="number" step="1" /></label>
              </div>
            </template>

            <!-- CircleZone Inspector -->
            <template v-else-if="selectedFeature.kind === 'circle'">
              <label class="fld">
                <span>Name</span>
                <input v-model="selectedFeature.name" :disabled="!canEditMapField(selectedFeature,'name')" class="mono" />
              </label>
              <label class="fld">
                <span>Radius: {{ fmtNum(selectedFeature.radius) }} m. You can also drag the handle on the circle's edge.</span>
                <input v-model.number="selectedFeature.radius" :disabled="!canEditMapField(selectedFeature,'radius')" type="range" min="5" max="350" step="5" />
              </label>
              <div class="coord-grid">
                <label class="fld"><span>X</span><input v-model.number="selectedFeature.x" :disabled="!canEditMapField(selectedFeature,'x')" type="number" step="0.1" /></label>
                <label class="fld"><span>Y</span><input v-model.number="selectedFeature.y" :disabled="!canEditMapField(selectedFeature,'y')" type="number" step="0.1" /></label>
                <label class="fld"><span>Z</span><input v-model.number="selectedFeature.z" :disabled="!canEditMapField(selectedFeature,'z')" type="number" step="0.1" /></label>
              </div>
              <label class="chk-row">
                <input v-model="selectedFeature.debugPoly" :disabled="!canEditMapField(selectedFeature,'debugPoly')" type="checkbox" />
                <span>Show the zone outline in game (for testing)</span>
              </label>
            </template>

            <!-- BoxZone Inspector -->
            <template v-else-if="selectedFeature.kind === 'box'">
              <label class="fld">
                <span>Name</span>
                <input v-model="selectedFeature.name" :disabled="!canEditMapField(selectedFeature,'name')" class="mono" />
              </label>
              <div class="coord-grid">
                <label class="fld"><span>Width (m)</span><input v-model.number="selectedFeature.width" :disabled="!canEditMapField(selectedFeature,'width')" type="number" min="2" step="1" /></label>
                <label class="fld"><span>Length (m)</span><input v-model.number="selectedFeature.length" :disabled="!canEditMapField(selectedFeature,'length')" type="number" min="2" step="1" /></label>
                <label class="fld"><span>Lowest height</span><input v-model.number="selectedFeature.minZ" :disabled="!canEditMapField(selectedFeature,'minZ')" type="number" step="1" /></label>
                <label class="fld"><span>Highest height</span><input v-model.number="selectedFeature.maxZ" :disabled="!canEditMapField(selectedFeature,'maxZ')" type="number" step="1" /></label>
              </div>
              <label class="fld">
                <span>Rotation: {{ fmtNum(selectedFeature.heading) }}°</span>
                <input v-model.number="selectedFeature.heading" :disabled="!canEditMapField(selectedFeature,'heading')" type="range" min="0" max="360" step="1" />
              </label>
              <label class="chk-row">
                <input v-model="selectedFeature.debugPoly" :disabled="!canEditMapField(selectedFeature,'debugPoly')" type="checkbox" />
                <span>Show the zone outline in game (for testing)</span>
              </label>
            </template>

            <!-- PolyZone Inspector + Editable Vertex Coords & Area Metrics -->
            <template v-else>
              <label class="fld">
                <span>Name</span>
                <input v-model="selectedFeature.name" :disabled="!canEditMapField(selectedFeature,'name')" class="mono" />
              </label>

              <div v-if="selectedPolyMetrics" class="metric-strip mono">
                <span>{{ selectedPolyMetrics.area.toLocaleString() }} m²</span>
                <span aria-hidden="true">·</span>
                <span>{{ selectedPolyMetrics.perimeter }} m around</span>
                <span aria-hidden="true">·</span>
                <span>{{ selectedFeature.points.length }} points</span>
              </div>

              <div class="coord-grid">
                <label class="fld"><span>Lowest height</span><input v-model.number="selectedFeature.minZ" :disabled="!canEditMapField(selectedFeature,'minZ')" type="number" step="1" /></label>
                <label class="fld"><span>Highest height</span><input v-model.number="selectedFeature.maxZ" :disabled="!canEditMapField(selectedFeature,'maxZ')" type="number" step="1" /></label>
              </div>
              <label class="chk-row">
                <input v-model="selectedFeature.debugPoly" :disabled="!canEditMapField(selectedFeature,'debugPoly')" type="checkbox" />
                <span>Show the zone outline in game (for testing)</span>
              </label>

              <div class="vtx-head">
                <span>Points (drag on the map, or edit X and Y)</span>
                <button type="button" class="mini-vtx-btn" title="Add a point" :disabled="!!selectedFeature.source" @click="addPolyVertex">
                  <Plus :size="12" /> Add
                </button>
              </div>
              <div class="vtx-list">
                <div v-for="(pt, pi) in selectedFeature.points" :key="pi" class="vtx-row">
                  <span class="vtx-idx mono">#{{ pi + 1 }}</span>
                  <input v-model.number="pt.x" :disabled="!canEditMapField(selectedFeature,'points.'+pi+'.x')" type="number" step="0.5" class="vtx-num mono" :aria-label="`Point ${pi + 1} X`" />
                  <input v-model.number="pt.y" :disabled="!canEditMapField(selectedFeature,'points.'+pi+'.y')" type="number" step="0.5" class="vtx-num mono" :aria-label="`Point ${pi + 1} Y`" />
                  <button
                    v-if="!selectedFeature.source && selectedFeature.points.length > 3"
                    type="button"
                    class="del-btn"
                    title="Remove this point"
                    :aria-label="`Remove point ${pi + 1}`"
                    @click="removePolyVertex(pi)"
                  >
                    <Trash2 :size="12" />
                  </button>
                </div>
              </div>
            </template>

            <MapActions :key="selectedFeature.id" :id="selectedFeature.id" />
            <div class="insp-foot-actions">
              <button
                type="button"
                class="btn-primary full"
                title="Add the code for this item at the cursor in the editor"
                @click="emit('insert-code', formatSingleFeatureForCode(selectedFeature, mapStudioState.codeFormat) + '\n')"
              >
                <CornerDownLeft :size="13" /> Insert Selected in Editor
              </button>
            </div>
          </div>
        </aside>
      </div>

      <!-- Full-Width Slide-Up Live Lua Drawer (Zero Cramped Narrow Wrapping!) -->
      <section v-if="codeDrawerOpen" class="code-drawer" aria-label="Lua code for the map">
        <div class="cd-head">
          <!-- Library names stay as they are here: this is the code format the user is choosing. -->
          <div class="fmt-seg" role="group" aria-label="Code format">
            <button type="button" :class="{ active: mapStudioState.codeFormat === 'polyzone' }" :aria-pressed="mapStudioState.codeFormat === 'polyzone'" @click="mapStudioState.codeFormat = 'polyzone'">PolyZone</button>
            <button type="button" :class="{ active: mapStudioState.codeFormat === 'ox_lib' }" :aria-pressed="mapStudioState.codeFormat === 'ox_lib'" @click="mapStudioState.codeFormat = 'ox_lib'">ox_lib Zones</button>
            <button type="button" :class="{ active: mapStudioState.codeFormat === 'native' }" :aria-pressed="mapStudioState.codeFormat === 'native'" @click="mapStudioState.codeFormat = 'native'">Native Blips</button>
            <button type="button" :class="{ active: mapStudioState.codeFormat === 'bcc' }" :aria-pressed="mapStudioState.codeFormat === 'bcc'" @click="mapStudioState.codeFormat = 'bcc'">BCC-Utils</button>
            <button type="button" :class="{ active: mapStudioState.codeFormat === 'config' }" :aria-pressed="mapStudioState.codeFormat === 'config'" @click="mapStudioState.codeFormat = 'config'">Config Table</button>
          </div>
          <div class="cd-actions">
            <button type="button" class="tool-btn" @click="copyLua">
              <Check v-if="copied" :size="13" class="ok" />
              <Copy v-else :size="13" />
              {{ copied ? 'Copied' : 'Copy All' }}
            </button>
            <button type="button" class="btn-primary" @click="emit('insert-code', generatedLua)">
              <CornerDownLeft :size="13" /> Insert All in Editor
            </button>
            <button type="button" class="del-btn" title="Close the code panel" aria-label="Close the code panel" @click="codeDrawerOpen = false">
              <X :size="15" />
            </button>
          </div>
        </div>
        <pre class="cd-pre mono" tabindex="0">{{ generatedLua }}</pre>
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
.seg button.active { background: var(--acc-soft); color: var(--accent-ink); font-weight: 600; }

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
.tool-btn.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--accent-ink); }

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

.marker-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 220px;
  overflow-y: auto;
  margin: 0;
  padding: 0;
  list-style: none;
}
.marker-row {
  display: flex;
  align-items: center;
  gap: 2px;
  padding-right: 4px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.marker-row.active { border-color: var(--acc-border); background: var(--surface); }
.marker-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 4px 6px 8px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.pin-dot { width: 9px; height: 9px; border-radius: 50%; flex-shrink: 0; background: var(--pin, #e76b6b); }
/* Each kind has its own shape, so it reads without relying on colour alone. */
.pin-dot.layer-prop { border-radius: 2px; }
.pin-dot.layer-vehicle { border-radius: 2px; transform: rotate(45deg) scale(0.85); }
.pin-dot.layer-ped { border-radius: 50% 50% 2px 2px; }
.pin-dot.layer-zone { border-radius: 3px; background: transparent; border: 2px solid var(--pin); width: 10px; height: 10px; }
.pin-dot.layer-location { background: transparent; border: 2px solid var(--pin); }

.sec-title { display: inline-flex; align-items: center; gap: 6px; }
.layer-chips { display: flex; flex-wrap: wrap; gap: 4px; }
.layer-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
  background: var(--subtle);
  color: var(--muted);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
}
.layer-chip:hover { color: var(--text); }
.layer-chip.on { border-color: var(--acc-border); background: var(--surface); color: var(--text); }
.chip-count { font-variant-numeric: tabular-nums; opacity: 0.75; }
.list-search {
  width: 100%;
  padding: 5px 8px;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--subtle);
  color: var(--text);
  font: inherit;
  font-size: 11.5px;
}
.point-note { margin: 0 0 6px; color: var(--muted); font-size: 11.5px; line-height: 1.45; }
.m-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.m-meta strong { font-size: 11.5px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.m-meta span { font-size: 10px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.del-btn { min-width:24px; min-height:24px; border: none; border-radius: 5px; background: transparent; color: var(--muted); cursor: pointer; padding: 3px; }
.del-btn:hover { color: var(--err); }
.rail-empty { margin: 0; padding: 2px 2px 4px; color: var(--muted); font-size: 11.5px; line-height: 1.45; }

/* Visible keyboard focus everywhere in this tab (the lists and panels clip, so the ring sits inside) */
.map-workbench button:focus-visible,
.map-workbench input:focus-visible,
.map-workbench select:focus-visible,
.cd-pre:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: -2px;
}

.rail-search {
  width: 100%;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 11.5px;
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
  line-height: 1.45;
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
.tile-warning {
  position: absolute;
  top: 10px;
  right: 10px;
  z-index: 640;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  max-width: calc(100% - 62px);
  padding: 6px 9px;
  border-radius: 7px;
  background: rgba(24, 22, 20, 0.96);
  border: 1px solid var(--line2);
  color: #ede8e1;
  font-size: 12px;
  line-height: 1.4;
}
.tile-warning span {flex:1;min-width:min(120px,100%)}
.tile-warning .tw-icon { color: #f0bc68; }
.tile-warning .banner-cancel { color: #ede8e1; border-color: rgba(255, 255, 255, 0.28); }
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
}
.coord-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
.chk-row { display: flex; align-items: center; gap: 6px; font-size: 11.5px; color: var(--text2); cursor: pointer; }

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
  display:grid;
  place-items:center;
  background: transparent;
  border: none;
}
/* Markers and handles are keyboard reachable; show where the focus is on the dark map */
:deep(.leaflet-marker-icon:focus-visible) {
  outline: 2px solid #ffffff;
  outline-offset: 2px;
  border-radius: 6px;
}
:deep(.scout-pin) { display: inline-flex; align-items: center; gap: 5px; }
:deep(.scout-pin .blip-badge) {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  background: rgba(16, 14, 13, 0.92);
  border: 2px solid var(--pin, #e76b6b);
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.85);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}
:deep(.scout-pin.sel .blip-badge) {
  box-shadow: 0 0 0 3px #ffffff, 0 2px 12px rgba(0, 0, 0, 0.9);
}
:deep(.scout-pin .blip-img) {
  width: 18px;
  height: 18px;
  object-fit: contain;
  pointer-events: none;
  filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.85));
}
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
:deep(.scout-pin.layer-prop .dot) { border-radius: 3px; }
:deep(.scout-pin.layer-vehicle .dot) { border-radius: 3px; transform: rotate(45deg) scale(0.85); }
:deep(.scout-pin.layer-ped .dot) { border-radius: 50% 50% 3px 3px; }
:deep(.scout-pin.layer-location .dot) { width: 11px; height: 11px; background: #121110; border: 3px solid var(--pin); }
/* A crowded map shows the selected label and the one under the pointer; the rest stay hidden. */
.labels-quiet :deep(.scout-pin:not(.sel) .lbl) { display: none; }
.labels-quiet :deep(.scout-map-pin-wrap:hover) { z-index: 1000 !important; }
.labels-quiet :deep(.scout-map-pin-wrap:hover .lbl) { display: inline-block; }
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
