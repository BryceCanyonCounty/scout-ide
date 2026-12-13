import { maskLuaHashes } from '@/core/studio/cfxLua'
import { parse, type Node } from 'luaparse'
import { indexLiterals, revision } from '@/core/studio/literals'
import { describeRun, resourcePlan, type ResourcePlan, type Script, type Side } from '@/core/studio/simulation'
import { keyOf } from '@/core/editor/documents'
import type { AttachedContext, Diagnostic, ResourceInfo, SimResult } from '@/composables/useBackend'

export type EditorBuffer = { path: string; content: string; savedContent: string }
export type ProjectPart = AttachedContext & { key: string }
export type Route = { path: string; line: number; side: Side; call: string; name: string; dynamic: boolean }
export type ProjectIndex = {
  plan: ResourcePlan
  parts: ProjectPart[]
  routes: Route[]
  versions: Record<string, string>
  files: Map<string, string>
  revision: string
}
export function inScope(path: string, root: string) {
  const key = keyOf(path)
  return key === keyOf(root) || key.startsWith(keyOf(root).replace(/\/+$/, '') + '/')
}
export function absolute(root: string, relative: string) {
  const sep = root.includes('\\') ? '\\' : '/'
  return [root.replace(/[\\/]+$/, ''), ...relative.split('/')].join(sep)
}
export function statements(script: Script) {
  const nodes: Node[] = []
  try {
    parse(maskLuaHashes(script.code), {
      luaVersion: '5.3',
      ranges: true,
      comments: false,
      locations: true,
      onCreateNode: (n) => nodes.push(n),
    })
    return nodes
  } catch {
    return []
  }
}
export function routesFor(script: Script, side: Side): Route[] {
  const rows: Route[] = []
  for (const n of statements(script)) {
    if (n.type !== 'CallExpression' || n.base.type !== 'Identifier') continue
    const call = n.base.name
    if (
      !/^(?:RegisterCommand|RegisterNUICallback|RegisterNetEvent|RegisterServerEvent|AddEventHandler|Trigger(?:Client|Server)?Event|SendNUIMessage)$/.test(
        call
      )
    )
      continue
    const arg = n.arguments[0]
    const dynamic = arg?.type !== 'StringLiteral'
    const name = dynamic ? 'computed at runtime' : arg.raw.slice(1, -1)
    rows.push({ name, call, path: script.path, side, line: n.loc?.start.line ?? 1, dynamic })
  }
  return rows
}

