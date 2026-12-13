import type { SqlColumn, SqlTableDef } from '@/components/flow/flowModel'

const types = ['INT', 'BOOLEAN', 'TIMESTAMP', 'DECIMAL(10,2)', 'VARCHAR(64)', 'VARCHAR(128)', 'TEXT', 'JSON']
const validName = (v: string) =>
  /^[A-Za-z_]\w{0,54}$/.test(v) &&
  ![
    'and',
    'break',
    'do',
    'else',
    'elseif',
    'end',
    'false',
    'for',
    'function',
    'goto',
    'if',
    'in',
    'local',
    'nil',
    'not',
    'or',
    'repeat',
    'return',
    'then',
    'true',
    'until',
    'while',
  ].includes(v)
const q = (name: string) => '`' + name + '`'
const normalize = (s: string) => s.trim().replace(/\s+/g, ' ').toLowerCase()
const usableDefault = (v?: string) =>
  !v || /^(?:null|true|false|current_timestamp(?:\(\))?|-?\d+(?:\.\d+)?|'(?:[^'\\\r\n]|'')*')$/i.test(v)
export function schemaProblems(tables: SqlTableDef[]) {
  const issues: string[] = []
  const existing = new Set<string>()
  for (const t of tables) {
    if (t.fromSource) continue
    if (
      !validName(t.name) ||
      existing.has(t.name.toLowerCase()) ||
      tables.some((o) => o.fromSource && o.name.toLowerCase() === t.name.toLowerCase())
    )
      issues.push('Choose a unique table name for ' + t.name + '. Use letters, numbers and underscores.')
    existing.add(t.name.toLowerCase())
    if (!t.columns.length) issues.push('Add a column to ' + t.name + '.')
    const names = new Set<string>()
    for (const col of t.columns) {
      const where = t.name + '.' + col.name
      if (!validName(col.name) || names.has(col.name.toLowerCase()))
        issues.push('Choose a unique column name for ' + where + '.')
      names.add(col.name.toLowerCase())
      if (!types.includes(col.type)) issues.push('Choose a supported type for ' + where + '.')
      if (
        col.autoInc &&
        (col.type !== 'INT' ||
          !col.primary ||
          t.columns.filter((c) => c.autoInc).length > 1 ||
          t.columns.find((c) => c.primary) !== col)
      )
        issues.push('Auto number requires a single integer at the start of the primary key in ' + t.name + '.')
      if (
        !usableDefault(col.defaultVal) ||
        (col.defaultVal && (col.autoInc || (col.notNull && /^null$/i.test(col.defaultVal))))
      )
        issues.push(
          'Check the default for ' + where + '. Use a number, single-quoted text or CURRENT_TIMESTAMP.'
        )
      if ((col.index || col.primary) && ['TEXT', 'JSON'].includes(col.type))
        issues.push('Choose a fixed-size field for the index on ' + where + '.')
      if (col.references) {
        const ref = col.references
        const target = tables.find((o) => o.name === ref.table)
        const other = target?.columns.find((c) => c.name === ref.column)
        if (
          !target ||
          !other ||
          !validName(ref.table) ||
          !validName(ref.column) ||
          target === t ||
          other.type !== col.type ||
          !(other.index === 'unique' || (other.primary && target.columns.filter((c) => c.primary).length === 1))
        ) {
          issues.push('Link ' + where + ' to a unique column of the same type in another table.')
        }
      }
    }
  }
  const { waiting } = dependencyOrder(tables)
  if (waiting.length)
    issues.push('Resolve circular table links between ' + waiting.map((t) => t.name).join(', ') + '.')
  return issues
}
function dependencyOrder(tables: SqlTableDef[]) {
  const waiting = tables.filter((t) => !t.fromSource)
  const ordered: SqlTableDef[] = []
  while (waiting.length) {
    const ready = waiting.findIndex((t) =>
      t.columns.every((c) => !c.references || !waiting.some((o) => o.name === c.references?.table))
    )
    if (ready === -1) break
    ordered.push(...waiting.splice(ready, 1))
  }
  return { ordered, waiting }
}
function column(c: SqlColumn) {
  return [
    q(c.name),
    c.type,
    c.notNull ? 'NOT NULL' : '',
    c.autoInc ? 'AUTO_INCREMENT' : '',
    c.defaultVal ? 'DEFAULT ' + c.defaultVal : '',
  ]
    .filter(Boolean)
    .join(' ')
}
function index(c: SqlColumn) {
  return (c.index === 'unique' ? 'UNIQUE ' : '') + 'KEY ' + q('idx_' + c.name) + ' (' + q(c.name) + ')'
}
function reference(c: SqlColumn) {
  const target = c.references!
  return (
    'FOREIGN KEY (' +
    q(c.name) +
    ') REFERENCES ' +
    q(target.table) +
    ' (' +
    q(target.column) +
    ') ON DELETE RESTRICT'
  )
}
export function tableSql(t: SqlTableDef) {
  const lines = t.columns.map(column)
  const pk = t.columns.filter((c) => c.primary).map((c) => q(c.name))
  if (pk.length) lines.push('PRIMARY KEY (' + pk.join(', ') + ')')
  lines.push(
    ...t.columns.filter((c) => c.index).map(index),
    ...t.columns.filter((c) => c.references).map(reference)
  )
  return (
    'CREATE TABLE IF NOT EXISTS ' +
    q(t.name) +
    ' (\n    ' +
    lines.join(',\n    ') +
    '\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n'
  )
}
export function installSql(tables: SqlTableDef[]) {
  const issues = schemaProblems(tables)
  if (issues.length) return issues.map((s) => '-- ' + s.replace(/[\r\n]/g, ' ')).join('\n')
  const { ordered } = dependencyOrder(tables)
  if (!ordered.length) return '-- No tables yet. Add one in the Database part and its SQL shows up here.\n'
  return (
    '-- Created by Scout IDE from the Database part. Works with oxmysql and FeatherSQL.\n\n' +
    ordered.map(tableSql).join('\n')
  )
}
export function schemaPlan(tables: SqlTableDef[], snapshot: string) {
  const issues = schemaProblems(tables)
  const changes: string[] = [],
    rollback: string[] = [],
    notes: string[] = []
  if (issues.length) return { issues, changes, rollback, notes }
  const source = new Map<string, string>()
  for (const match of snapshot.matchAll(
    /create\s+table\s+(?:if\s+not\s+exists\s+)?`?(\w+)`?\s*\(([\s\S]+?)\)\s*(?:engine|default\s+charset|;|$)/gi
  )) {
    source.set(match[1].toLowerCase(), match[2])
  }
  if (snapshot.trim() && !source.size)
    return {
      issues: ['Paste a complete CREATE TABLE statement from a test database.'],
      changes,
      rollback,
      notes,
    }
  const { ordered } = dependencyOrder(tables)
  for (const t of ordered) {
    const current = source.get(t.name.toLowerCase())
    if (!current) {
      changes.push(tableSql(t))
      rollback.unshift('RENAME TABLE ' + q(t.name) + ' TO ' + q(t.name + '_archive') + ';')
      continue
    }
    const entries = current.split(/,(?![^(]*\))/g).map(normalize)
    const declared = new Set<string>()
    for (const c of t.columns) {
      const live = entries.find(
        (s) => s.startsWith(q(c.name.toLowerCase()) + ' ') || s.startsWith(c.name.toLowerCase() + ' ')
      )
      declared.add(c.name.toLowerCase())
      if (!live) {
        if (c.primary || (c.notNull && !c.defaultVal) || c.autoInc)
          notes.push('Backfill ' + t.name + '.' + c.name + ' manually before making it required.')
        else {
          changes.push('ALTER TABLE ' + q(t.name) + ' ADD COLUMN ' + column(c) + ';')
          rollback.unshift(
            '-- After exporting values, review ALTER TABLE ' + q(t.name) + ' DROP COLUMN ' + q(c.name) + ';'
          )
        }
      } else if (live.replaceAll('`', '') !== normalize(column(c)).replaceAll('`', ''))
        notes.push(
          'Review the changed definition of ' + t.name + '.' + c.name + '. Existing values are preserved.'
        )
      if (c.index && !entries.includes(normalize(index(c)))) {
        if (
          !live &&
          !changes.some((s) => s.startsWith('ALTER TABLE ' + q(t.name) + ' ADD COLUMN ' + q(c.name) + ' '))
        )
          continue
        changes.push('ALTER TABLE ' + q(t.name) + ' ADD ' + index(c) + ';')
        rollback.unshift('ALTER TABLE ' + q(t.name) + ' DROP INDEX ' + q('idx_' + c.name) + ';')
      }
      if (c.references && !entries.includes(normalize(reference(c))))
        notes.push('Check for missing parent rows and review ' + reference(c) + '.')
    }
    for (const entry of entries) {
      const name = entry.match(/^`(\w+)` /)?.[1]
      if (name && !declared.has(name)) notes.push('Keep existing ' + t.name + '.' + name + '.')
    }
  }
  return { issues, changes, rollback, notes }
}
