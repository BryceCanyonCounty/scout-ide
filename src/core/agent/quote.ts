import { indexLiterals, applyLiterals, revision, type Literal } from '@/core/studio/literals'
import type { FileEdit, SimResult } from '@/composables/useBackend'
import { actionOutput, type Scenario, type Side, type Script } from '@/core/studio/simulation'
import { absolute, statements, type ProjectIndex } from './project'

export type Run = (name: string, scenario: Scenario) => Promise<SimResult>
export type QuoteRequest =
  | { kind: 'price'; product: string; price: number; from?: number }
  | { kind: 'boundary' }
export type Proof = {
  revision: string
  source: string
  appliedTo: string[]
  title: string
  detail: string
  edits: FileEdit[]
  results: { label: string; observed: string; passed: boolean }[]
  verified: boolean
}

export function readPriceChange(text: string) {
  if (
    /\b(?:don['’]?t|do not|never|without)\s+(?:edit|write|change|modify|update|touch|lower|raise)|\b(?:explain|why|how (?:can|do|would)|pretend|instead of|if I|hypothetical)\b/i.test(
      text
    )
  )
    return
  const m = text.match(
    /\b(?:change|set|make|raise|lower|update|price)\s+(?:the\s+)?(?:price\s+(?:of|for)\s+)?["']?([a-z][\w-]*(?:[ \t]+[a-z][\w-]*){0,4}?)(?:['’]s)?["']?(?:\s+price)?(?:\s+from\s+\$?(\d+))?\s+(?:to\s+|cost\s+|at\s+)?\$?(\d+)(?![\d.,]\d|\d)/i
  )
  if (!m || /\b(?:and|then|fix|check|test|verify|exactly|comparison|smallest|accept|allow)\b/i.test(m[1]))
    return
  if (m[1].includes(' ') && !/(?:["']|\b(?:to|from|price|cost|at)\b)/i.test(m[0])) return
  if (/^\s*,\s*-?\d/.test(text.slice((m.index ?? 0) + m[0].length))) return
  if (Number(m[3]) < 1 || Number(m[3]) > 100000000) return
  return {
    kind: 'price' as const,
    product: m[1].toLowerCase().replace(/[ \t]+/g, ' '),
    price: Number(m[3]),
    from: m[2] ? Number(m[2]) : undefined,
  }
}
export function quoteIntent(text: string): QuoteRequest | undefined {
  const price = readPriceChange(text)
  if (price) return price
  if (
    /\b(exact(?:ly)?|equal|just enough|same amount)\b/i.test(text) &&
    /\b(fix|repair|correct|accept|allow|change)\b/i.test(text) &&
    !/\b(?:don['’]?t|do not|never|without)\s+(?:edit|write|change|modify|touch|fix)/i.test(text)
  )
    return { kind: 'boundary' }
}

function quoteContract(project: ProjectIndex, product?: string) {
  const { scripts } = project.plan
  const results = []
  for (const shared of scripts.server) {
    if (!scripts.client.some((s) => s.path === shared.path)) continue
    const fields = indexLiterals(shared.code).fields
    for (const [path, field] of fields) {
      const name = path.split('.').at(-1)!
      if (
        (product && name.toLowerCase() !== product) ||
        !field ||
        !/^\d+$/.test(field.raw) ||
        !Number.isSafeInteger(+field.raw) ||
        +field.raw < 1
      )
        continue
      if (!/^[a-zA-Z_]\w*(\.[a-zA-Z_]\w*)+$/.test(path)) continue
      const readers = scripts.server.filter(
        (s) => s.path !== shared.path && new RegExp('\\b' + path.replaceAll('.', '\\.') + '\\b').test(s.code)
      )
      if (readers.length !== 1) continue
      const server = readers[0]
      const srv = project.routes.filter((r) => r.path === server.path && !r.dynamic && r.side === 'server')
      const inbound = srv.filter((r) =>
        ['RegisterNetEvent', 'RegisterServerEvent', 'AddEventHandler'].includes(r.call)
      )
      const replies = srv.filter((r) => r.call === 'TriggerClientEvent')
      if (new Set(inbound.map((r) => r.name)).size !== 1 || replies.length !== 1) continue
      const callers = project.routes.filter(
        (r) => r.side === 'client' && r.call === 'TriggerServerEvent' && r.name === inbound[0].name
      )
      if (callers.length !== 1) continue
      const client = scripts.client.find((f) => f.path === callers[0].path)!
      const commands = project.routes.filter(
        (r) => r.path === client.path && r.call === 'RegisterCommand' && !r.dynamic
      )
      if (commands.length !== 1) continue
      results.push({
        field,
        name,
        path,
        server,
        shared,
        client,
        fields,
        command: commands[0].name,
        event: inbound[0].name,
        reply: replies[0].name,
      })
    }
  }
  return results.length === 1 ? results[0] : undefined
}

function spanAt(source: string, range: [number, number]): Literal {
  const raw = source.slice(...range)
  return { offset: range[0], raw, value: raw }
}

function updateLabel(client: Script, name: string, path: string, price: number) {
  // Only join ordinary string literals at a unique named price. Never match comments or format strings.
  const occurrences = []
  for (const node of statements(client)) {
    if (node.type !== 'StringLiteral' || !node.range) continue
    const literal = spanAt(client.code, node.range)
    if (!/^(['"])[^\\\r\n%]*\1$/.test(literal.raw)) continue
    const re = new RegExp('\\b' + name + '\\b\\s*(?::|costs|is|=)?\\s*\\$\\s*(\\d+)(?![\\d.])', 'ig')
    for (const match of literal.raw.matchAll(re)) {
      const at = match.index! + match[0].length - match[1].length
      const quote = literal.raw[0]
      const prefix = literal.raw.slice(0, at) + quote
      const rest = literal.raw.slice(at + match[1].length, -1)
      const next = prefix + ' .. ' + path + (rest ? ' .. ' + quote + rest + quote : '')
      occurrences.push({ field: literal, next })
    }
  }
  if (!occurrences.length && client.code.includes(path)) return client.code
  if (occurrences.length !== 1)
    throw new Error(
      'I could not isolate one price label for ' + name + '. Select the button or its display text first.'
    )
  if (!Number.isInteger(price)) throw new Error('Use whole dollars for this quote.')
  return applyLiterals(client.code, occurrences)
}
function compareRule(server: Script) {
  const found = statements(server).filter(
    (n) =>
      n.type === 'BinaryExpression' &&
      ['>', '>='].includes(n.operator) &&
      n.left.type === 'Identifier' &&
      /^(?:balance|cash|wallet|funds|money)$/i.test(n.left.name) &&
      n.right.type === 'Identifier' &&
      /^(?:cost|price|fee|amount)$/i.test(n.right.name)
  )
  if (found.length !== 1 || !found[0].range) return
  return spanAt(server.code, found[0].range)
}

function withWallet(s: Script, balance: number) {
  const fields = statements(s).flatMap((n) =>
    n.type === 'LocalStatement' &&
    n.variables.length === 1 &&
    /^(?:previewBalance|testBalance|mockCash)$/i.test(n.variables[0].name) &&
    n.init.length === 1 &&
    n.init[0].type === 'NumericLiteral' &&
    n.init[0].range
      ? [spanAt(s.code, n.init[0].range)]
      : []
  )
  if (fields.length > 1) throw new Error('Multiple test wallets. Choose the quote to test.')
  return fields.length
    ? { script: { ...s, code: applyLiterals(s.code, [{ field: fields[0], next: String(balance) }]) }, args: [] }
    : { script: s, args: [balance] }
}

export async function proveQuote(
  project: ProjectIndex,
  request: QuoteRequest,
  run: Run
): Promise<Proof | undefined> {
  const c = quoteContract(project, request.kind === 'price' ? request.product : undefined)
  if (!c) return
  const current = Number(c.field.raw)
  const desired = request.kind === 'price' ? request.price : current
  const { plan } = project
  const explicit = compareRule(c.server)
  if (!explicit) return
  const changes = new Map<string, string>()
  const root = plan.resource.path
  if (request.kind === 'price') {
    if (request.from !== undefined && request.from !== current && desired !== current)
      throw new Error(c.path + ' is $' + current + ' now. Check the price before changing it.')
    changes.set(c.shared.path, applyLiterals(c.shared.code, [{ field: c.field, next: String(desired) }]))
    changes.set(c.client.path, updateLabel(c.client, c.name, c.path, desired))
  } else {
    changes.set(
      c.server.path,
      applyLiterals(c.server.code, [{ field: explicit, next: explicit.raw.replace(/>(?!=)/, '>=') }])
    )
  }
  const edits: FileEdit[] = []
  for (const [name, content] of changes) {
    const expected = project.files.get(name)!
    if (content !== expected) edits.push({ path: absolute(root, name), expected, content })
  }
  const stage = (side: Side) => plan.scripts[side].map((s) => ({ ...s, code: changes.get(s.path) ?? s.code }))
  const results: Proof['results'] = []
  const response = await run(plan.resource.name, {
    side: 'client',
    scripts: stage('client'),
    actions: [{ kind: 'command', name: c.command, args: [], expect: [] }],
  })
  const output = actionOutput(response, 'client')
  const label = output
    .filter((o) => o.kind === 'print')
    .map((o) => o.args.join(' '))
    .join(' ')
  const display = (price: number) =>
    new RegExp('\\b' + c.name + '\\b\\s*(?::|costs|is|=)?\\s*\\$\\s*' + price + '(?![\\d.])', 'i')
  const sent = output.filter((o) => o.kind === 'server' && o.name === c.event)
  results.push({
    label: '/' + c.command,
    observed: response.error || label || 'No printed label',
    passed: response.ok && sent.length === 1 && display(desired).test(label),
  })
  const settings = changes.get(c.shared.path) ?? c.shared.code
  const fields = indexLiterals(settings).fields
  if (request.kind === 'price') {
    // Prove that the label and server follow a later edit. Don't stage the probe itself.
    const probe = desired === 100000000 ? desired - 1 : desired + 1
    const field = fields.get(c.path)
    if (!field) throw new Error('The price no longer has a single source. Reopen the shared settings.')
    const config = applyLiterals(settings, [{ field, next: String(probe) }])
    const fixture = (side: Side) =>
      stage(side).map((s) => (s.path === c.shared.path ? { ...s, code: config } : s))
    const menu = await run(plan.resource.name, {
      side: 'client',
      scripts: fixture('client'),
      actions: [{ kind: 'command', name: c.command, expect: [] }],
    })
    const shown = actionOutput(menu, 'client')
      .filter((o) => o.kind === 'print')
      .map((o) => o.args.join(' '))
      .join(' ')
    const server = fixture('server')
    const { script, args } = withWallet(server.find((f) => f.path === c.server.path)!, probe + 1)
    const order = await run(plan.resource.name, {
      side: 'server',
      scripts: server.map((s) => (s.path === script.path ? script : s)),
      actions: [{ kind: 'event', name: c.event, args, expect: [] }],
      player: 7,
    })
    const returned = actionOutput(order, 'server').filter((o) => o.kind === 'client' && o.name === c.reply)
    const matches = display(probe).test(shown)
    results.push({
      label: 'Temporary $' + probe + ' setting · simulation only',
      observed:
        menu.error ||
        order.error ||
        'Display ' +
          (matches ? '$' + probe : 'did not follow') +
          ' · quoted $' +
          String(returned[0]?.args[2] ?? '?'),
      passed:
        menu.ok &&
        order.ok &&
        matches &&
        returned.length === 1 &&
        returned[0].args[0] === 7 &&
        returned[0].args[1] === true &&
        returned[0].args[2] === probe,
    })
  }
  const others = [...c.fields].filter(([k, v]) => k !== c.path && v)
  const same = others.every(([k, v]) => fields.get(k)?.raw === v!.raw)
  if (others.length)
    results.push({
      label: 'Other settings',
      observed: same
        ? others
            .slice(0, 6)
            .map(([k, v]) => k + ' = ' + v!.raw)
            .join(', ')
        : 'An unrelated setting changed',
      passed: same,
    })
  for (const amount of [desired - 1, desired, desired + 1]) {
    const staged = stage('server')
    const { script, args } = withWallet(staged.find((f) => f.path === c.server.path)!, amount)
    const answer = await run(plan.resource.name, {
      side: 'server',
      scripts: staged.map((f) => (f.path === script.path ? script : f)),
      actions: [{ kind: 'event', name: c.event, args, expect: [] }],
      player: 7,
    })
    const replies = actionOutput(answer, 'server').filter((o) => o.kind === 'client' && o.name === c.reply)
    const [to, allowed, price] = replies[0]?.args ?? []
    const expected =
      request.kind === 'boundary' || explicit.raw.includes('>=') ? amount >= desired : amount > desired
    const passed =
      answer.ok &&
      replies.length === 1 &&
      replies[0].args.length === 3 &&
      to === 7 &&
      allowed === expected &&
      price === desired
    const decision = typeof allowed !== 'boolean' ? 'invalid decision' : allowed ? 'accepted' : 'declined'
    results.push({
      label: '$' + amount + ' wallet',
      observed:
        answer.error ||
        (replies.length === 1 ? decision + ' · quoted $' + String(price) : replies.length + ' replies'),
      passed,
    })
  }
  const verified = results.every((r) => r.passed)
  const title =
    request.kind === 'price'
      ? c.name + ' · $' + current + ' → $' + desired
      : 'Accept exact payment at $' + current
  const detail = [
    c.shared.path +
      ' · ' +
      c.path +
      ' → ' +
      c.client.path +
      ' → ' +
      c.event +
      ' → ' +
      c.server.path +
      ' → ' +
      c.reply,
    request.kind === 'price' && !explicit.raw.includes('>=')
      ? 'The existing strict comparison still declines exact payment. That rule is unchanged.'
      : '',
    'Simulated quotes only. No inventory or payment was tested.',
  ]
    .filter(Boolean)
    .join('\n')
  return {
    source: plan.revision,
    revision: revision(JSON.stringify([stage('client'), stage('server')])),
    title,
    detail,
    appliedTo: edits.map((e) => e.path.slice(root.length + 1)),
    results,
    verified,
    edits,
  }
}
