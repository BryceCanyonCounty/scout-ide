import type { SimResult } from '@/composables/useBackend'
import { compileInteraction, luaData } from './compiler'
import { describePurchase, purchaseEffects, type Effect } from './purchaseReport'
import { cases, resolveInteraction, type CaseId, type InteractionInput, type Product } from './interaction'
import type { Scenario, Step } from './simulation'
import fixtures from './runtime/fixtures.lua?raw'

export interface PlayResult {
  id: CaseId
  revision: string
  product: string
  passed: boolean
  summary: string
  result: SimResult
  effects?: Effect[]
}
export function subjectFor(input: InteractionInput | null, product?: Product): Product | undefined {
  return input?.design.recipe === 'zone'
    ? {
        id: input.design.locationId,
        label: input.design.title,
        price: 0,
        item: 'zone',
        stock: null,
        quantity: 1,
      }
    : product
}
export function availableTests(input: InteractionInput, p: Product) {
  const { framework, design: d } = input
  if (d.recipe !== 'shop' || framework === 'feather') {
    const ids: CaseId[] =
      d.recipe === 'dialogue'
        ? ['talk']
        : d.recipe === 'zone'
          ? ['enter', 'outside']
          : d.recipe === 'delivery'
            ? ['pickup', 'reconnect']
            : d.recipe === 'rental'
              ? ['lease', 'expire']
              : d.recipe === 'craft'
                ? framework === 'standalone'
                  ? ['make', 'materials']
                  : ['make', 'materials', 'restore']
                : d.shopId && p.offerId
                  ? ['offer', 'changed']
                  : ['setup']
    return cases.filter(([id]) => ids.includes(id))
  }
  return cases
    .slice(
      0,
      cases.findIndex(([id]) => id === 'talk')
    )
    .filter(([id]) => {
      if (id === 'role' && !d.role) return false
      if (['grant', 'throw', 'recovery', 'disconnect'].includes(id) && framework === 'standalone') return false
      if (['storage', 'receipt', 'queue'].includes(id) && d.receipt !== 'sql') return false
      if (id === 'closed' && d.hours.open === d.hours.close) return false
      if (id === 'sold') return p.stock !== null
      if (p.stock === 0 && !['invalid', 'far', 'closed'].includes(id)) return false
      if (id === 'two' && ((p.stock !== null && p.stock < 2) || p.quantity * 2 > 1000)) return false
      return true
    })
}
const expected: Partial<Record<CaseId, string>> = {
  role: 'role',
  closed: 'closed',
  sold: 'sold',
  low: 'low',
  full: 'full',
  grant: 'refunded',
  throw: 'refunded',
  storage: 'storage',
  disconnect: 'recovery',
  invalid: 'invalid',
  far: 'distance',
  recovery: 'recovery',
}

