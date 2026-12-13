import type { SimResult } from '@/composables/useBackend'
import type { Scenario, Step } from './simulation'
import {
  resolveInteraction,
  type CaseId,
  type InteractionInput,
  type Product,
  type Location,
} from './interaction'
import { compileInteraction, luaData } from './compiler'
import { playShop, type PlayResult } from './play'
import fixtures from './runtime/fixtures.lua?raw'
import offer from './runtime/offerFixture.lua?raw'

type Runner = (resource: string, scenario: Scenario) => Promise<SimResult>
const state = (name: string, value: unknown) => ({ kind: 'state', name: 'Observed.' + name, args: [value] })
const coords = (p: Location) => [p.x, p.y, p.z]
const pass = (r: SimResult) => r.ok && !!r.evidence?.checks.length && r.evidence.checks.every((c) => c.passed)
const journal = (r: SimResult) => r.evidence?.observations.find((o) => o.name === 'Observed.store')?.args[0]
const startup = (expect: Step['expect']): Step => ({ kind: 'startup', name: '', expect })
const menu = [
  { kind: 'call', name: 'SetNuiFocus', args: [true, true] },
  { kind: 'call', name: 'SendNUIMessage', args: [{ action: 'open' }] },
]

export async function playActivity(
  input: InteractionInput,
  p: Product,
  id: CaseId,
  run: Runner,
  files = compileInteraction(input)
): Promise<PlayResult> {
  const { design: d, resource, framework } = input
  if (d.recipe === 'shop' && framework !== 'feather') return playShop(input, p, id, run, files)
  const { location, destination, prompt } = resolveInteraction(input)
  if (!location || files.errors.length) throw Error(files.errors.join(' ') || 'Choose a place on the map.')
  const config = { path: 'config.lua', code: files.configLua }
  const client = [config, { path: 'client/main.lua', code: files.clientLua }]
  const at = coords(location)
  const trials: SimResult[] = []
  const check = async (request: Scenario) => {
    const result = await run(resource, request)
    trials.push(result)
    return result
  }
  function done(summary: string): PlayResult {
    const [result, ...others] = trials
    const failed = trials.find((r) => !pass(r))
    for (const next of others) {
      if (!next.evidence || !result.evidence) continue
      result.evidence.observations.push(...next.evidence.observations)
      result.evidence.checks.push(...next.evidence.checks)
      result.evidence.loaded.push(...next.evidence.loaded)
    }
    if (failed)
      summary =
        failed.error || failed.evidence?.checks.find((c) => !c.passed)?.observed || 'Missing observations'
    return { id, revision: files.revision, product: p.id, summary, result, passed: !failed }
  }
  if (d.recipe === 'zone') {
    if (id === 'outside') at[0] += (location.radius ?? 2.5) + 10
    const count = id === 'outside' ? 0 : 1
    await check({
      side: 'client',
      scripts: client,
      coords: at,
      actions: [
        startup([
          { kind: 'local', name: resource + ':enter', args: [location.id], count },
          { kind: 'call', name: 'SendNUIMessage', args: [{ action: 'notice', message: d.message }], count },
        ]),
      ],
    })
    return done(count ? 'One message on entry.' : 'No message outside the area.')
  }
  const choose: Step = { kind: 'nui', name: d.callback, args: [{ productId: p.id }], expect: [] }
  const play: Scenario = {
    side: 'client',
    scripts: client,
    coords: at,
    completed: prompt?.mode,
    control: prompt && Number(prompt.controlHash),
    actions: [startup(menu), choose],
  }
  if (d.recipe === 'dialogue') {
    choose.expect = [
      { kind: 'reply', name: d.callback, args: [{ ok: true, code: 'answer', message: p.answer }] },
      { kind: 'server', name: resource + ':order', count: 0 },
    ]
    await check(play)
    return done(p.answer || '')
  }
  if (framework === 'feather') {
    client.unshift({
      path: 'offer-fixture.lua',
      code:
        'ScopedOffer=' +
        luaData({
          shop: d.shopId,
          offer: p.offerId,
          item: p.item,
          qty: p.quantity,
          total: p.price * 100 + (id === 'changed' ? 1 : 0),
        }) +
        '\n' +
        offer,
    })
    choose.expect = [
      {
        kind: 'call',
        name: 'SendNUIMessage',
        args: [{ action: 'result', result: { ok: id === 'offer', code: id === 'offer' ? 'complete' : id } }],
      },
      state('quotes', id === 'setup' ? 0 : 1),
      state('purchases', id === 'offer' ? 1 : 0),
    ]
    await check(play)
    return done(id === 'offer' ? 'One matching mock checkout.' : 'Simulated checkout blocked before payment.')
  }
  const request = { kind: 'server', name: resource + ':order', args: [{ productId: p.id }] }
  if (d.recipe === 'delivery') play.actions = [startup([request])]
  else choose.expect = [request, { kind: 'reply', name: d.callback, args: [{ pending: true }] }]
  const first = await check(play)
  if (!pass(first)) return done('')
  const sent = first.evidence?.observations.find((o) => o.name === resource + ':order')?.args[0] as {
    productId: string
    requestId: string
  }
  if (!sent?.requestId) throw Error('No request ID was produced.')
  const now = 1780000000
  const server = (actions: Step[], position = at, store?: unknown, clock = now) =>
    check({
      side: 'server',
      coords: position,
      actions,
      scripts: [
        {
          path: 'fixtures.lua',
          code:
            'ScoutFixture=' +
            luaData({
              adapter: input.adapterResource,
              cash: p.price,
              hour: d.hours.open,
              job: d.role,
              item: p.item,
              test: id,
              ingredient: d.recipe === 'craft' ? d.ingredient : undefined,
              materials: id === 'materials' ? d.units - 1 : d.units,
              store,
              now: clock,
            }) +
            '\n' +
            fixtures,
        },
        config,
        { path: 'server/main.lua', code: files.serverLua },
      ],
    })
  function order(code: string, expect: Step['expect'], requestId = sent.requestId): Step {
    return {
      kind: 'event',
      name: resource + ':order',
      args: [{ productId: p.id, requestId }],
      expect: [
        { kind: 'client', name: resource + ':result', args: [1, { requestId, code, ok: code === 'complete' }] },
        ...expect,
      ],
    }
  }
  const persisted = { kind: 'state', name: 'Observed.store' }
  if (d.recipe === 'craft') {
    const ok = id === 'make'
    await server([
      order(ok ? 'complete' : id === 'materials' ? 'materials' : 'refunded', [
        state('cash', ok ? 0 : p.price),
        state('count', ok ? p.quantity : 0),
        state('materials', ok ? 0 : id === 'materials' ? d.units - 1 : d.units),
        state('receipts', ok ? 1 : 0),
        state('refunded', id === 'restore' && p.price > 0 ? 1 : 0),
      ]),
    ])
    return done(ok ? 'Ingredients consumed, one recipe completed.' : 'Wallet and ingredients unchanged.')
  }
  if (d.recipe === 'delivery' && destination) {
    const accepted = await server([order('started', [persisted, state('cash', p.price), state('receipts', 0)])])
    if (!pass(accepted)) return done('')
    if (!journal(accepted)) throw Error('The pickup returned no saved progress for replay.')
    if (id === 'reconnect')
      await server(
        [
          {
            kind: 'event',
            name: resource + ':resume',
            expect: [{ kind: 'client', name: resource + ':progress', args: [1, { parcel: true }] }],
          },
        ],
        at,
        journal(accepted)
      )
    const effect = [state('cash', p.price * 2), state('refunded', 1), state('receipts', 1)]
    await server(
      [
        order('complete', effect, 'delivery-2'),
        order('complete', effect, 'delivery-2'),
        order('distance', effect, 'delivery-3'),
      ],
      coords(destination),
      journal(accepted)
    )
    return done('Parcel saved and delivered. One reward after a duplicate request.')
  }
  const lease = await server([
    order('complete', [persisted, state('cash', 0), state('receipts', 1)]),
    order('already_rented', [state('charged', 1)], 'rental-2'),
  ])
  if (pass(lease)) {
    if (!journal(lease)) throw Error('The rental returned no saved progress for replay.')
    const expired = id === 'expire'
    await server(
      [
        {
          kind: 'event',
          name: resource + ':resume',
          expect: [
            {
              kind: 'client',
              name: resource + ':progress',
              count: expired ? 0 : 1,
              ...(expired ? {} : { args: [1, { item: p.item, leaseSeconds: d.minutes * 60 - 1 }] }),
            },
            state('cash', 0),
            state('charged', 0),
          ],
        },
      ],
      at,
      journal(lease),
      now + (expired ? 60 * d.minutes + 1 : 1)
    )
  }
  return done(
    id === 'expire'
      ? 'Expired rental stayed closed.'
      : 'One payment. Remaining rental time restored after reconnecting.'
  )
}
