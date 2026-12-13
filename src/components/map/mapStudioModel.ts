import { reactive, ref } from 'vue';

// Exact sub-meter calibrated RDR2 / RedM engine transform matching official Rockstar & RDR2Map tiles:
//   lat = 0.01552 * gameY - 63.6
//   lng = 0.01552 * gameX + 111.29
export const RDR2_SCALE = 0.01552;
export const RDR2_LAT_OFFSET = -63.6;
export const RDR2_LNG_OFFSET = 111.29;

export type TileTheme = 'detailed' | 'dark' | 'default' | 'black' | 'grid';
export type MapTool = 'select' | 'blip' | 'polyzone' | 'box' | 'circle';
export type MapCodeFormat = 'polyzone' | 'ox_lib' | 'native' | 'bcc' | 'config';

import { indexLiterals, revision, type Literal } from '@/core/studio/literals';

export interface SourceRef {
  fields?: Record<string, Literal>;
  baseline?: Record<string, string>;
  revision?: string;
  ordinal?: number;
  start?: number;
  filePath: string;
  fileName: string;
  startLine: number;
  endLine: number;
  rawSnippet: string;
}

/**
 * What a single point is in game. A point placed with the Blip tool is a blip; a point read from
 * code is whatever the code does with it: puts a blip on the in-game map, spawns a ped, a prop or
 * a vehicle there, or only uses the position (a teleport spot, a distance check).
 */
export type PointRole = 'blip' | 'ped' | 'prop' | 'vehicle' | 'location';

/** A single point on the map. Despite the name, only `role: 'blip'` (or no role) is an in-game blip. */
export interface PlaceBehavior {
  group?:string
  events?:{enter?:string;exit?:string;interact?:string}
}
export interface BlipItem extends PlaceBehavior {
  anchorId?:string
  streamDistance?:number
  freeze?:boolean
  cleanup?:'leave'|'stop'
  elevation?:'estimate'|'manual'|'live'
  id: string;
  kind: 'blip';
  label: string;
  sprite: string;
  color: string;
  x: number;
  y: number;
  z: number;
  heading: number;
  /** Missing on blips placed in Studio and saved before roles existed: those are blips. */
  role?: PointRole;
  radius?: number;
  /** The ped, prop or vehicle model the code spawns here, when it names one. */
  model?: string;
  source?: SourceRef;
}

export function pointRole(f: BlipItem): PointRole {
  return f.role ?? 'blip';
}

/** Everything the map can show, as the filter names it. */
export type MapLayer = PointRole | 'zone';

export function mapLayerOf(f: MapFeature): MapLayer {
  return f.kind === 'blip' ? pointRole(f) : 'zone';
}

export const MAP_LAYERS: ReadonlyArray<{ id: MapLayer; label: string; one: string; color: string }> = [
  { id: 'blip', label: 'Blips', one: 'Blip', color: '#9fd8ae' },
  { id: 'ped', label: 'Peds', one: 'Ped', color: '#f0a868' },
  { id: 'prop', label: 'Props', one: 'Prop', color: '#c3a6ff' },
  { id: 'vehicle', label: 'Vehicles', one: 'Vehicle', color: '#7fc8f8' },
  { id: 'zone', label: 'Zones', one: 'Zone', color: '#6fb98a' },
  { id: 'location', label: 'Locations', one: 'Location', color: '#b9b4a8' },
];

export function mapLayerInfo(layer: MapLayer) {
  return MAP_LAYERS.find((l) => l.id === layer) ?? MAP_LAYERS[0];
}