export function shopScenario(
  input: InteractionInput,
  p: Product,
  id: CaseId,
  store?: Record<string, string>,
  files = compileInteraction(input),
  firstId = 'sample-1'
): Scenario {
  if (!availableTests(input, p).some(([key]) => key === id))
    throw new Error('Choose a case supported by this framework, stock and receipt setting.')
  const { design: d, resource, framework } = input
  const pos = resolveInteraction(input).location!
  const initial = p.price * (id === 'two' ? 2 : 1) + (id === 'above' ? 1 : id === 'low' ? -1 : 0)
  const hour = id === 'closed' ? d.hours.close : d.hours.open
  const respond = expected[id] ?? 'complete'
  const ok = respond === 'complete'
  const repeats = ['duplicate', 'two'].includes(id) ? 2 : 1
  const captured = id === 'recovery' || id === 'disconnect'
  const refunded = respond === 'refunded'
  const start = store ?? {}
  if (id === 'sold') start['sold:' + p.id] = JSON.stringify({ count: p.stock })
  const setup =
    'ScoutFixture=' +
    luaData({
      cash: initial,
      hour,
      job: id === 'role' ? '' : d.role,
      item: p.item,
      adapter: input.adapterResource,
      test: id === 'queue' ? 'receipt' : id,
      store: start,
      control: id === 'queue',
      standalone: framework === 'standalone',
    }) +
    '\n' +
    fixtures
  const actions: Step[] = [
    {
      kind: 'startup',
      name: '',
      expect: [
        { kind: 'state', name: 'Observed.cash', args: [store ? initial - p.price : initial] },
        {
          kind: 'state',
          name: 'Observed.count',
          args: [store ? p.quantity : framework === 'standalone' && id === 'full' ? 1000 : 0],
        },
      ],
    },
  ]
  for (let n = 1; n <= repeats; n++) {
    const requestId = id === 'two' && n === 2 ? 'sample-2' : firstId
    const request = {
      requestId,
      productId: id === 'invalid' ? 'not-in-catalog' : p.id,
      ...(id === 'forged' ? { price: -1, quantity: 999, item: 'wrong' } : {}),
    }
    const effects = ok ? (id === 'two' ? n : 1) : 0
    const balance = initial - p.price * (captured ? 1 : effects)
    const reply = {
      ok,
      code: respond,
      requestId,
      ...(ok ? { price: p.price, quantity: p.quantity, item: p.item, balance, productId: p.id } : {}),
      ...(id === 'receipt' || id === 'queue' ? { receiptPending: true } : {}),
      ...((id === 'duplicate' && n === 2) || store ? { replay: true } : {}),
    }
    const state = (key: string, value: unknown) => ({ kind: 'state', name: 'Observed.' + key, args: [value] })
    const expect: Step['expect'] = [
      { kind: 'client', name: resource + ':result', args: [1, reply] },
      state('cash', balance),
      state('count', framework === 'standalone' && id === 'full' ? 1000 : effects * p.quantity),
      state('charged', store ? 0 : captured || refunded ? 1 : effects),
      state('grants', store ? 0 : effects),
      state('refunded', refunded ? 1 : 0),
    ]
    if (!store) expect.push(state('receipts', effects))
    if (id === 'retry' && !store) expect.push({ kind: 'state', name: 'Observed.store' })
    if (d.receipt === 'sql' && ok && !store) {
      const owner = input.adapterResource
        ? input.adapterResource + ':test-1'
        : framework === 'standalone'
          ? 'license:scout-1'
          : framework === 'rsg'
            ? 'rsg-42'
            : 'vorp-42'
      expect.push(
        state('insert', [
          requestId,
          owner,
          p.id,
          p.item,
          p.quantity,
          p.price,
          'pending',
          initial - (effects - 1) * p.price,
        ])
      )
      if (id !== 'receipt' && id !== 'queue')
        expect.push(state('update', ['complete', balance, requestId, owner]))
    }
    if (p.stock !== null && ok && !store) {
      const prior = Math.max(0, p.stock - (id === 'duplicate' && n === 2 ? 1 : n - 1))
      actions.push({
        kind: 'event',
        name: resource + ':watch',
        args: [n],
        expect: [{ kind: 'client', name: resource + ':stock', args: [1, n, { [p.id]: prior }] }],
      })
      if (id !== 'duplicate' || n === 1)
        expect.push({ kind: 'client', name: resource + ':stock', args: [1, n, { [p.id]: p.stock - effects }] })
    }
    actions.push({ kind: 'event', name: resource + (store ? ':receipt' : ':order'), args: [request], expect })
    if (p.stock !== null && ok && !store) {
      actions.push({
        kind: 'event',
        name: resource + ':watch',
        args: [n + 10],
        expect: [
          { kind: 'client', name: resource + ':stock', args: [1, n + 10, { [p.id]: p.stock - effects }] },
        ],
      })
    }
    if (id === 'queue') {
      const owner = input.adapterResource
        ? input.adapterResource + ':test-1'
        : framework === 'standalone'
          ? 'license:scout-1'
          : framework === 'rsg'
            ? 'rsg-42'
            : 'vorp-42'
      actions.push({
        kind: 'command',
        name: 'retryReceipts',
        expect: [
          state('update', ['complete', balance, requestId, owner]),
          {
            kind: 'local',
            name: resource + ':scout:trace',
            args: [{ stage: 'receipt', code: 'synchronized' }],
          },
        ],
      })
      actions.push({
        kind: 'event',
        name: resource + ':order',
        args: [request],
        expect: [
          {
            kind: 'client',
            name: resource + ':result',
            args: [1, { ok: true, code: 'complete', replay: true, receiptPending: false }],
          },
          state('receipts', 1),
          state('grants', 1),
          state('charged', 1),
          state('cash', balance),
        ],
      })
    }
  }
  return {
    side: 'server',
    scripts: [
      { path: 'fixtures.lua', code: setup },
      { path: 'config.lua', code: files.configLua },
      { path: 'server/main.lua', code: files.serverLua },
    ],
    coords: [pos.x + (id === 'far' ? (pos.radius ?? 2.5) + 25 : 0), pos.y, pos.z],
    actions,
  }
}