export function versionIn(manifest: string) {
  return manifest.match(/^\s*version\s*\(?\s*["']([^'"]+)['"]/m)?.[1] ?? 'unknown'
}

export function reportLinks(routes: Route[]) {
  return routes.map((r) => {
    const label = `${r.side} ${r.path}:${r.line} · ${r.call} ${r.name}`
    if (r.dynamic) return label + ' · unresolved'
    if (!r.call.startsWith('Trigger')) return label
    const side =
      r.call === 'TriggerClientEvent' ? 'client' : r.call === 'TriggerServerEvent' ? 'server' : r.side
    const to = routes.filter(
      (t) =>
        t.name === r.name &&
        t.side === side &&
        ['RegisterNetEvent', 'AddEventHandler', 'RegisterServerEvent'].includes(t.call)
    )
    return label + ' → ' + (to.map((t) => t.path + ':' + t.line).join(', ') || 'no local receiver found')
  })
}

export function scopedRun(resource: Pick<ResourceInfo, 'path'>, result?: SimResult | null) {
  if (!result?.scope || !inScope(result.scope.root, resource.path)) return
  return describeRun(result)
}
const sensitive = /(?:password|token|secret|api[_-]?key|webhook|license|connectionstring)/i
export function safeContext(text: string) {
  return text
    .split(/\r?\n/)
    .map((s) => (sensitive.test(s) ? '[sensitive line omitted]' : s))
    .join('\n')
    .replace(/(?:steam|discord|license2?|xbl|fivem):[a-z0-9]+/gi, '[player]')
    .replace(/\b(?:[a-z]{3,8}:\/\/)?[^@\s/:]+:[^@\s/]+@[\w.-]+/gi, '[private address]')
}

export async function projectIndex(
  resource: Pick<ResourceInfo, 'name' | 'path' | 'dependencies'>,
  files: Array<{ path: string }>,
  buffers: EditorBuffer[],
  read: (path: string) => Promise<string>,
  versions: Record<string, string> = {}
): Promise<ProjectIndex> {
  const plan = await resourcePlan(resource, files, buffers, read)
  const parts: ProjectPart[] = []
  const paths = new Map<string, string>()
  const fields: string[] = [],
    routes: Route[] = [],
    unknown: string[] = []
  function add(key: string, label: string, lines: string[]) {
    if (!lines.length) return
    const body = safeContext(lines.join('\n'))
    parts.push({
      key,
      label,
      kind: 'diagnostics',
      content:
        body.length > 3400 ? body.slice(0, 3360) + '\n… partial index. Read the source for detail.' : body,
    })
  }
  const order = Object.entries(plan.scripts).map(
    ([side, scripts]) => side + ' · ' + scripts.map((s) => s.path).join(' → ')
  )
  for (const side of ['client', 'server'] as const) {
    for (const script of plan.scripts[side]) {
      if (paths.has(script.path) && routes.some((r) => r.path === script.path && r.side === side)) continue
      if (!paths.has(script.path)) {
        const index = indexLiterals(script.code)
        if (!index.parsed) unknown.push(script.path + ' uses syntax outside the literal index.')
        for (const [name, field] of index.fields) {
          if (!field || sensitive.test(name) || field.value.length > 64) continue
          const line = script.code.slice(0, field.offset).split('\n').length
          fields.push(`${name} = ${field.raw} · ${script.path}:${line}`)
        }
        paths.set(script.path, script.code)
      }
      routes.push(...routesFor(script, side))
    }
  }
  add('manifest', 'Load order', [
    'Active resource ' + resource.name + ' · ' + versionIn(plan.manifest.code) + ' · revision ' + plan.revision,
    'Dependencies ' +
      (resource.dependencies.map((k) => k + ' ' + (versions[k] ?? 'version unknown')).join(', ') ||
        'none declared'),
    ...order,
    ...plan.warnings,
    ...unknown,
    ...(plan.dirty.length ? ['Unsaved editors take precedence · ' + plan.dirty.join(', ')] : []),
  ])
  add('routes', 'Events and callbacks', reportLinks(routes))
  add('fields', 'Settings', fields)
  const schema: string[] = []
  const sql = files.filter((f) => inScope(f.path, resource.path) && f.path.endsWith('.sql'))
  for (const file of sql.slice(0, 8)) {
    try {
      const content =
        buffers.find((b) => keyOf(b.path) === keyOf(file.path) && b.content !== b.savedContent)?.content ??
        (await read(file.path))
      for (const m of content.matchAll(
        /CREATE\s+TABLE\s+(?:IF NOT EXISTS\s+)?[`"']?(\w+)[`"']?\s*\(([\s\S]*?)\)\s*(?:;|ENGINE|$)/gi
      )) {
        const columns = [...m[2].matchAll(/(?:^|,)\s*[`"]?(\w+)[`"]?\s+(\w+)/g)].map((x) => x[1] + ' ' + x[2])
        schema.push(`${file.path.slice(resource.path.length + 1)} · ${m[1]} (${columns.join(', ')})`)
      }
    } catch {
      schema.push('Could not index ' + file.path.slice(resource.path.length + 1))
    }
  }
  if (sql.length > 8) schema.push('Only the first 8 schema files were indexed.')
  add('schema', 'Tables in source', schema)
  return {
    plan,
    parts,
    versions,
    routes,
    files: paths,
    revision: revision(JSON.stringify([plan.revision, schema, versions])),
  }
}

export function evidenceParts(
  project: ProjectIndex | null,
  lastRun?: SimResult | null,
  problems?: Diagnostic[],
  live?: string
) {
  const parts: ProjectPart[] = [...(project?.parts ?? [])]
  function add(key: string, label: string, body: string) {
    if (body) parts.push({ key, kind: 'diagnostics', label, content: safeContext(body).slice(0, 4000) })
  }
  if (project) {
    const run = scopedRun(project.plan.resource, lastRun)
    if (run) add('run', 'Last F5 run', run)
  }
  if (problems?.length) add('issues', 'Open file problems', JSON.stringify(problems.slice(0, 8)))
  if (live) add('live', 'Live session', live)
  return parts
}
