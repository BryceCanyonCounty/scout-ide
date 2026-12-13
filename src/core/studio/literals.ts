import { maskLuaHashes } from './cfxLua'
import { parse, type Expression, type Node, type TableConstructorExpression } from 'luaparse'

// The parser adds offsets at runtime with ranges:true. Upstream declares locations only.
declare module 'luaparse/lib/ast' {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars -- must match the parser's generic declaration
  interface Base<TType extends string> {
    range?: [number, number]
  }
}
export interface Literal {
  offset: number
  raw: string
  value: string
}

export interface LuaFile {
  name: string
  path: string
  content: string
}

export function revision(text: string): string {
  let a = 2166136261,
    b = 5381
  for (let i = 0; i < text.length; i++) {
    a = Math.imul(a ^ text.charCodeAt(i), 16777619)
    b = Math.imul(b, 33) ^ text.charCodeAt(i)
  }
  return [text.length, a >>> 0, b >>> 0].join('.')
}

function identifier(n: Expression): string | undefined {
  if (n.type === 'Identifier') return n.name
  if (n.type !== 'MemberExpression' || n.indexer !== '.') return
  const base = identifier(n.base)
  if (base) return base + '.' + n.identifier.name
}

function numberValue(n: Expression) {
  if (n.type === 'NumericLiteral') return n.value
  if (n.type === 'UnaryExpression' && n.operator === '-' && n.argument.type === 'NumericLiteral')
    return -n.argument.value
}

function literal(text: string, node?: Expression): Literal | undefined {
  if (!node?.range) return
  const [offset, end] = node.range
  const raw = text.slice(offset, end)
  if (node.type === 'StringLiteral') {
    if (!/^(['"])(?:[^\r\n\\]|\\['"\\])*\1$/.test(raw)) return
    return { offset, raw, value: raw.slice(1, -1).replace(/\\(['"\\])/g, '$1') }
  }
  if (node.type === 'BooleanLiteral') return { offset, raw, value: String(node.value) }
  const number = numberValue(node)
  if (number !== undefined && Number.isFinite(number)) return { offset, raw, value: String(number) }
}

export interface LiteralIndex {
  fields: Map<string, Literal | null>
  points: Map<number, Record<string, Literal>>
  zones: Map<number, Record<string, Literal>>
  numbers: Map<number, Literal>
  parsed: boolean
}

function keyed(table: TableConstructorExpression, name: string) {
  const fields = table.fields.filter((f) => f.type === 'TableKeyString' && f.key.name === name)
  return fields.length === 1 ? fields[0].value : undefined
}

/** Index only unambiguous literal assignments. Never evaluate a resource to discover its settings. */
export function indexLiterals(text: string): LiteralIndex {
  const fields = new Map<string, Literal | null>()
  const points = new Map<number, Record<string, Literal>>()
  const nodes: Node[] = []
  const zones = new Map<number, Record<string, Literal>>()
  const numbers = new Map<number, Literal>()
  const root = { fields, points, zones, numbers, parsed: false }
  try {
    const chunk = parse(maskLuaHashes(text), {
      luaVersion: '5.3',
      ranges: true,
      comments: false,
      scope: true,
      onCreateNode: (n) => nodes.push(n),
    })
    const bind = (path: string, value: Expression) => {
      if (value.type === 'TableConstructorExpression') {
        for (const f of value.fields) if (f.type === 'TableKeyString') bind(path + '.' + f.key.name, f.value)
      }
      fields.set(path, fields.has(path) ? null : (literal(text, value) ?? null))
    }
    for (const stmt of chunk.body) {
      if (stmt.type !== 'AssignmentStatement') continue
      stmt.variables.forEach((key, i) => {
        const path = identifier(key)
        if (path && stmt.init[i]) bind(path, stmt.init[i])
      })
    }
    // luaparse reports children before their enclosing table.
    for (const node of nodes) {
      if (node.type === 'NumericLiteral' || node.type === 'UnaryExpression') {
        const span = literal(text, node)
        if (span) numbers.set(span.offset, span)
      }
      if (node.type === 'CallExpression' && node.range) {
        const zone = /^(CircleZone|BoxZone|PolyZone)\s*:\s*Create\b/.exec(
          text.slice(node.range[0], node.range[0] + 40)
        )
        if (zone) {
          const args = node.arguments
          const props = args.at(-1)
          const group: Record<string, Literal> = {}
          const set = (k: string, a?: Expression) => {
            const span = literal(text, a)
            if (span) group[k] = span
          }
          if (props?.type === 'TableConstructorExpression') {
            for (const key of ['name', 'heading', 'minZ', 'maxZ', 'debugPoly']) set(key, keyed(props, key))
          }
          const pos = args[0]
          if (pos?.type === 'CallExpression') pos.arguments.forEach((a, n) => set(['x', 'y', 'z'][n], a))
          if (pos?.type === 'TableConstructorExpression')
            pos.fields.forEach((field, i) => {
              if (field.value.type === 'CallExpression')
                field.value.arguments.forEach((a, n) => set('points.' + i + '.' + (n ? 'y' : 'x'), a))
            })
          if (zone[1] === 'CircleZone') set('radius', args[1])
          if (zone[1] === 'BoxZone') {
            set('length', args[1])
            set('width', args[2])
          }
          zones.set(node.range[0], group)
          continue
        }
        const name = identifier(node.base)
        if (!name || !/^vec(?:tor)?[34]$/.test(name)) continue
        const pos: Record<string, Literal> = {}
        node.arguments.forEach((arg, j) => {
          const span = literal(text, arg)
          if (span && numberValue(arg) !== undefined) pos[['x', 'y', 'z', 'heading'][j]] = span
        })
        if (pos.x && pos.y && pos.z) points.set(node.range[0], pos)
      }
      if (node.type !== 'TableConstructorExpression') continue
      const coords = node.fields.filter((f) => f.value.range && points.has(f.value.range[0]))
      if (coords.length !== 1) continue
      const point = points.get(coords[0].value.range![0])!
      for (const k of ['name', 'label', 'radius', 'heading', 'sprite']) {
        const value = literal(text, keyed(node, k))
        if (!value) continue
        const key = k === 'name' ? 'label' : k
        if (key === 'heading' && point.heading) continue
        if (
          key === 'radius' || key === 'heading' ? !Number.isFinite(Number(value.raw)) : !/^['"]/.test(value.raw)
        )
          continue
        point[key] = value
      }
    }
    root.parsed = true
  } catch {
    // Lua extensions and incomplete buffers are visible but cannot authorize source edits.
    points.clear()
    fields.clear()
    zones.clear()
    numbers.clear()
  }
  return root
}

export type SourceChange = { field: Literal; next: string }
/** One pass in reverse range order. Equal edits to a shared field coalesce. */
export function applyLiterals(source: string, changes: SourceChange[]) {
  let text = source
  let previous: SourceChange | undefined
  for (const change of changes.slice().sort((a, b) => b.field.offset - a.field.offset)) {
    const {
      field: { offset, raw },
      next,
    } = change
    if (previous && previous.field.offset === offset && previous.field.raw === raw && previous.next === next)
      continue
    if (
      offset < 0 ||
      !raw ||
      !source.startsWith(raw, offset) ||
      (previous && offset + raw.length > previous.field.offset)
    )
      throw new Error('This field changed or overlaps another edit. Reopen the resource and review the source.')
    text = text.slice(0, offset) + next + text.slice(offset + raw.length)
    previous = change
  }
  return text
}
