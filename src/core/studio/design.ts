import { FLOW_NODE_CATALOG, type FlowNode, type FlowEdge, type SqlTableDef } from '@/components/flow/flowModel'
import type { MapFeature } from '@/components/map/mapStudioModel'
import type { NuiWidget } from '@/components/nui/nuiDesignerModel'
import type { PromptItem } from '@/composables/useResourceProject'
import { isDriver } from './drivers'
import { isInteraction, type Interaction } from './interaction'
import { isPrompt } from './promptLinks'

interface SavedDesign {
  version: 1
  layout?: 'full' | 'scout'
  identity?: Record<string, unknown>
  activity?: Interaction | null
  logic: { nodes: FlowNode[]; edges: FlowEdge[] }
  prompts: { title?: string; style?: 'native' | 'bcc' | 'kibook'; items: PromptItem[] }
  database: { tables: SqlTableDef[] }
  interface: { widgets: NuiWidget[] }
  map: { features: MapFeature[] }
  written?: Record<string, string>
}

type Obj = Record<string, unknown>
const record = (v: unknown): v is Obj => v !== null && typeof v === 'object' && !Array.isArray(v)
const text = (v: unknown): v is string => typeof v === 'string'
const texts = (o: Obj, ...keys: string[]) => keys.every((k) => text(o[k]))
const optionalText = (o: Obj, ...keys: string[]) => keys.every((k) => o[k] === undefined || text(o[k]))
const one = (v: unknown, ...values: string[]) => text(v) && values.includes(v)
const bool = (o: Obj, ...keys: string[]) => keys.every((k) => o[k] === undefined || typeof o[k] === 'boolean')
const mapOf = (v: unknown, check: (item: unknown) => boolean) => record(v) && Object.values(v).every(check)
const numeric =
  (draft: boolean) =>
  (o: Obj, ...keys: string[]) =>
    keys.every((k) => Number.isFinite(o[k]) || (draft && o[k] === ''))
function list(v: unknown, check: (o: Obj) => boolean) {
  if (!Array.isArray(v)) return false
  const used = new Set<string>()
  for (const item of v) {
    if (!record(item) || !text(item.id) || !item.id || used.has(item.id) || !check(item)) return false
    used.add(item.id)
  }
  return true
}

function source(s: unknown, kind: 'map' | 'logic') {
  if (s === undefined) return true
  if (
    !record(s) ||
    !texts(s, 'filePath', 'fileName') ||
    !optionalText(s, 'revision', 'amountReference') ||
    (s.baseline !== undefined && !mapOf(s.baseline, text))
  )
    return false
  const literal = (a: unknown) =>
    record(a) &&
    texts(a, 'raw', 'value') &&
    Number.isSafeInteger(a.offset) &&
    optionalText(a, 'filePath', 'reference', 'revision') &&
    (a.line === undefined || Number.isSafeInteger(a.line))
  if (kind === 'logic')
    return Number.isSafeInteger(s.line) && (s.anchors === undefined || mapOf(s.anchors, literal))
  return (
    text(s.rawSnippet) &&
    Number.isSafeInteger(s.startLine) &&
    Number.isSafeInteger(s.endLine) &&
    (s.fields === undefined || mapOf(s.fields, literal)) &&
    ['start', 'ordinal'].every((k) => s[k] === undefined || Number.isSafeInteger(s[k]))
  )
}

function place(p: Obj, draft: boolean) {
  const numbers = numeric(draft)
  if (
    !text(p.color) ||
    !optionalText(p, 'group', 'model', 'anchorId') ||
    !bool(p, 'debugPoly', 'freeze') ||
    (p.events !== undefined && (!record(p.events) || !optionalText(p.events, 'enter', 'exit', 'interact'))) ||
    !source(p.source, 'map')
  )
    return false
  if (p.kind === 'polyzone')
    return (
      text(p.name) &&
      numbers(p, 'minZ', 'maxZ') &&
      Array.isArray(p.points) &&
      p.points.every((pt) => record(pt) && numbers(pt, 'x', 'y'))
    )
  if (!numbers(p, 'x', 'y', 'z')) return false
  if (p.kind === 'blip')
    return (
      texts(p, 'label', 'sprite') &&
      numbers(p, 'heading') &&
      (p.role === undefined || one(p.role, 'blip', 'ped', 'prop', 'vehicle', 'location')) &&
      (p.elevation === undefined || one(p.elevation, 'estimate', 'manual', 'live')) &&
      (p.cleanup === undefined || one(p.cleanup, 'stop', 'leave')) &&
      ['radius', 'streamDistance'].every((k) => p[k] === undefined || numbers(p, k))
    )
  return (
    text(p.name) &&
    (p.kind === 'circle'
      ? numbers(p, 'radius')
      : p.kind === 'box' && numbers(p, 'width', 'length', 'heading', 'minZ', 'maxZ'))
  )
}

