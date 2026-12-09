import { reactive, ref } from 'vue';

// Exact sub-meter calibrated RDR2 / RedM engine transform matching official Rockstar & RDR2Map tiles:
//   lat = 0.01552 * gameY - 63.6
//   lng = 0.01552 * gameX + 111.29
export const RDR2_SCALE = 0.01552;
export const RDR2_LAT_OFFSET = -63.6;
export const RDR2_LNG_OFFSET = 111.29;

export type TileTheme = 'detailed' | 'dark' | 'default' | 'black';
export type MapTool = 'select' | 'blip' | 'polyzone' | 'box' | 'circle';
export type MapCodeFormat = 'polyzone' | 'ox_lib' | 'native' | 'bcc' | 'config';

export interface SourceRef {
  filePath: string;
  fileName: string;
  startLine: number;
  endLine: number;
  rawSnippet: string;
}

export interface BlipItem {
  id: string;
  kind: 'blip';
  label: string;
  sprite: string;
  color: string;
  x: number;
  y: number;
  z: number;
  heading: number;
  source?: SourceRef;
}

export interface CircleZoneItem {
  id: string;
  kind: 'circle';
  name: string;
  color: string;
  x: number;
  y: number;
  z: number;
  radius: number;
  debugPoly: boolean;
  source?: SourceRef;
}

export interface BoxZoneItem {
  id: string;
  kind: 'box';
  name: string;
  color: string;
  x: number;
  y: number;
  z: number;
  length: number;
  width: number;
  heading: number; // degrees
  minZ: number;
  maxZ: number;
  debugPoly: boolean;
  source?: SourceRef;
}

export interface PolyZoneItem {
  id: string;
  kind: 'polyzone';
  name: string;
  color: string;
  points: Array<{ x: number; y: number }>;
  minZ: number;
  maxZ: number;
  debugPoly: boolean;
  source?: SourceRef;
}

export type MapFeature = BlipItem | CircleZoneItem | BoxZoneItem | PolyZoneItem;

export interface Landmark {
  name: string;
  region: string;
  x: number;
  y: number;
  z: number;
}

export const RDR3_LANDMARKS: Landmark[] = [
  { name: 'Valentine', region: 'New Hanover', x: -280.4, y: 790.2, z: 118.4 },
  { name: 'Saint Denis', region: 'Lemoyne', x: 2630.5, y: -1225.8, z: 53.4 },
  { name: 'Blackwater', region: 'West Elizabeth', x: -813.2, y: -1324.5, z: 43.6 },
  { name: 'Rhodes', region: 'Lemoyne', x: 1322.6, y: -1315.4, z: 76.5 },
  { name: 'Strawberry', region: 'West Elizabeth', x: -1791.4, y: -386.8, z: 160.3 },
  { name: 'Annesburg', region: 'New Hanover', x: 2925.4, y: 1320.2, z: 44.1 },
  { name: 'Van Horn', region: 'New Hanover', x: 2962.8, y: 525.6, z: 44.8 },
  { name: 'Emerald Ranch', region: 'New Hanover', x: 1418.2, y: 268.4, z: 89.6 },
  { name: 'Armadillo', region: 'New Austin', x: -3685.2, y: -2605.4, z: -13.7 },
  { name: 'Tumbleweed', region: 'New Austin', x: -5512.4, y: -2942.6, z: -2.1 },
  { name: "MacFarlane's Ranch", region: 'New Austin', x: -2374.5, y: -2418.2, z: 61.2 },
  { name: "Thieves' Landing", region: 'New Austin', x: -1412.2, y: -2310.6, z: 43.1 },
  { name: 'Lagras', region: 'Lemoyne', x: 2124.4, y: -618.5, z: 42.3 },
  { name: 'Colter', region: 'Ambarino', x: -1345.2, y: 2428.6, z: 308.4 },
  { name: 'Fort Wallace', region: 'New Hanover', x: 356.8, y: 1495.2, z: 179.6 },
  { name: 'Sisika', region: 'Lemoyne', x: 3328.4, y: -664.2, z: 45.2 },
];