export interface CircleZoneItem extends PlaceBehavior {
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

export interface BoxZoneItem extends PlaceBehavior {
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

export interface PolyZoneItem extends PlaceBehavior {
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

/**
 * Map icons Studio offers. Each id is a real RDR3 blip texture name (from the game's blip
 * textures): the game hashes it, and a name it does not know shows no icon.
 */
export const BLIP_SPRITES = [
  { id: 'blip_saloon', label: 'Saloon', color: '#e76b6b' },
  { id: 'blip_shop_store', label: 'General Store', color: '#e0a44a' },
  { id: 'blip_shop_horse', label: 'Stable / Horses', color: '#9fd8ae' },
  { id: 'blip_ambient_sheriff', label: 'Sheriff / Law', color: '#8ec1f2' },
  { id: 'blip_proc_bounty_poster', label: 'Bounty Board', color: '#f0bc68' },
  { id: 'blip_camp', label: 'Camp / Outpost', color: '#6fb98a' },
  { id: 'blip_proc_bank', label: 'Bank', color: '#e0a44a' },
  { id: 'blip_shop_doctor', label: 'Doctor', color: '#f08a8a' },
  { id: 'blip_shop_gunsmith', label: 'Gunsmith', color: '#b48ce8' },
  { id: 'blip_shop_train', label: 'Train Station', color: '#8ec1f2' },
  { id: 'blip_post_office', label: 'Post Office', color: '#d8c9a3' },
  { id: 'blip_hotel_bed', label: 'Hotel', color: '#c3a6ff' },
];

/** Names earlier versions of Studio saved, which RDR3 does not have. */
const OLD_BLIP_SPRITE_NAMES: Record<string, string> = {
  blip_sheriff: 'blip_ambient_sheriff',
  blip_bounty_poster: 'blip_proc_bounty_poster',
  blip_bounty_hunter: 'blip_ambient_bounty_hunter',
  blip_bank: 'blip_proc_bank',
  blip_doctor: 'blip_shop_doctor',
  blip_gunsmith: 'blip_shop_gunsmith',
  blip_train: 'blip_shop_train',
};

/** The RDR3 name for a saved icon: old Studio names are corrected, anything unsafe is dropped. */
export function blipSpriteName(sprite: unknown): string {
  const name = String(sprite ?? '').replace(/[^A-Za-z0-9_]/g, '');
  return OLD_BLIP_SPRITE_NAMES[name.toLowerCase()] ?? name;
}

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

// ---------- Text safety for names that come from Lua files or the inspector ----------
// Zone names and blip labels are read out of third-party Lua files, so they are untrusted text.
// They are shown on the map and written back into Lua, and must never be able to act as markup
// or end the Lua string they are written into.

/** Characters that can open markup or close a string literal, plus control characters. */
const UNSAFE_NAME_CHARS = /[<>"'`\\]/g;
// Control characters, plus the two Unicode line separators (code points 0x2028 and 0x2029).
const CONTROL_CHARS = new RegExp(
  `[\\x00-\\x1f\\x7f${String.fromCharCode(0x2028, 0x2029)}]`,
  'g'
);
const MAX_NAME_LENGTH = 80;

/** Clean a zone name or label read from a file: no markup characters, quotes, backslashes or line breaks. */
export function sanitizeMapName(raw: unknown, fallback = ''): string {
  const cleaned = String(raw ?? '')
    .replace(CONTROL_CHARS, ' ')
    .replace(UNSAFE_NAME_CHARS, '')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, MAX_NAME_LENGTH)
    .trim();
  return cleaned || fallback;
}

/** Escape text for use inside a quoted Lua string, so it cannot end the string early. */
export function escapeLuaString(raw: unknown): string {
  return String(raw ?? '')
    .replace(/\\/g, '\\\\')
    .replace(/'/g, "\\'")
    .replace(/"/g, '\\"')
    .replace(/\r/g, '\\r')
    .replace(/\n/g, '\\n')
    // Control characters are exactly what this escapes, so the pattern has to name them.
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u001f\u007f]/g, (ch) => `\\${String(ch.charCodeAt(0)).padStart(3, '0')}`);
}

const LUA_KEYWORDS = new Set([
  'and', 'break', 'do', 'else', 'elseif', 'end', 'false', 'for', 'function', 'goto', 'if', 'in',
  'local', 'nil', 'not', 'or', 'repeat', 'return', 'then', 'true', 'until', 'while',
]);

/** Turn any text into a valid Lua variable name. Names that are already valid come back unchanged. */
export function luaIdentifier(raw: unknown, fallback = 'zone'): string {
  let id = String(raw ?? '').trim().replace(/[^A-Za-z0-9_]/g, '_');
  if (!id || /^_+$/.test(id)) id = fallback;
  if (/^[0-9]/.test(id)) id = `_${id}`;
  if (LUA_KEYWORDS.has(id)) id = `${id}_`;
  return id;
}

/** A Lua table key: the bare name when it is a valid identifier, otherwise ['quoted']. */
export function luaTableKey(raw: unknown): string {
  const text = String(raw ?? '');
  if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(text) && !LUA_KEYWORDS.has(text)) return text;
  return `['${escapeLuaString(text)}']`;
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
  // Nothing that could place an item: skip the full reading (this runs as the user types).
  if (!src || !/vec|zone|create|spawn|blip|0x/i.test(src)) return 0;
  // The same reading the map does, so the count never promises items that will not show.
  return parseSpatialFeaturesFromLua(src, '', '').length;
}

/**
 * `name = '...'` inside a zone's options table. The name may not contain a quote, a backslash,
 * an angle bracket, a backtick or a line break, and is cleaned again by sanitizeMapName.
 */
const ZONE_NAME_RE = /\bname\s*=\s*(?:'([^'"<>`\\\r\n]{1,80})'|"([^'"<>`\\\r\n]{1,80})")/;

function zoneNameFromMatch(m: RegExpMatchArray | null): string | undefined {
  return m ? (m[1] ?? m[2]) : undefined;
}

/** Parse PolyZones, CircleZones, BoxZones, and vector3/vector4 literals from any Lua file with exact line numbers! */
export function parseSpatialFeaturesFromLua(
  src: string,
  filePath: string,
  fileName: string,
  opts: { useSites?: UseSite[] } = {}
): MapFeature[] {
  const out: MapFeature[] = [];
  const original = src;
  // Studio writes these from its own saved state; reading them back would copy every item again.
  if (isStudioOutputLua(src)) return out;
  // Commented-out code is not on the map. Blanking keeps every offset and line number.
  src = blankLuaComments(src);
  const lineAt = lineIndex(src);
  const tableKeyAt = tableKeyIndex(src);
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
      const nameM = opts.match(ZONE_NAME_RE);
      const minZM = opts.match(/minZ\s*=\s*(-?\d+(?:\.\d+)?)/);
      const maxZM = opts.match(/maxZ\s*=\s*(-?\d+(?:\.\d+)?)/);
      const dbgM = opts.match(/debugPoly\s*=\s*(true|false)/);
      idx++;
      out.push({
        id: nextSourceId('poly'),
        kind: 'polyzone',
        name: sanitizeMapName(zoneNameFromMatch(nameM), `zone_${idx}`),
        color: '#6fb98a',
        points: pts,
        minZ: minZM ? parseFloat(minZM[1]) : 100,
        maxZ: maxZM ? parseFloat(maxZM[1]) : 140,
        debugPoly: dbgM ? dbgM[1] === 'true' : true,
        source: {
          filePath,
          fileName,
          startLine: lineAt(start),
          endLine: lineAt(end),
          rawSnippet: original.slice(start,end), start,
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
    const nameM = m[5].match(ZONE_NAME_RE);
    idx++;
    out.push({
      id: nextSourceId('cir'),
      kind: 'circle',
      name: sanitizeMapName(zoneNameFromMatch(nameM), `circle_${idx}`),
      color: '#e0a44a',
      x: parseFloat(m[1]),
      y: parseFloat(m[2]),
      z: parseFloat(m[3]),
      radius: parseFloat(m[4]),
      debugPoly: !m[5].includes('debugPoly = false'),
      source: {
        filePath,
        fileName,
        startLine: lineAt(start),
        endLine: lineAt(end),
        rawSnippet: original.slice(start,end), start,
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
    const nameM = opts.match(ZONE_NAME_RE);
    const hM = opts.match(/heading\s*=\s*(-?\d+(?:\.\d+)?)/);
    const minZM = opts.match(/minZ\s*=\s*(-?\d+(?:\.\d+)?)/);
    const maxZM = opts.match(/maxZ\s*=\s*(-?\d+(?:\.\d+)?)/);
    idx++;
    const z = parseFloat(m[3]);
    out.push({
      id: nextSourceId('box'),
      kind: 'box',
      name: sanitizeMapName(zoneNameFromMatch(nameM), `box_${idx}`),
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
        startLine: lineAt(start),
        endLine: lineAt(end),
        rawSnippet: original.slice(start,end), start,
      },
    });
  }

  // 4. Points: coordinates handed straight to a spawn or blip call as plain numbers, then
  //    vector3 / vector4 literals. Each is classed by what the code does with it.
  const sites = opts.useSites ?? findUseSites(src);
  const pointLabel = (role: PointRole, varLabel: string, model: string | undefined, lineNum: number) =>
    varLabel || (role !== 'location' && role !== 'blip' && model) || `${sanitizeMapName(fileName, 'file')} (Ln ${lineNum})`;
  let blipCount = 0;
  const pushPoint = (
    start: number,
    raw: string,
    x: number,
    y: number,
    z: number,
    heading: number,
    role: PointRole,
    model: string | undefined,
    varLabel: string
  ) => {
    // vector3(0, 0, 0) is a placeholder (spawn somewhere, then move it), not a place.
    if (x === 0 && y === 0) return;
    const lineNum = lineAt(start);
    const isBlip = role === 'blip';
    if (isBlip) blipCount++;
    const label = (isBlip && blipCount === 1 && fileBlipLabel) || pointLabel(role, varLabel, model, lineNum);
    out.push({
      id: nextSourceId('pt'),
      kind: 'blip',
      label,
      role,
      ...(model ? { model } : {}),
      sprite: isBlip ? detectedSprite : '',
      color: mapLayerInfo(role).color,
      x,
      y,
      z,
      heading,
      source: { filePath, fileName, startLine: lineNum, endLine: lineNum, rawSnippet: original.slice(start,start+raw.length), start },
    });
  };

  const blipNameMatch = src.match(
    /(?:SetBlipName|Citizen\.InvokeNative\s*\(\s*0x9CB1A1623062F402)\s*,\s*[^,\n]+,\s*['"]([^'"]{2,64})['"]/i
  );
  const fileBlipLabel = blipNameMatch ? sanitizeMapName(blipNameMatch[1], '') : '';
  // The icon the file names, when it is one Studio can show; else the closest kind.
  const namedSprite = blipSpriteName(src.match(/\bblip_[a-z0-9_]+/i)?.[0]).toLowerCase();
  const detectedSprite = BLIP_SPRITES.some((s) => s.id === namedSprite)
    ? namedSprite
    : /blip_saloon|1879260108/i.test(src)
      ? 'blip_saloon'
      : /blip_shop_horse|blip_stable/i.test(src)
        ? 'blip_shop_horse'
        : /blip_\w*(?:sheriff|law)/i.test(src)
          ? 'blip_ambient_sheriff'
          : /blip_\w*bounty/i.test(src)
            ? 'blip_proc_bounty_poster'
            : 'blip_camp';

  // 4a. CreatePed(model, -258.8, 845.5, 118.4, ...) and friends: the first three numbers in a
  //     row that can be map coordinates (a model hash or a blip style is far too large).
  for (const call of spawnCalls(src)) {
    if (isConsumed(call.start, call.end)) continue;
    const triple = call.args.match(/(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)/g);
    const fit = triple?.find((t) => t.split(',').every((n) => Math.abs(parseFloat(n)) < MAX_MAP_COORD));
    if (!fit) continue;
    const at = call.start + call.text.indexOf(fit);
    const [x, y, z] = fit.split(',').map((n) => parseFloat(n));
    consumedRanges.push([call.start, call.end]);
    pushPoint(at, fit, x, y, z, 0, call.role, call.role === 'blip' ? undefined : modelIn(call.text, true), '');
  }

  // 4b. vector3 / vector4 literals (not inside a zone or a call read above)
  const v3Re = /vec(?:tor)?([34])\s*\(\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)(?:\s*,\s*(-?\d+(?:\.\d+)?))?\s*\)/g;
  while ((m = v3Re.exec(src)) !== null) {
    const start = m.index;
    const end = start + m[0].length;
    if (isConsumed(start, end)) continue;
    const lineStart = src.lastIndexOf('\n', start) + 1;
    const lineEnd = src.indexOf('\n', end);
    const lineText = src.slice(lineStart, lineEnd === -1 ? src.length : lineEnd);
    const varMatch = lineText.match(/(?:local\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*vec(?:tor)?[34]/);
    const varName = varMatch?.[1] ?? '';
    const prettyVar = varName && !GENERIC_COORD_NAMES.has(varName.toLowerCase())
      ? varName
          .replace(/_?(?:COORDS?|POS|LOC|LOCATION)$/i, '')
          .replace(/([a-z])([A-Z])/g, '$1 $2')
          .replace(/_/g, ' ')
          .trim()
          .toLowerCase()
          .replace(/\b\w/g, (c) => c.toUpperCase())
      : '';
    const parentKey = varName ? tableKeyAt(start) : '';
    // A config entry often spreads over several lines: { name = ..., model = ..., coords = ... }.
    // Its model is the entry's own position only for a generic field: in npc = { model, hintBox },
    // the hint box is not where the npc model stands.
    const entry = varName ? entryFields(src, start) : { label: '', model: undefined };
    const entryModel = GENERIC_COORD_NAMES.has(varName.toLowerCase()) ? entry.model : undefined;
    const { role, model } = classifyPoint(lineText, varName, modelIn(lineText) ?? entryModel, sites, parentKey);
    pushPoint(
      start,
      m[0],
      parseFloat(m[2]),
      parseFloat(m[3]),
      parseFloat(m[4]),
      m[5] ? parseFloat(m[5]) : 0,
      role,
      model,
      prettyVar || labelFromTableLine(lineText) || entry.label
    );
  }

  if(out.length) {
    const literals=indexLiterals(original);
    const digest=revision(original);
    out.forEach((f,ordinal)=>{
      const s=f.source!;
      const at=s.start!;
      s.revision=digest;
      s.ordinal=ordinal;
      if(f.kind==='blip'){
        s.fields=literals.points.get(at) ?? {};
        if (/^-?\d/.test(s.rawSnippet)){
          [...s.rawSnippet.matchAll(/-?\d+(?:\.\d+)?/g)].forEach((m,i)=>{
            const literal=literals.numbers.get(at+m.index!);
            if(literal) s.fields![['x','y','z'][i]]=literal;
          });
        }
        if(s.fields.label)f.label=s.fields.label.value;
        if(s.fields.radius)f.radius=Number(s.fields.radius.value);
        if(s.fields.heading)f.heading=Number(s.fields.heading.value);
        if(s.fields.sprite)f.sprite=s.fields.sprite.value;
      }else{
        const offset=s.rawSnippet.search(/(?:Circle|Box|Poly)Zone\s*:/);
        s.fields=literals.zones.get(at+offset) ?? {};
      }
      s.baseline=featureValues(f);
    });
  }
  return out;
}

export function featureValues(f:MapFeature) {
  const values:Record<string,string>={};
  for(const [key,value] of Object.entries(f)){
    if(['source','id','color','kind','role','model','group','events','anchorId','streamDistance','freeze','cleanup','elevation'].includes(key))continue;
    if(key==='points' && f.kind==='polyzone'){
      values.vertices=String(f.points.length);
      f.points.forEach((p,i)=>{values['points.'+i+'.x']=String(p.x);values['points.'+i+'.y']=String(p.y)});
    }else values[key]=String(value);
  }
  return values;
}

export function canEditMapField(f:MapFeature,key:string){
  return !f.source || !!f.source.fields?.[key];
}

// ---------- What code does with a point ----------

/** Lines Resource Studio writes at the top of the files it generates. */
const STUDIO_OUTPUT_MARKERS = ['(Assembled by Scout IDE)', 'Map features synced from RDR3 World Map', 'Created by Scout IDE from the'];

/** True for a file Resource Studio generated from its saved state (scout/client.lua and friends). */
export function isStudioOutputLua(src: string): boolean {
  const head = src.slice(0, 800);
  return STUDIO_OUTPUT_MARKERS.some((marker) => head.includes(marker));
}

let sourceIdCount = 0;

/** An id no other item on the map has, even when several files are read in the same instant. */
function nextSourceId(kind: string): string {
  sourceIdCount += 1;
  return `src_${kind}_${Date.now().toString(36)}_${sourceIdCount}`;
}

/** RDR3's map spans about ±7,000 units; anything bigger is a hash or a style, not a position. */
const MAX_MAP_COORD = 10000;

/** Calls that put something at a position, by what they put there. Blips first: a point that has a blip is shown as one. */
const ROLE_CALLS: ReadonlyArray<readonly [Exclude<PointRole, 'location'>, RegExp]> = [
  ['blip', /\bBlipAddForCoords\b|\bAddBlipForCoord\b|0x554D9D53F696D002|\bBlips?\s*[:.]\s*(?:SetBlip|Create)\b|\bCreateBlip\b/i],
  ['ped', /\bCreatePed\b|0xD49F9B0955C367DE|\bSpawnPed\b|\bPeds?\s*[:.]\s*Create\b|\bCreateNpc\b/i],
  ['vehicle', /\bCreateVehicle\b|0xAF35D0D2583051B0|\bSpawnVehicle\b/i],
  ['prop', /\bCreateObject(?:NoOffset)?\b|0x509D5878EB39E842|0x9A294B2138ABB884|\bSpawnObject\b|\bObjects?\s*[:.]\s*Create\b|\bCreateProp\b/i],
];

/** One place in the code that creates something, and the text of that one call. */
export interface UseSite {
  role: Exclude<PointRole, 'location'>;
  text: string;
  /** The model the call spawns, when it names one. */
  model?: string;
}

/** From `at` to the bracket that closes the first one opened, across at most a few lines. */
function callText(text: string, at: number): string {
  let depth = 0;
  for (let i = at; i < text.length && i < at + 600; i++) {
    const ch = text[i];
    if (ch === '(') depth++;
    else if (ch === ')' && --depth === 0) return text.slice(at, i + 1);
  }
  return text.slice(at, text.indexOf('\n', at) === -1 ? undefined : text.indexOf('\n', at));
}

/** Every blip, ped, prop and vehicle call in a file, each with just its own arguments. */
export function findUseSites(src: string): UseSite[] {
  if (!src || isStudioOutputLua(src)) return [];
  const lines = blankLuaComments(src).split('\n');
  const sites: UseSite[] = [];
  lines.forEach((line, i) => {
    for (const [role, re] of ROLE_CALLS) {
      const hit = re.exec(line);
      if (!hit) continue;
      const text = callText(lines.slice(i, i + 5).join('\n'), hit.index);
      sites.push({ role, text, model: role === 'blip' ? undefined : modelIn(text, true) });
    }
  });
  return sites;
}

/** Spawn and blip calls with their argument text, for coordinates written as plain numbers. */
function spawnCalls(src: string): Array<{ role: UseSite['role']; start: number; end: number; text: string; args: string }> {
  const out: Array<{ role: UseSite['role']; start: number; end: number; text: string; args: string }> = [];
  const callRe =
    /\b(?:BlipAddForCoords|AddBlipForCoord|CreatePed|CreateVehicle|CreateObjectNoOffset|CreateObject|Citizen\.InvokeNative)\s*\(([^()\n]*(?:\([^()\n]*\)[^()\n]*)*)\)/g;
  let m: RegExpExecArray | null;
  while ((m = callRe.exec(src)) !== null) {
    const role = ROLE_CALLS.find(([, re]) => re.test(m![0]))?.[0];
    if (!role) continue;
    out.push({ role, start: m.index, end: m.index + m[0].length, text: m[0], args: m[1] });
  }
  return out;
}

/** Names that say nothing about what sits at a point, so they are not used as its label. */
const GENERIC_COORD_NAMES = new Set(['coords', 'coord', 'pos', 'position', 'loc', 'location', 'v', 'vec', 'xyz', 'point', 'spawn']);

const PED_MODEL = /^(?:a_c_|a_m_|a_f_|u_m_|u_f_|s_m_|s_f_|cs_|g_m_|g_f_|re_|mp_|amsp_|msp_|casp_)/i;
const PROP_MODEL = /^(?:p_|s_|mp\d|new_|des_)/i;

/** A model named on the line: model = 'a_c_horse_arabian_white', `p_chair05x`, GetHashKey("...") */
function modelIn(text: string, inSpawnCall = false): string | undefined {
  const named = text.match(/\b(?:model|hash|ped|prop|object|vehicle)\s*=\s*[`'"]([A-Za-z0-9_]{3,64})[`'"]/i);
  const quoted = named ?? text.match(/(?:GetHashKey|joaat)\s*\(\s*[`'"]([A-Za-z0-9_]{3,64})[`'"]|`([A-Za-z0-9_]{3,64})`/);
  const model = quoted ? (quoted[1] ?? quoted[2]) : undefined;
  // Inside CreatePed / CreateVehicle the quoted name is the model, whatever it looks like.
  return model && (inSpawnCall || named || PED_MODEL.test(model) || PROP_MODEL.test(model)) ? model.toLowerCase() : undefined;
}

/** `{ name = 'Doc Office', coords = vector3(...) }` -> "Doc Office" */
function labelFromTableLine(line: string): string {
  const m = line.match(/\b(?:name|label|title)\s*=\s*['"]([^'"<>`\\\r\n]{2,48})['"]/i);
  return m ? sanitizeMapName(m[1], '') : '';
}

/** How far around a point to look for the rest of its table entry. */
const ENTRY_REACH = 1500;

/**
 * The name and model of the table entry a point sits in, read from its sibling fields:
 * `{ name = 'Flora', number = 'Card #1', model = 's_inv_card', coords = vector3(...) }` gives
 * "Flora · Card #1". Nested tables are skipped, so a child's name is not taken for the entry's.
 */
function entryFields(src: string, offset: number): { label: string; model?: string } {
  let open = -1;
  for (let i = offset - 1, depth = 0; i >= Math.max(0, offset - ENTRY_REACH); i--) {
    if (src[i] === '}') depth++;
    else if (src[i] === '{') {
      if (depth === 0) {
        open = i;
        break;
      }
      depth--;
    }
  }
  if (open === -1) return { label: '' };
  let close = -1;
  for (let i = offset, depth = 0; i < Math.min(src.length, offset + ENTRY_REACH); i++) {
    if (src[i] === '{') depth++;
    else if (src[i] === '}') {
      if (depth === 0) {
        close = i;
        break;
      }
      depth--;
    }
  }
  if (close === -1) return { label: '' };
  let body = src.slice(open + 1, close);
  for (let prev = ''; prev !== body; ) {
    prev = body;
    body = body.replace(/\{[^{}]*\}/g, ' ');
  }
  const field = (names: string) =>
    body.match(new RegExp(`\\b(?:${names})\\s*=\\s*['"]([^'"<>\`\\\\\\r\\n]{1,48})['"]`, 'i'))?.[1] ?? '';
  const name = sanitizeMapName(field('name|label|title'), '');
  const number = sanitizeMapName(field('number|id'), '');
  const model = body.match(/\bmodel\s*=\s*['"`]([A-Za-z0-9_]{3,64})['"`]/)?.[1]?.toLowerCase();
  const label = name && number && !name.includes(number) ? `${name} · ${number}` : name || number;
  return { label, model };
}

/** Line number (from 1) of an offset, after one pass over the source. */
function lineIndex(src: string): (offset: number) => number {
  const starts = [0];
  for (let i = src.indexOf('\n'); i !== -1; i = src.indexOf('\n', i + 1)) starts.push(i + 1);
  return (offset) => {
    let lo = 0;
    let hi = starts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (starts[mid] <= offset) lo = mid;
      else hi = mid - 1;
    }
    return lo + 1;
  };
}

/**
 * The key of the table a field sits in: `npc` for the coords in `npc = { coords = ... }`,
 * '' for a list entry or a top-level value. Asked in order through the file, it reads each
 * character once.
 */
function tableKeyIndex(src: string): (offset: number) => string {
  const stack: string[] = [];
  let pos = 0;
  return (offset) => {
    if (offset < pos) {
      stack.length = 0;
      pos = 0;
    }
    for (; pos < offset && pos < src.length; pos++) {
      const ch = src[pos];
      if (ch === '{') {
        const before = src.slice(Math.max(0, pos - 80), pos);
        const m = before.match(/(?:([A-Za-z_]\w*)|\[\s*["']([A-Za-z_]\w*)["']\s*\])\s*=\s*$/);
        stack.push(m ? (m[1] ?? m[2] ?? '') : '');
      } else if (ch === '}') {
        stack.pop();
      }
    }
    return stack.length ? stack[stack.length - 1] : '';
  };
}

/**
 * The source with every Lua comment (`-- ...` and `--[[ ... ]]`) replaced by spaces. Strings
 * are left alone and line breaks are kept, so offsets and line numbers do not move.
 */
export function blankLuaComments(src: string): string {
  if (!src.includes('--')) return src;
  // `[[`, `[=[`, ... opens a long bracket; returns its level, or -1.
  const longOpen = (at: number) => {
    const m = /^\[(=*)\[/.exec(src.slice(at, at + 12));
    return m ? m[1].length : -1;
  };
  const parts: string[] = [];
  let kept = 0;
  const next = /["'`[]|--/g;
  let m: RegExpExecArray | null;
  while ((m = next.exec(src)) !== null) {
    const i = m.index;
    const ch = src[i];
    if (ch === '"' || ch === "'" || ch === '`') {
      let j = i + 1;
      while (j < src.length && src[j] !== ch && src[j] !== '\n') j += src[j] === '\\' ? 2 : 1;
      next.lastIndex = j + 1;
    } else if (ch === '[') {
      const level = longOpen(i);
      if (level < 0) continue;
      const close = `]${'='.repeat(level)}]`;
      const end = src.indexOf(close, i + 2);
      next.lastIndex = end === -1 ? src.length : end + close.length;
    } else {
      const level = longOpen(i + 2);
      let end: number;
      if (level >= 0) {
        const close = `]${'='.repeat(level)}]`;
        const found = src.indexOf(close, i + 4);
        end = found === -1 ? src.length : found + close.length;
      } else {
        const nl = src.indexOf('\n', i);
        end = nl === -1 ? src.length : nl;
      }
      parts.push(src.slice(kept, i), src.slice(i, end).replace(/[^\r\n]/g, ' '));
      kept = end;
      next.lastIndex = end;
    }
  }
  parts.push(src.slice(kept));
  return parts.join('');
}

/** The line up to a `--` comment that is not inside a string. */
function withoutLuaComment(line: string): string {
  let quote = '';
  for (let i = 0; i < line.length - 1; i++) {
    const ch = line[i];
    if (quote) {
      if (ch === '\\') i++;
      else if (ch === quote) quote = '';
    } else if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
    } else if (ch === '-' && line[i + 1] === '-') {
      return line.slice(0, i);
    }
  }
  return line;
}

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/**
 * What the code does with one point: the call on its own line, else a call that uses its
 * variable, else what its model or name says. Only blips appear on the in-game map.
 */
export function classifyPoint(
  line: string,
  varName: string,
  model: string | undefined,
  sites: UseSite[],
  parentKey = ''
): { role: PointRole; model?: string } {
  // Comments describe intent loosely ("-- camera to view the boat"); only the code decides.
  const code = withoutLuaComment(line);
  for (const [role, re] of ROLE_CALLS) {
    if (re.test(code)) return { role, model: model ?? (role === 'blip' ? undefined : modelIn(code, true)) };
  }
  if (varName) {
    const generic = GENERIC_COORD_NAMES.has(varName.toLowerCase());
    // A specific name (SALOON_COORDS) anywhere. A generic one (coords) only as a field: as
    // npc.coords when it sits in an `npc = { ... }` table, else as any v.coords.
    const field = parentKey
      ? `\\b${escapeRegExp(parentKey)}\\s*\\.\\s*${escapeRegExp(varName)}\\b`
      : `\\.${escapeRegExp(varName)}\\b`;
    const used = new RegExp(generic ? field : `\\b${escapeRegExp(varName)}\\b`);
    for (const [role] of ROLE_CALLS) {
      const site = sites.find((s) => s.role === role && used.test(s.text));
      if (site) return { role, model: model ?? site.model };
    }
  }
  // Words of the name and the code on the line: supplyWagonSpawn -> "supply wagon spawn".
  // The table's name speaks for a generic field (npc = { coords }), not a named one (npc = { hintBox }).
  const owner = !varName || GENERIC_COORD_NAMES.has(varName.toLowerCase()) ? parentKey : '';
  const hints = `${owner} ${varName} ${code}`.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/_/g, ' ').toLowerCase();
  const as = (role: PointRole) => ({ role, model });
  if (model && PED_MODEL.test(model)) return as('ped');
  // A camera spot is where the view sits, not a thing in the world.
  if (/\bcam(?:era)?\b/.test(`${varName}`.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/_/g, ' ').toLowerCase())) {
    return as('location');
  }
  if (/\bblip/.test(hints)) return as('blip');
  if (/\b(?:npc|ped|vendor|shopkeeper|bartender|guard)/.test(hints)) return as('ped');
  // Not "train": names like trainCoords are usually a stop, not where a train is spawned.
  if (/\b(?:wagon|vehicle|coach|cart|boat)/.test(hints)) return as('vehicle');
  if (model && PROP_MODEL.test(model)) return as('prop');
  if (/\b(?:prop|object|obj)\b/.test(hints)) return as('prop');
  return as('location');
}

function safeFix(val: unknown, digits = 2): string {
  const n = Number(val);
  return (Number.isFinite(n) ? n : 0).toFixed(digits);
}

/**
 * The `local name = ` part in front of a zone.
 * When the zone is being written back over the snippet it was read from, keep whatever was in front
 * of the original call (a `local` with the user's own variable name, or nothing), so the rest of
 * their file keeps working. Otherwise use a valid variable name made from the zone name.
 */
function zoneAssignPrefix(feat: MapFeature, keepSourcePrefix: boolean): string {
  if (keepSourcePrefix && feat.source) {
    const m = feat.source.rawSnippet.match(/^\s*(local\s+[A-Za-z_]\w*\s*=\s*)/);
    return m ? m[1] : '';
  }
  return `local ${luaIdentifier(feat.kind === 'blip' ? '' : feat.name)} = `;
}

/**
 * Generate clean Lua snippet for a single feature (used for surgical in-place Update in Code!)
 *
 * Names are escaped, so nothing typed in the inspector or read from a file can end the string it is
 * written into. Pass `keepSourcePrefix` when the result replaces the feature's own source snippet.
 */
export function formatSingleFeatureForCode(
  feat: MapFeature,
  preferFormat: MapCodeFormat,
  opts: { keepSourcePrefix?: boolean } = {}
): string {
  if (feat.kind === 'blip') {
    // Written as plain numbers inside a call: keep them plain, so the call still works.
    if (feat.source && /^-?\d/.test(feat.source.rawSnippet)) {
      return `${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}`;
    }
    if (feat.source?.rawSnippet.startsWith('vector4') || feat.source?.rawSnippet.startsWith('vec4')) {
      return `vector4(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}, ${safeFix(feat.heading, 1)})`;
    }
    return `vector3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)})`;
  }

  const keepPrefix = Boolean(opts.keepSourcePrefix && feat.source);
  const name = escapeLuaString(feat.name);
  const assign = zoneAssignPrefix(feat, keepPrefix);
  // Other formats had no variable in front; keep the user's own one when replacing their snippet.
  const oxAssign = keepPrefix ? assign : '';
  const debug = feat.debugPoly ? 'true' : 'false';

  if (feat.kind === 'circle') {
    if (preferFormat === 'ox_lib') {
      return `${oxAssign}lib.zones.sphere({\n    name = '${name}',\n    coords = vec3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}),\n    radius = ${safeFix(feat.radius, 1)},\n    debug = ${debug},\n})`;
    }
    return `${assign}CircleZone:Create(vector3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}), ${safeFix(feat.radius, 1)}, {\n    name = '${name}',\n    useZ = true,\n    debugPoly = ${debug},\n})`;
  }
  if (feat.kind === 'box') {
    if (preferFormat === 'ox_lib') {
      return `${oxAssign}lib.zones.box({\n    name = '${name}',\n    coords = vec3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}),\n    size = vec3(${safeFix(feat.width, 1)}, ${safeFix(feat.length, 1)}, ${Math.max(2, (Number(feat.maxZ) || 0) - (Number(feat.minZ) || 0)).toFixed(1)}),\n    rotation = ${safeFix(feat.heading, 1)},\n    debug = ${debug},\n})`;
    }
    return `${assign}BoxZone:Create(vector3(${safeFix(feat.x)}, ${safeFix(feat.y)}, ${safeFix(feat.z)}), ${safeFix(feat.length, 1)}, ${safeFix(feat.width, 1)}, {\n    name = '${name}',\n    heading = ${safeFix(feat.heading, 1)},\n    minZ = ${safeFix(feat.minZ, 1)},\n    maxZ = ${safeFix(feat.maxZ, 1)},\n    debugPoly = ${debug},\n})`;
  }
  // PolyZone
  if (preferFormat === 'ox_lib') {
    const midZ = (((Number(feat.minZ) || 0) + (Number(feat.maxZ) || 0)) / 2).toFixed(1);
    const thick = Math.max(2, (Number(feat.maxZ) || 0) - (Number(feat.minZ) || 0)).toFixed(1);
    const pts = feat.points.map((p) => `        vec3(${safeFix(p.x)}, ${safeFix(p.y)}, ${midZ}),`).join('\n');
    return `${oxAssign}lib.zones.poly({\n    name = '${name}',\n    points = {\n${pts}\n    },\n    thickness = ${thick},\n    debug = ${debug},\n})`;
  }
  const pts = feat.points.map((p) => `    vector2(${safeFix(p.x)}, ${safeFix(p.y)}),`).join('\n');
  return `${assign}PolyZone:Create({\n${pts}\n}, {\n    name = '${name}',\n    minZ = ${safeFix(feat.minZ, 1)},\n    maxZ = ${safeFix(feat.maxZ, 1)},\n    debugPoly = ${debug},\n})`;
}

// Persistent reactive RDR3 Map & PolyZone Studio state across tab switches
export const mapStudioState = reactive({
  tileTheme: 'detailed' as TileTheme,
  activeTool: 'select' as MapTool,
  codeFormat: 'polyzone' as MapCodeFormat,
  selectedId: 'poly_val_center' as string | null,
  focusRequestId: 0,
  snap:0,
  assetRequest:0,
  placementRequest:0,
  anchorId:'' ,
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