export async function playShop(
  input: InteractionInput,
  p: Product,
  id: CaseId,
  run: (resource: string, scenario: Scenario) => Promise<SimResult>,
  files = compileInteraction(input)
): Promise<PlayResult> {
  const { location: point, prompt } = resolveInteraction(input)
  if (!point || files.errors.length) throw Error(files.errors.join(' ') || 'Choose a place on the map.')
  const client = await run(input.resource, {
    side: 'client',
    coords: [point.x, point.y, point.z],
    completed: prompt?.mode,
    control: prompt && Number(prompt.controlHash),
    scripts: [
      { path: 'config.lua', code: files.configLua },
      { path: 'client/main.lua', code: files.clientLua },
    ],
    actions: [
      {
        kind: 'startup',
        name: '',
        expect: [
          { kind: 'call', name: 'SetNuiFocus', args: [true, true] },
          { kind: 'call', name: 'SendNUIMessage', args: [{ action: 'open' }] },
        ],
      },
      {
        kind: 'nui',
        name: input.design.callback,
        args: [{ productId: p.id }],
        expect: [
          { kind: 'reply', name: input.design.callback, args: [{ pending: true }] },
          { kind: 'server', name: input.resource + ':order', args: [{ productId: p.id }] },
        ],
      },
    ],
  })
  const sent = client.evidence?.observations.find((o) => o.name === input.resource + ':order')?.args[0] as
    | { productId: string; requestId: string }
    | undefined
  if (
    !client.ok ||
    !sent?.requestId ||
    sent.productId !== p.id ||
    !client.evidence?.checks.length ||
    client.evidence?.checks.some((c) => !c.passed) ||
    Object.keys(sent).sort().join(',') !== 'productId,requestId'
  )
    return {
      result: client,
      id,
      product: p.id,
      revision: files.revision,
      passed: false,
      summary: client.error || 'The client did not open the menu and send the selected product exactly once.',
    }
  const steps: SimResult[] = [client]
  const server = async (store?: Record<string, string>) => {
    const task = shopScenario(input, p, id, store, files, sent.requestId)
    const result = await run(input.resource, task)
    steps.push(result)
    return result
  }
  let result = await server()
  const allGood = (r: SimResult) =>
    r.ok && !!r.evidence?.checks.length && r.evidence.checks.every((c) => c.passed)
  if (id === 'retry' && allGood(result)) {
    const store = result.evidence?.observations.find((o) => o.kind === 'state' && o.name === 'Observed.store')
      ?.args[0] as Record<string, string> | undefined
    if (!store) throw Error('No journal returned for replay.')
    result = await server(store)
  }
  const reply = result.evidence?.observations
    .filter((o) => o.kind === 'client' && o.name === input.resource + ':result')
    .at(-1)?.args[1] as
    | {
        code?: string
        balance?: number
        receiptPending?: boolean
        requestId?: string
        replay?: boolean
      }
    | undefined
  // A new VM restores the pending request from the client's local journal and
  // delivers the observed server packet. No second payment request is allowed.
  if (allGood(result) && reply?.requestId) {
    const pending = { requestId: reply.requestId, productId: p.id }
    const restore =
      'local saved=json.encode(' +
      luaData(pending) +
      ')\n' +
      "function GetResourceKvpString(k) if k=='scout:pending:'..ScoutActivity.id then return saved end end\n" +
      'function DeleteResourceKvp() saved=nil end'
    const toMenu = await run(input.resource, {
      side: 'client',
      coords: [point.x, point.y, point.z],
      completed: prompt?.mode,
      control: prompt && Number(prompt.controlHash),
      scripts: [
        { path: 'config.lua', code: files.configLua },
        { path: 'session.lua', code: restore },
        { path: 'client/main.lua', code: files.clientLua },
      ],
      actions: [
        {
          kind: 'startup',
          name: '',
          expect: [{ kind: 'call', name: 'SendNUIMessage', args: [{ action: 'open', pending }] }],
        },
        ...(id === 'retry'
          ? [
              {
                kind: 'nui' as const,
                name: input.design.callback,
                args: [{ productId: p.id }],
                expect: [
                  { kind: 'server', name: input.resource + ':receipt', args: [pending] },
                  { kind: 'server', name: input.resource + ':order', count: 0 },
                  {
                    kind: 'reply',
                    name: input.design.callback,
                    args: [{ pending: true, requestId: reply.requestId }],
                  },
                ],
              },
            ]
          : []),
        {
          kind: 'event',
          name: input.resource + ':result',
          args: [reply],
          expect: [
            { kind: 'call', name: 'SendNUIMessage', args: [{ action: 'result', result: reply }] },
            {
              kind: 'local',
              name: input.resource + ':scout:trace',
              args: [{ requestId: reply.requestId, stage: 'reply', code: reply.code }],
            },
            { kind: 'server', name: input.resource + ':order', count: 0 },
          ],
        },
      ],
    })
    steps.push(toMenu)
  }
  const failed = steps.find((r) => !allGood(r))
  const passed = !failed && !!reply?.requestId
  const checks = steps.flatMap((r) => r.evidence?.checks ?? [])
  const observations = steps.flatMap((r) => r.evidence?.observations ?? [])
  const loaded = steps.flatMap((r) => r.evidence?.loaded ?? [])
  const evidence = result.evidence ? { ...result.evidence, checks, observations, loaded } : undefined
  const summary = passed
    ? describePurchase(reply)
    : failed?.error || checks.find((c) => !c.passed)?.observed || 'Missing action or reply evidence.'
  const effects = purchaseEffects(observations, p.label, reply?.receiptPending)
  return {
    result: { ...result, evidence },
    passed,
    id,
    product: p.id,
    revision: files.revision,
    summary,
    effects,
  }
}