export const BLIP_SPRITES = [
  { id: 'blip_saloon', label: 'Saloon', color: '#e76b6b' },
  { id: 'blip_shop_store', label: 'General Store', color: '#e0a44a' },
  { id: 'blip_shop_horse', label: 'Stable / Horses', color: '#9fd8ae' },
  { id: 'blip_sheriff', label: 'Sheriff / Law', color: '#8ec1f2' },
  { id: 'blip_bounty_poster', label: 'Bounty Board', color: '#f0bc68' },
  { id: 'blip_camp', label: 'Camp / Outpost', color: '#6fb98a' },
  { id: 'blip_bank', label: 'Bank', color: '#e0a44a' },
  { id: 'blip_doctor', label: 'Doctor', color: '#f08a8a' },
  { id: 'blip_gunsmith', label: 'Gunsmith', color: '#b48ce8' },
  { id: 'blip_train', label: 'Train Station', color: '#8ec1f2' },
];

export function estimateRdr3Z(x: number, y: number): number {
  let nearest = RDR3_LANDMARKS[0];
  let best = Infinity;
  for (const lm of RDR3_LANDMARKS) {
    const d = Math.hypot(lm.x - x, lm.y - y);
    if (d < best) {
      best = d;
      nearest = lm;
    }
  }
  return nearest.z;
}

/** Compute rotated 4 corners of a BoxZone in RDR3 world meters */
export function getBoxCorners(box: BoxZoneItem): Array<{ x: number; y: number }> {
  const rad = ((box.heading || 0) * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const hl = box.length / 2;
  const hw = box.width / 2;
  const local = [
    { dx: -hw, dy: -hl },
    { dx: hw, dy: -hl },
    { dx: hw, dy: hl },
    { dx: -hw, dy: hl },
  ];
  return local.map(({ dx, dy }) => ({
    x: Math.round((box.x + dx * cos - dy * sin) * 100) / 100,
    y: Math.round((box.y + dx * sin + dy * cos) * 100) / 100,
  }));
}

/** Compute shoelace area (m²) & perimeter (m) for a PolyZone */
export function computePolyMetrics(points: Array<{ x: number; y: number }>): { area: number; perimeter: number } {
  if (points.length < 3) return { area: 0, perimeter: 0 };
  let area2 = 0;
  let perim = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[(i + 1) % points.length];
    area2 += a.x * b.y - b.x * a.y;
    perim += Math.hypot(b.x - a.x, b.y - a.y);
  }
  return {
    area: Math.round(Math.abs(area2) / 2),
    perimeter: Math.round(perim),
  };
}

export function lineNumberAtOffset(src: string, idx: number): number {
  let ln = 1;
  for (let i = 0; i < idx && i < src.length; i++) {
    if (src[i] === '\n') ln++;
  }
  return ln;
}

