import { parse, type Expression, type TableConstructorExpression } from 'luaparse'

export type ItemOption = { item: string; label: string; path: string; line: number }
export type InventoryScan = { items: ItemOption[]; sources: string[]; skipped: string[]; partial: boolean }
const valid = /^[a-z0-9_][a-z0-9_.-]{0,63}$/i

function readString(v: Expression) {
  if (v.type !== 'StringLiteral' || !/^(["'])(?:[^\\\r\n]|\\['"\\])*\1$/.test(v.raw)) return
  return v.raw.slice(1, -1).replace(/\\(["'\\])/g, '$1')
}
function literalItems(path: string, text: string): ItemOption[] {
  const items: ItemOption[] = []
  function record(table: TableConstructorExpression, key?: string) {
    const values = new Map<string, string>()
    for (const f of table.fields) {
      const name =
        f.type === 'TableKeyString' ? f.key.name : f.type === 'TableKey' ? readString(f.key) : undefined
      const value = readString(f.value)
      if (value && name) values.set(name, value)
    }
    const item = values.get('name') ?? values.get('item') ?? key
    const label = values.get('label') ?? values.get('displayName') ?? key
    if (
      item &&
      label &&
      valid.test(item) &&
      label.length <= 150 &&
      (!key || values.has('label') || values.has('name') || values.has('item'))
    )
      items.push({ item, label, path, line: table.loc?.start.line ?? 1 })
  }
  function entries(value: Expression) {
    if (value.type !== 'TableConstructorExpression') return
    for (const f of value.fields) {
      if (f.value.type !== 'TableConstructorExpression') continue
      const id =
        f.type === 'TableKeyString' ? f.key.name : f.type === 'TableKey' ? readString(f.key) : undefined
      record(f.value, id)
    }
  }
  const ast = parse(text, { locations: true, luaVersion: '5.3', comments: false })
  for (const stmt of ast.body) {
    if (stmt.type === 'ReturnStatement' && stmt.arguments[0]) entries(stmt.arguments[0])
    if (stmt.type !== 'AssignmentStatement' && stmt.type !== 'LocalStatement') continue
    stmt.variables.forEach((name, i) => {
      const id =
        name.type === 'Identifier' ? name.name : name.type === 'MemberExpression' ? name.identifier.name : ''
      if (/^(?:shared)?items(?:list)?$/i.test(id) && stmt.init[i]) entries(stmt.init[i])
    })
  }
  return items
}

// Only accept literal fields in an explicitly named INSERT … (item, label, …) VALUES …
// MySQL expressions, inferred column positions and unrelated data are never evaluated.
function sqlItems(path: string, text: string) {
  const items: ItemOption[] = []
  const tokens: { value: string; quoted: boolean; line: number }[] = []
  let line = 1
  const syntax =
    /--[^\n]*|#[^\n]*|\/\*[\s\S]*?\*\/|`[^`\n]*`|'(?:''|\\.|[^'\\])*'|"(?:""|\\.|[^"\\])*"|[a-zA-Z0-9_-]+|\n|[^\s]/g
  for (const m of text.matchAll(syntax)) {
    const t = m[0]
    const start = line
    line += t.match(/\n/g)?.length ?? 0
    if (/^(?:--|#|\/\*|\n)/.test(t)) continue
    const quoted = t[0] === "'" || t[0] === '"'
    const value = quoted
      ? t
          .slice(1, -1)
          .replace(/''/g, "'")
          .replace(/""/g, '"')
          .replace(/\\(['"\\])/g, '$1')
      : t.replaceAll('`', '').toLowerCase()
    tokens.push({ value, quoted, line: start })
    if (tokens.length > 250000) throw new Error('Too many SQL values')
  }
  let pos = 0
  function take(token: string) {
    if (!tokens[pos]?.quoted && tokens[pos]?.value === token) {
      pos++
      return true
    }
    return false
  }
  function group() {
    if (!take('(')) return
    const entries = []
    do {
      if (pos >= tokens.length) return
      entries.push(tokens[pos++])
    } while (take(','))
    return take(')') ? entries : undefined
  }
  while (pos < tokens.length) {
    if (!take('insert')) {
      pos++
      continue
    }
    take('ignore')
    if (!take('into') || !take('items')) continue
    const columns = group()
    if (!columns || columns.some((c) => c.quoted) || !take('values')) continue
    const key = columns.findIndex((c) => c.value === 'item' || c.value === 'name')
    const title = columns.findIndex((c) => c.value === 'label')
    if (key < 0 || title < 0) continue
    do {
      const row = group()
      if (!row || row.length !== columns.length) break
      if (row[key].quoted && row[title].quoted && valid.test(row[key].value) && row[title].value.length <= 150)
        items.push({ item: row[key].value, label: row[title].value, path, line: row[key].line })
    } while (take(','))
  }
  return items
}
export function parseItemList(path: string, text: string) {
  if (text.length > 2_000_000) throw new Error('Inventory source exceeds 2 MB')
  return /\.sql$/i.test(path) ? sqlItems(path, text) : literalItems(path, text)
}

export async function scanItems(
  files: { name: string; path: string }[],
  read: (path: string) => Promise<string>
): Promise<InventoryScan> {
  const candidates = files
    .filter(
      (f) =>
        /^(?:shared[._-]?)?items?(?:[._-]list)?\.lua$|\.sql$/i.test(f.name) &&
        !/(?:^|[\\/])(?:\.scout|node_modules|cache|\.git|vendor|_scout_releases)(?:[\\/]|$)/i.test(f.path)
    )
    .sort((a, b) => Number(/items?/i.test(b.name)) - Number(/items?/i.test(a.name)))
  const result: InventoryScan = {
    items: [],
    sources: [],
    skipped: [],
    partial: candidates.length > 120 || files.length >= 20000,
  }
  let bytes = 0
  for (const f of candidates.slice(0, 120)) {
    try {
      const data = await read(f.path)
      bytes += data.length
      if (bytes > 12_000_000) {
        result.partial = true
        break
      }
      const items = parseItemList(f.path, data)
      if (items.length) result.sources.push(f.path)
      result.items.push(...items)
      if (result.items.length >= 15000) {
        result.partial = true
        break
      }
    } catch {
      result.skipped.push(f.path)
      result.partial = true
    }
  }
  result.items.sort((a, b) => a.label.localeCompare(b.label) || a.item.localeCompare(b.item))
  return result
}