function node(n: Obj) {
  if (
    !texts(n, 'title', 'subtitle') ||
    !one(n.side, 'client', 'server') ||
    !numeric(false)(n, 'x', 'y') ||
    !FLOW_NODE_CATALOG.some((entry) => entry.kind === n.kind && entry.category === n.category) ||
    !source(n.source, 'logic') ||
    !record(n.config)
  )
    return false
  // Vue number inputs also coerce v-model without an explicit .number.
  for (const [key, value] of Object.entries(n.config)) {
    if (text(value)) continue
    if (!one(key, 'amount', 'count', 'distance', 'holdMs', 'limit') || !Number.isFinite(value)) return false
    n.config[key] = String(value)
  }
  return true
}

function table(t: Obj) {
  return (
    texts(t, 'name', 'description') &&
    bool(t, 'fromSource') &&
    list(
      t.columns,
      (c) =>
        texts(c, 'name', 'type') &&
        bool(c, 'primary', 'autoInc', 'notNull') &&
        optionalText(c, 'defaultVal') &&
        (c.index === undefined || one(c.index, '', 'normal', 'unique')) &&
        (c.references === undefined || (record(c.references) && texts(c.references, 'table', 'column')))
    )
  )
}

function widget(w: Obj, draft: boolean) {
  return (
    one(w.type, 'panel', 'heading', 'text', 'button', 'progress', 'input', 'badge', 'divider') &&
    texts(w, 'name', 'text', 'color', 'bg', 'borderColor') &&
    numeric(draft)(w, 'x', 'y', 'w', 'h', 'z', 'fontSize', 'borderWidth', 'radius', 'opacity') &&
    one(w.font, 'serif', 'slab', 'sans', 'mono') &&
    one(w.fontWeight, '400', '600', '700') &&
    one(w.textAlign, 'left', 'center', 'right') &&
    one(w.shadow, 'none', 'soft', 'frontier') &&
    (w.pinX === undefined || one(w.pinX, 'left', 'center', 'right')) &&
    (w.pinY === undefined || one(w.pinY, 'top', 'center', 'bottom')) &&
    optionalText(
      w,
      'callbackName',
      'callbackPayload',
      'dataBindKey',
      'placeholder',
      'groupId',
      'accentColor'
    ) &&
    (w.progressValue === undefined || numeric(draft)(w, 'progressValue')) &&
    (w.translations === undefined || mapOf(w.translations, text))
  )
}

// Validate the complete parsed object before assigning any of the Vue refs.
// Keep incomplete input in a recovered draft. Export checks enforce ranges.
function supported(d: unknown, draft: boolean): d is SavedDesign {
  if (!record(d) || d.version !== 1 || (d.layout !== undefined && !one(d.layout, 'full', 'scout'))) return false
  if (d.identity !== undefined) {
    const id = d.identity
    if (
      !record(id) ||
      !optionalText(id, 'author', 'description') ||
      !bool(id, 'includeMap', 'includeFlowSql', 'includeNui', 'includePrompts') ||
      (id.framework !== undefined && !one(id.framework, 'vorp', 'rsg', 'feather', 'bcc', 'standalone')) ||
      (id.dbDriver !== undefined && !isDriver(id.dbDriver))
    )
      return false
  }
  return (
    (d.written === undefined || mapOf(d.written, text)) &&
    (d.activity == null || isInteraction(d.activity)) &&
    record(d.logic) &&
    list(d.logic.nodes, node) &&
    list(
      d.logic.edges,
      (e) => texts(e, 'from', 'to') && (e.branch === undefined || one(e.branch, 'empty', 'rows'))
    ) &&
    record(d.database) &&
    list(d.database.tables, table) &&
    record(d.map) &&
    list(d.map.features, (p) => place(p, draft)) &&
    record(d.interface) &&
    list(d.interface.widgets, (w) => widget(w, draft)) &&
    record(d.prompts) &&
    optionalText(d.prompts, 'title') &&
    (d.prompts.style === undefined || one(d.prompts.style, 'native', 'bcc', 'kibook')) &&
    list(d.prompts.items, (p) => isPrompt(p) || (draft && p.holdMs === '' && isPrompt({ ...p, holdMs: 0 })))
  )
}

export function parseStudioDesign(raw: string, draft = false) {
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  return supported(parsed, draft) ? parsed : null
}