/** Count how many spatial coordinates / zones exist in a Lua file (used for the Breadcrumb badge!) */
export function countSpatialFeaturesInLua(src: string): number {
  if (!src) return 0;
  const polys = (src.match(/(?:PolyZone:Create|lib\.zones\.poly)\s*\(/g) ?? []).length;
  const boxes = (src.match(/(?:BoxZone:Create|lib\.zones\.box)\s*\(/g) ?? []).length;
  const circles = (src.match(/(?:CircleZone:Create|lib\.zones\.sphere)\s*\(/g) ?? []).length;
  const v3s = (src.match(/vec(?:tor)?[34]\s*\(\s*-?\d/g) ?? []).length;
  return polys + boxes + circles + v3s;
}

/** Parse PolyZones, CircleZones, BoxZones, and vector3/vector4 literals from any Lua file with exact line numbers! */
export function parseSpatialFeaturesFromLua(
  src: string,
  filePath: string,
  fileName: string
): MapFeature[] {
  const out: MapFeature[] = [];
  const consumedRanges: Array<[number, number]> = [];

  const isConsumed = (start: number, end: number) =>
    consumedRanges.some(([a, b]) => start >= a && end <= b);

  // 1. PolyZone:Create({ vector2(...), ... }, { name = '...', minZ = ..., maxZ = ... })
  const polyRe = /(?:local\s+\w+\s*=\s*)?PolyZone:Create\s*\(\s*\{([\s\S]*?)\}\s*,\s*\{([\s\S]*?)\}\s*\)/g;
  let m: RegExpExecArray | null;
  let idx = 0;
  while ((m = polyRe.exec(src)) !== null) {
    const start = m.index;
    const end = start + m[0].length;
    consumedRanges.push([start, end]);
    const pts: Array<{ x: number; y: number }> = [];
    const v2Re = /vec(?:tor)?[23]\s*\(\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)/g;
    let vm: RegExpExecArray | null;
    while ((vm = v2Re.exec(m[1])) !== null) {
      pts.push({ x: parseFloat(vm[1]), y: parseFloat(vm[2]) });
    }
    if (pts.length >= 3) {
      const opts = m[2];
      const nameM = opts.match(/name\s*=\s*['"]([^'"]+)['"]/);
      const minZM = opts.match(/minZ\s*=\s*(-?\d+(?:\.\d+)?)/);
      const maxZM = opts.match(/maxZ\s*=\s*(-?\d+(?:\.\d+)?)/);
      const dbgM = opts.match(/debugPoly\s*=\s*(true|false)/);
      idx++;
      out.push({
        id: `src_poly_${Date.now()}_${idx}`,
        kind: 'polyzone',
        name: nameM?.[1] || `zone_${idx}`,
        color: '#6fb98a',
        points: pts,
        minZ: minZM ? parseFloat(minZM[1]) : 100,
        maxZ: maxZM ? parseFloat(maxZM[1]) : 140,
        debugPoly: dbgM ? dbgM[1] === 'true' : true,
        source: {
          filePath,
          fileName,
          startLine: lineNumberAtOffset(src, start),
          endLine: lineNumberAtOffset(src, end),
          rawSnippet: m[0],
        },
      });
    }
  }

  // 2. CircleZone:Create(vector3(x,y,z), radius, { ... })
  const circleRe = /(?:local\s+\w+\s*=\s*)?CircleZone:Create\s*\(\s*vec(?:tor)?3\s*\(\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*\)\s*,\s*(\d+(?:\.\d+)?)\s*,\s*\{([\s\S]*?)\}\s*\)/g;
  while ((m = circleRe.exec(src)) !== null) {
    const start = m.index;
    const end = start + m[0].length;
    consumedRanges.push([start, end]);
    const nameM = m[5].match(/name\s*=\s*['"]([^'"]+)['"]/);
    idx++;
    out.push({
      id: `src_cir_${Date.now()}_${idx}`,
      kind: 'circle',
      name: nameM?.[1] || `circle_${idx}`,
      color: '#e0a44a',
      x: parseFloat(m[1]),
      y: parseFloat(m[2]),
      z: parseFloat(m[3]),
      radius: parseFloat(m[4]),
      debugPoly: !m[5].includes('debugPoly = false'),
      source: {
        filePath,
        fileName,
        startLine: lineNumberAtOffset(src, start),
        endLine: lineNumberAtOffset(src, end),
        rawSnippet: m[0],
      },
    });
  }

  // 3. BoxZone:Create(vector3(x,y,z), length, width, { ... })
  const boxRe = /(?:local\s+\w+\s*=\s*)?BoxZone:Create\s*\(\s*vec(?:tor)?3\s*\(\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*\)\s*,\s*(\d+(?:\.\d+)?)\s*,\s*(\d+(?:\.\d+)?)\s*,\s*\{([\s\S]*?)\}\s*\)/g;
  while ((m = boxRe.exec(src)) !== null) {
    const start = m.index;
    const end = start + m[0].length;
    consumedRanges.push([start, end]);
    const opts = m[6];
    const nameM = opts.match(/name\s*=\s*['"]([^'"]+)['"]/);
    const hM = opts.match(/heading\s*=\s*(-?\d+(?:\.\d+)?)/);
    const minZM = opts.match(/minZ\s*=\s*(-?\d+(?:\.\d+)?)/);
    const maxZM = opts.match(/maxZ\s*=\s*(-?\d+(?:\.\d+)?)/);
    idx++;
    const z = parseFloat(m[3]);
    out.push({
      id: `src_box_${Date.now()}_${idx}`,
      kind: 'box',
      name: nameM?.[1] || `box_${idx}`,
      color: '#8ec1f2',
      x: parseFloat(m[1]),
      y: parseFloat(m[2]),
      z,
      length: parseFloat(m[4]),
      width: parseFloat(m[5]),
      heading: hM ? parseFloat(hM[1]) : 0,
      minZ: minZM ? parseFloat(minZM[1]) : z - 4,
      maxZ: maxZM ? parseFloat(maxZM[1]) : z + 8,
      debugPoly: !opts.includes('debugPoly = false'),
      source: {
        filePath,
        fileName,
        startLine: lineNumberAtOffset(src, start),
        endLine: lineNumberAtOffset(src, end),
        rawSnippet: m[0],
      },
    });
  }

  // 4. Standalone vector3 / vector4 literals (not already inside a zone block)
  const v3Re = /vec(?:tor)?([34])\s*\(\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)(?:\s*,\s*(-?\d+(?:\.\d+)?))?\s*\)/g;
  let vIdx = 0;
  while ((m = v3Re.exec(src)) !== null) {
    const start = m.index;
    const end = start + m[0].length;
    if (isConsumed(start, end)) continue;
    vIdx++;
    out.push({
      id: `src_v3_${Date.now()}_${vIdx}`,
      kind: 'blip',
      label: `${fileName} (Ln ${lineNumberAtOffset(src, start)})`,
      sprite: 'blip_camp',
      color: '#9fd8ae',
      x: parseFloat(m[2]),
      y: parseFloat(m[3]),
      z: parseFloat(m[4]),
      heading: m[5] ? parseFloat(m[5]) : 0,
      source: {
        filePath,
        fileName,
        startLine: lineNumberAtOffset(src, start),
        endLine: lineNumberAtOffset(src, end),
        rawSnippet: m[0],
      },
    });
  }

  return out;
}

function safeFix(val: unknown, digits = 2): string {
  const n = Number(val);
  return (Number.isFinite(n) ? n : 0).toFixed(digits);
}

/** Generate clean Lua snippet for a single feature (used for surgical in-place Update in Code!) */
export function formatSingleFeatureForCode(feat: MapFeature, preferFormat: MapCodeFormat): string {
  if (feat.kind === 'blip') {
    if (feat.source?.rawSnippet.startsWith('vector4') || feat.source?.rawSnippet.startsWith('vec4')) {
      return `vector4(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}, ${safeFix(feat.heading, 1)})`;
    }
    return `vector3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)})`;
  }
  if (feat.kind === 'circle') {
    if (preferFormat === 'ox_lib') {
      return `lib.zones.sphere({\n    name = '${feat.name}',\n    coords = vec3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}),\n    radius = ${safeFix(feat.radius, 1)},\n    debug = ${feat.debugPoly},\n})`;
    }
    return `local ${feat.name} = CircleZone:Create(vector3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}), ${safeFix(feat.radius, 1)}, {\n    name = '${feat.name}',\n    useZ = true,\n    debugPoly = ${feat.debugPoly},\n})`;
  }
  if (feat.kind === 'box') {
    if (preferFormat === 'ox_lib') {
      return `lib.zones.box({\n    name = '${feat.name}',\n    coords = vec3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}),\n    size = vec3(${safeFix(feat.width, 1)}, ${safeFix(feat.length, 1)}, ${Math.max(2, (Number(feat.maxZ) || 0) - (Number(feat.minZ) || 0)).toFixed(1)}),\n    rotation = ${safeFix(feat.heading, 1)},\n    debug = ${feat.debugPoly},\n})`;
    }
    return `local ${feat.name} = BoxZone:Create(vector3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}), ${safeFix(feat.length, 1)}, ${safeFix(feat.width, 1)}, {\n    name = '${feat.name}',\n    heading = ${safeFix(feat.heading, 1)},\n    minZ = ${safeFix(feat.minZ, 1)},\n    maxZ = ${safeFix(feat.maxZ, 1)},\n    debugPoly = ${feat.debugPoly},\n})`;
  }
  // PolyZone
  if (preferFormat === 'ox_lib') {
    const midZ = (((Number(feat.minZ) || 0) + (Number(feat.maxZ) || 0)) / 2).toFixed(1);
    const thick = Math.max(2, (Number(feat.maxZ) || 0) - (Number(feat.minZ) || 0)).toFixed(1);
    const pts = feat.points.map((p) => `        vec3(${safeFix(p.x)}, ${safeFix(p.y)}, ${midZ}),`).join('\n');
    return `lib.zones.poly({\n    name = '${feat.name}',\n    points = {\n${pts}\n    },\n    thickness = ${thick},\n    debug = ${feat.debugPoly},\n})`;
  }
  const pts = feat.points.map((p) => `    vector2(${safeFix(p.x)}, ${safeFix(p.y)}),`).join('\n');
  return `local ${feat.name} = PolyZone:Create({\n${pts}\n}, {\n    name = '${feat.name}',\n    minZ = ${safeFix(feat.minZ, 1)},\n    maxZ = ${safeFix(feat.maxZ, 1)},\n    debugPoly = ${feat.debugPoly},\n})`;
}

// Persistent reactive RDR3 Map & PolyZone Studio state across tab switches
export const mapStudioState = reactive({
  tileTheme: 'detailed' as TileTheme,
  activeTool: 'select' as MapTool,
  codeFormat: 'polyzone' as MapCodeFormat,
  selectedId: 'poly_val_center' as string | null,
  focusRequestId: 0,
});

export const mapFeatures = ref<MapFeature[]>([
  {
    id: 'blip_val_saloon',
    kind: 'blip',
    label: 'Valentine Saloon',
    sprite: 'blip_saloon',
    color: '#e76b6b',
    x: -310.1,
    y: 806.4,
    z: 118.9,
    heading: 180,
  },
  {
    id: 'poly_val_center',
    kind: 'polyzone',
    name: 'valentine_safezone',
    color: '#6fb98a',
    points: [
      { x: -395.0, y: 845.0 },
      { x: -175.0, y: 845.0 },
      { x: -155.0, y: 690.0 },
      { x: -395.0, y: 690.0 },
    ],
    minZ: 110.0,
    maxZ: 138.0,
    debugPoly: true,
  },
]);

export const mapUndoStack = ref<MapFeature[][]>([]);
export const mapRedoStack = ref<MapFeature[][]>([]);

export function snapshotMapHistory() {
  mapUndoStack.value.push(JSON.parse(JSON.stringify(mapFeatures.value)));
  if (mapUndoStack.value.length > 40) mapUndoStack.value.shift();
  mapRedoStack.value = [];
}

export function undoMapEdit(): boolean {
  const prev = mapUndoStack.value.pop();
  if (!prev) return false;
  mapRedoStack.value.push(JSON.parse(JSON.stringify(mapFeatures.value)));
  mapFeatures.value = prev;
  return true;
}

export function redoMapEdit(): boolean {
  const next = mapRedoStack.value.pop();
  if (!next) return false;
  mapUndoStack.value.push(JSON.parse(JSON.stringify(mapFeatures.value)));
  mapFeatures.value = next;
  return true;
}
