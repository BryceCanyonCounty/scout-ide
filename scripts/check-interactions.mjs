import { createServer } from 'vite'
import { accountFixture } from './logic-fixture.mjs'
import { checkPrompts } from './check-prompts.mjs'
import { spawnSync } from 'node:child_process'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { resolve, join } from 'node:path'

const tmp = mkdtempSync(join(tmpdir(), 'scout-interactions-'))
const env = {
  ...process.env,
  SCOUT_VERIFIER_DB: join(tmp, 'index.db'),
  REDLOOKUP_DATA: resolve('src-tauri/resources/redlookup-data'),
}
const verifier = resolve(
  process.env.CARGO_TARGET_DIR || 'src-tauri/target',
  'debug',
  process.platform === 'win32' ? 'scout-verifier.exe' : 'scout-verifier'
)
const vite = await createServer({
  server: { middlewareMode: true, watch: null, hmr: false, ws: false },
  optimizeDeps: { noDiscovery: true, include: [] },
})
let tested = 0
async function run(_, task) {
  const scripts = [...task.scripts]
  const { code, path } = scripts.pop()
  const p = spawnSync(verifier, [], {
    env,
    windowsHide: true,
    encoding: 'utf8',
    input: JSON.stringify({ task: { ...task, scripts }, code, file_path: path }),
    timeout: 30000,
  })
  assert.equal(p.status, 0, p.stderr)
  const result = JSON.parse(p.stdout)
  tested++
  return { ok: result.sim_ok, error: result.sim_error, evidence: result.evidence }
}
try {
  const account = await run('test_logic', {
    side: 'server',
    dispatch_local: true,
    scripts: [{ path: 'account.lua', code: await accountFixture(vite) }],
    actions: [
      { kind: 'startup', expect: [{ kind: 'print', name: '', args: ['Checked two authorized grants'] }] },
    ],
  })
  assert.ok(account.ok, account.error)
  assert.deepEqual(
    account.evidence.checks.filter((c) => !c.passed),
    []
  )
  const { projectIndex } = await vite.ssrLoadModule('/src/core/agent/project.ts')
  const { explainTransfer } = await vite.ssrLoadModule('/src/core/agent/diagnosis.ts')
  for (const [name, amount, field] of [
    ['river-bakery', 25, 'RewardAmount'],
    ['valley-deliveries', 37, 'Payout'],
  ]) {
    const root = 'C:/mods/' + name
    const source = JSON.parse(
      readFileSync(new URL('./fixtures/reward.json', import.meta.url), 'utf8')
        .replaceAll('river-bakery', name)
        .replaceAll('RewardAmount', field)
        .replace('= 25', '= ' + amount)
    )
    const files = Object.keys(source).map((p) => ({ path: root + '/' + p }))
    const project = await projectIndex(
      { name, path: root, dependencies: ['vorp_core'] },
      files,
      [],
      async (p) => source[p.slice(root.length + 1)]
    )
    const diagnosis = await explainTransfer(project, run)
    assert.ok(diagnosis?.answer.includes('pay the player $' + amount), JSON.stringify(diagnosis))
    assert.ok(diagnosis.answer.includes('No VORP inventory change was observed'))
    assert.deepEqual(
      diagnosis.links.map((l) => l.path),
      ['fxmanifest.lua', 'client/main.lua', 'server/main.lua', 'config.lua']
    )
    assert.ok(diagnosis.facts.includes('Config.' + field + ' = ' + amount))
    const wrong = await explainTransfer(project, (_, task) =>
      run(_, {
        ...task,
        scripts: task.scripts.map((s) => ({ ...s, code: s.code.replace('Character.addCurrency', 'print') })),
      })
    )
    assert.ok(!wrong.answer.includes('pay the player'))
  }
  const { proveQuote, quoteIntent } = await vite.ssrLoadModule('/src/core/agent/quote.ts')
  for (const name of ['Valentine', 'Tumbleweed']) {
    const root = 'C:/mods/' + name
    const source = JSON.parse(
      readFileSync(new URL('./fixtures/quote.json', import.meta.url), 'utf8')
        .replaceAll('bread', name === 'Valentine' ? 'bread' : 'oats')
        .replaceAll('Bread', name === 'Valentine' ? 'Bread' : 'Oats')
        .replaceAll('bakery', name.toLowerCase())
        .replaceAll('Shop', 'Store')
    )
    const files = Object.keys(source).map((p) => ({ path: root + '/' + p }))
    const load = () =>
      projectIndex(
        { name, path: root, dependencies: [] },
        files,
        [],
        async (p) => source[p.slice(root.length + 1)]
      )
    const project = await load()
    const request = quoteIntent(
      'Change ' +
        (name === 'Valentine' ? 'bread' : 'oats') +
        ' from $5 to $3 everywhere. Leave coffee the same.'
    )
    const change = await proveQuote(project, request, run)
    assert.ok(change?.verified, JSON.stringify(change))
    assert.deepEqual(change.appliedTo, ['config.lua', 'client.lua'])
    assert.ok(change.results[0].observed.includes('$3 | Coffee: $2'))
    const checked = await proveQuote(
      project,
      quoteIntent('Exactly $5 is rejected. Make the smallest fix and check $4, $5 and $6.'),
      run
    )
    assert.ok(checked?.verified, JSON.stringify(checked))
    assert.deepEqual(checked.appliedTo, ['server.lua'])
    assert.deepEqual(
      checked.results.slice(-3).map((r) => r.observed),
      ['declined · quoted $5', 'accepted · quoted $5', 'accepted · quoted $5']
    )
    for (const edit of checked.edits) source[edit.path.slice(root.length + 1)] = edit.content
    assert.equal((await proveQuote(await load(), { kind: 'boundary' }, run)).edits.length, 0)
    for (const edit of change.edits) source[edit.path.slice(root.length + 1)] = edit.content
    assert.equal((await proveQuote(await load(), request, run)).edits.length, 0)
  }
  const api = await vite.ssrLoadModule('/src/composables/useResourceProject.ts')
  await checkPrompts(vite, api, run)
  const { playActivity } = await vite.ssrLoadModule('/src/core/studio/activityTests.ts')
  const { availableTests, subjectFor } = await vite.ssrLoadModule('/src/core/studio/play.ts')
  const { recipes, resolveInteraction } = await vite.ssrLoadModule('/src/core/studio/interaction.ts')
  const { NUI_TEMPLATES } = await vite.ssrLoadModule('/src/components/nui/nuiDesignerModel.ts')
  const { menuOffers, practiceIds } = await vite.ssrLoadModule('/src/core/studio/menuCatalog.ts')
  const previous = menuOffers(NUI_TEMPLATES.find((t) => t.id === 'saloon-shop').build())
  assert.deepEqual(
    previous.map((p) => p.price),
    [45, 25, 8]
  )
  api.startCatalogPractice('store-copy', practiceIds(previous))
  for (const framework of ['standalone', 'vorp']) {
    api.framework.value = framework
    api.interaction.value.receipt = 'sql'
    const files = { ...api.compiledActivity.value, ...api.assembledFiles.value }
    assert.deepEqual(files.errors, [])
    assert.equal((files.clientLua.match(/RegisterNUICallback\(C.callback/g) || []).length, 1)
    assert.ok(!files.serverLua.includes('scout:flow:selectItem'))
    for (const p of api.interaction.value.products) {
      for (const [id] of availableTests(api.activityInput.value, p)) {
        const attempt = await playActivity(api.activityInput.value, p, id, run, files)
        assert.ok(attempt.passed, [framework, p.item, p.price, id, attempt.summary].join(' · '))
      }
    }
  }
  for (const framework of ['vorp', 'bcc', 'rsg', 'standalone', 'feather']) {
    for (const driver of ['oxmysql', 'feathersql', 'feather-mysql']) {
      api.startActivity('sunrise', 'shop', framework)
      const { flowStudioState } = await vite.ssrLoadModule('/src/components/flow/flowModel.ts')
      flowStudioState.dbDriver = driver
      const input = api.activityInput.value
      const d = input.design
      if (framework !== 'feather') {
        d.hours.close = 21
        d.products[0].stock = 10
        d.receipt = 'sql'
      }
      const f = { ...api.compiledActivity.value, ...api.assembledFiles.value }
      assert.deepEqual(f.errors, [])
      assert.equal((f.clientLua.match(/RegisterNUICallback\(C.callback/g) || []).length, 1)
      assert.ok(!f.clientLua.includes("RegisterNUICallback('selectItem'"))
      const {
        location: { x, y, z },
      } = resolveInteraction(input)
      const client = await run('sunrise', {
        side: 'client',
        coords: [x, y, z],
        completed: 'hold',
        scripts: [
          { path: 'config.lua', code: f.configLua },
          { path: 'client/main.lua', code: f.clientLua },
        ],
        actions: [
          {
            kind: 'startup',
            expect: [
              { kind: 'call', name: 'SetNuiFocus', args: [true, true] },
              { kind: 'call', name: 'SendNUIMessage', args: [{ action: 'open' }] },
            ],
          },
          ...(framework === 'feather'
            ? []
            : [
                {
                  kind: 'event',
                  name: 'sunrise:stock',
                  args: [1, { [d.products[0].id]: 4 }],
                  expect: [
                    {
                      kind: 'call',
                      name: 'SendNUIMessage',
                      args: [{ action: 'stock', remaining: { [d.products[0].id]: 4 } }],
                    },
                  ],
                },
              ]),
          {
            kind: 'nui',
            name: d.callback,
            args: [{ productId: d.products[2].id }],
            expect: [{ kind: 'reply', name: d.callback, args: [{ pending: true }] }],
          },
          {
            kind: 'nui',
            name: 'close',
            args: [{}],
            expect: [{ kind: 'call', name: 'SetNuiFocus', args: [false, false] }],
          },
          {
            kind: 'event',
            name: 'onResourceStop',
            args: ['rlvr_eval'],
            expect: [{ kind: 'call', name: 'UiPromptDelete', args: [601] }],
          },
        ],
      })
      assert.ok(client.ok, client.error)
      assert.deepEqual(
        client.evidence.checks.filter((c) => !c.passed),
        []
      )
      if (framework !== 'feather') {
        const orders = client.evidence.observations.filter(
          (o) => o.kind === 'server' && o.name === 'sunrise:order'
        )
        const watches = client.evidence.observations.filter(
          (o) => o.kind === 'server' && o.name === 'sunrise:watch'
        )
        assert.deepEqual(
          watches.map((w) => w.args[0]),
          [1, false]
        )
        assert.equal(orders.length, 1)
        assert.equal(orders[0].args[0].productId, d.products[2].id)
        assert.deepEqual(Object.keys(orders[0].args[0]).sort(), ['productId', 'requestId'])
      }
      for (const p of d.products) {
        for (const [id] of availableTests(input, p)) {
          if (p !== d.products[0] && id !== 'exact') continue
          const res = await playActivity(input, p, id, run, f)
          const failed = res.result.evidence?.checks.filter((c) => !c.passed)
          assert.ok(res.passed, [framework, driver, p.item, id, res.summary, JSON.stringify(failed)].join(' '))
        }
      }
    }
  }
  for (const { id } of recipes) {
    api.startActivity('example', id, 'standalone')
    const f = api.assembledFiles.value
    assert.deepEqual(f.errors, [])
    for (const [side, code] of [
      ['client', f.clientLua],
      ['server', f.serverLua],
    ]) {
      const res = await run('example', {
        side,
        scripts: [
          { path: 'config.lua', code: f.configLua },
          { path: side + '/main.lua', code },
        ],
      })
      assert.ok(res.ok, id + ' ' + res.error)
    }
  }
  for (const framework of ['vorp', 'rsg', 'standalone', 'bcc', 'feather']) {
    for (const { id: recipe } of recipes) {
      if ((framework === 'feather' && recipe !== 'shop') || (framework !== 'feather' && recipe === 'shop'))
        continue
      api.startActivity('example', recipe, framework)
      const input = api.activityInput.value,
        d = input.design
      const p = subjectFor(input, d.products[0])
      if (recipe === 'craft') p.price = 3
      if (framework === 'feather') {
        d.shopId = 'general'
        p.offerId = 'bread'
      }
      for (const [id] of availableTests(input, p)) {
        const f = { ...api.compiledActivity.value, ...api.assembledFiles.value }
        const result = await playActivity(input, p, id, run, f)
        assert.ok(
          result.passed,
          [
            framework,
            recipe,
            id,
            result.summary,
            JSON.stringify(result.result.evidence?.checks.filter((c) => !c.passed)),
          ].join(' ')
        )
      }
    }
  }
  // The retry API must not sell anything to an account lacking this order.
  const { shopScenario } = await vite.ssrLoadModule('/src/core/studio/play.ts')
  const { flowStudioState } = await vite.ssrLoadModule('/src/components/flow/flowModel.ts')
  api.startActivity('winter', 'shop', 'vorp')
  flowStudioState.dbDriver = 'oxmysql'
  const winter = api.activityInput.value
  winter.design.receipt = 'sql'
  const product = winter.design.products[0]
  const packet = { productId: product.id, requestId: 'sample-1' }
  const state = (field, value) => ({ kind: 'state', name: 'Observed.' + field, args: [value] })
  const expectResult = (code, src = 1) => ({ kind: 'client', name: 'winter:result', args: [src, { code }] })
  async function verifyRecovery(label, task) {
    const trial = await run('winter', task)
    assert.ok(trial.ok, label + ' ' + trial.error)
    assert.deepEqual(
      trial.evidence.checks.filter((c) => !c.passed),
      [],
      label + ' ' + JSON.stringify(trial.evidence.checks.filter((c) => !c.passed))
    )
    return trial.evidence
  }
  const untouched = [
    state('grants', 0),
    state('charged', 0),
    state('cash', product.price),
    state('receipts', 0),
  ]
  const lookup = shopScenario(winter, product, 'exact')
  lookup.actions = [
    {
      kind: 'event',
      name: 'winter:receipt',
      args: [packet],
      expect: [expectResult('unconfirmed'), ...untouched],
    },
    {
      kind: 'event',
      name: 'winter:order',
      args: [{ ...packet, requestId: 's0-1_changed' }],
      expect: [expectResult('changed'), ...untouched],
    },
  ]
  await verifyRecovery('Lookup and obsolete prices', lookup)
  const orderKey = 'order:vorp-42:sample-1'
  const review = {
    kind: 'command',
    name: 'winter_review_order',
    args: ['1', 'reviewed', packet.requestId, '0'],
    expect: [
      { kind: 'local', name: 'winter:scout:trace', args: [{ stage: 'recovery', code: 'reviewed' }] },
      state('charged', 1),
      state('grants', 0),
      state('update', ['reviewed', 0, packet.requestId, 'vorp-42']),
    ],
  }
  const uncertain = shopScenario(winter, product, 'recovery')
  uncertain.player = 0
  uncertain.actions = [
    {
      kind: 'event',
      name: 'winter:order',
      args: [packet],
      expect: [expectResult('recovery', 0), state('charged', 1), state('grants', 0)],
    },
    {
      ...review,
      args: ['1', 'reviewed', packet.requestId, '10'],
      expect: [{ kind: 'print', contains: 'Verify the wallet' }],
    },
    {
      ...review,
      args: ['1', 'reviewed', 'different', '0'],
      expect: [{ kind: 'print', contains: 'Verify the wallet' }],
    },
    review,
    {
      kind: 'event',
      name: 'winter:receipt',
      args: [packet],
      expect: [expectResult('reviewed', 0), state('charged', 1), state('grants', 0), state('cash', 0)],
    },
  ]
  await verifyRecovery('Console resolution of an ambiguous refund', uncertain)
  await verifyRecovery('Players cannot acknowledge a review', {
    ...uncertain,
    player: 1,
    actions: [
      { kind: 'event', name: 'winter:order', args: [packet], expect: [expectResult('recovery')] },
      {
        ...review,
        expect: [{ kind: 'print', count: 0 }, state('update', ['recovery', 0, packet.requestId, 'vorp-42'])],
      },
    ],
  })
  // Simulate a crash after grant but before publication of the terminal order.
  // The outbox entry and the original intent must survive together.
  const crash = shopScenario(winter, product, 'exact')
  crash.scripts[0].code += `
local persist=SetResourceKvp
function SetResourceKvp(k,bytes)
    if k:sub(1,6)=='order:' and json.decode(bytes).state=='complete' then error('storage lost') end
    persist(k,bytes)
end`
  crash.actions = [
    {
      kind: 'event',
      name: 'winter:order',
      args: [packet],
      expect: [
        expectResult('recovery'),
        state('charged', 1),
        state('grants', 1),
        { kind: 'state', name: 'Observed.store' },
      ],
    },
    {
      kind: 'event',
      name: 'winter:receipt',
      args: [packet],
      expect: [expectResult('recovery'), state('charged', 1), state('grants', 1)],
    },
    {
      kind: 'event',
      name: 'winter:order',
      args: [{ ...packet, requestId: 'other' }],
      expect: [expectResult('recovery'), state('charged', 1), state('grants', 1)],
    },
  ]
  const interrupted = await verifyRecovery('Journal interrupted after grant', crash)
  const journal = interrupted.observations.find((o) => o.name === 'Observed.store').args[0]
  assert.equal(JSON.parse(journal[orderKey]).state, 'pending')
  assert.equal(JSON.parse(journal['receipt:' + orderKey]).key, orderKey)
  assert.equal(JSON.parse(journal['active:vorp-42']).id, packet.requestId)
  const contention = shopScenario(winter, product, 'queue')
  contention.scripts[0].code += `
local register=RegisterCommand
local inspect
function RegisterCommand(name,fn,...)
    if name=='winter_review_order' then inspect=fn end
    register(name,fn,...)
end
local update=MySQL.update.await
function MySQL.update.await(stmt,args)
    if ScoutFixture.test=='ok' then inspect(0,{'1'}) end
    return update(stmt,args)
end`
  contention.actions
    .find((s) => s.name === 'retryReceipts')
    .expect.push({ kind: 'print', contains: 'still in progress' })
  await verifyRecovery('Receipt retry excludes simultaneous console changes', contention)
  const files = api.assembledFiles.value
  const scene = resolveInteraction(winter)
  const pos0 = scene.location
  await verifyRecovery('Local storage failure blocks submitting a payment', {
    side: 'client',
    coords: [pos0.x, pos0.y, pos0.z],
    completed: scene.prompt.mode,
    scripts: [
      { path: 'config.lua', code: files.configLua },
      { path: 'failure.lua', code: 'function SetResourceKvp() error("read only") end' },
      { path: 'client.lua', code: files.clientLua },
    ],
    actions: [
      {
        kind: 'nui',
        name: winter.design.callback,
        args: [{ productId: product.id }],
        expect: [
          { kind: 'reply', name: winter.design.callback, args: [{ ok: false, code: 'storage' }] },
          { kind: 'server', name: 'winter:order', count: 0 },
        ],
      },
    ],
  })
  api.resetStudioParts()
  const { updateExtensions, studioAdapters, studioSuites } = await vite.ssrLoadModule(
    '/src/core/studio/extensions.ts'
  )
  const manifest = JSON.parse(
    readFileSync(new URL('../packages/plugins/market-kit/plugin.json', import.meta.url), 'utf8')
  )
  updateExtensions([{ manifest, enabled: true, fingerprint: 'release-v1' }])
  api.startActivity('counter', 'shop', 'standalone')
  api.interaction.value.adapter = studioAdapters.value[0].ref
  const linked = api.activityInput.value
  const kit = api.assembledFiles.value
  assert.ok(kit.fxmanifest.includes("'scout_market_wallet'"))
  assert.deepEqual(kit.errors, [])
  for (const id of studioSuites.value[0].tests) {
    const result = await playActivity(linked, linked.design.products[0], id, run)
    assert.ok(result.passed, id + ' ' + result.summary)
  }
  const fixture = readFileSync(
    new URL('../packages/plugins/market-kit/fixture/scout_market_wallet/server.lua', import.meta.url),
    'utf8'
  )
  const pos = resolveInteraction(linked).location
  const actualAdapter = await run('counter', {
    side: 'server',
    coords: [pos.x, pos.y, pos.z],
    scripts: [
      {
        path: 'bridge.lua',
        code: "local service={}\nexports=setmetatable({scout_market_wallet=service},{__call=function(_,key,fn)service[key]=function(_,...)return fn(...)end end})\nfunction GetPlayerIdentifierByType()return 'license:test'end",
      },
      { path: 'wallet.lua', code: fixture },
      { path: 'config.lua', code: kit.configLua },
      { path: 'server/main.lua', code: kit.serverLua },
    ],
    actions: [1, 2].map((n) => ({
      kind: 'event',
      name: 'counter:order',
      args: [{ requestId: 'duplicate', productId: linked.design.products[0].id }],
      expect: [
        {
          kind: 'client',
          name: 'counter:result',
          args: [1, { ok: true, code: 'complete', balance: 45, ...(n === 2 ? { replay: true } : {}) }],
        },
      ],
    })),
  })
  assert.ok(actualAdapter.ok, actualAdapter.error)
  assert.deepEqual(
    actualAdapter.evidence.checks.filter((c) => !c.passed),
    []
  )
  updateExtensions([{ manifest, enabled: true, fingerprint: 'release-v2' }])
  assert.ok(api.assembledFiles.value.errors.some((s) => s.includes('wallet adapter')))
  updateExtensions([])
  assert.ok(api.assembledFiles.value.errors.some((s) => s.includes('wallet adapter')))
  api.resetStudioParts()
  const { runBranch } = await vite.ssrLoadModule('/src/components/flow/branchTest.ts')
  const { createFlowNode } = await vite.ssrLoadModule('/src/components/flow/flowModel.ts')
  for (const kind of [
    'trigger_nui',
    'trigger_local',
    'trigger_command',
    'trigger_netevent',
    'trigger_prompt',
  ]) {
    const nodes = [kind, 'db_select', 'if_rows', 'act_notify', 'act_nui'].map((k) => createFlowNode(k))
    const edges = [
      [0, 1],
      [1, 2],
      [2, 4, 'empty'],
      [2, 3, 'rows'],
    ].map(([a, b, branch], i) => ({ id: 'edge' + i, from: nodes[a].id, to: nodes[b].id, branch }))
    for (const rows of [false, true]) {
      const { seen } = await runBranch(
        { resource: 'market', framework: 'standalone', driver: rows ? 'oxmysql' : 'feathersql', nodes, edges },
        nodes[0].id,
        rows,
        run
      )
      assert.deepEqual(seen, [...nodes.slice(0, 3).map((n) => n.id), nodes[rows ? 3 : 4].id])
    }
  }
  for (const framework of ['vorp', 'feather', 'rsg']) {
    const nodes = ['trigger_command', 'fw_session', 'fw_money', 'db_insert', 'fw_item', 'act_notify'].map((k) =>
      createFlowNode(k)
    )
    nodes[1].config.requireJob = 'baker'
    Object.assign(nodes[2].config, { currency: 'cash', mode: 'remove', amount: '4.95' })
    Object.assign(nodes[4].config, { mode: 'add', item: 'baguette', count: '3' })
    const edges = nodes.slice(1).map((n, i) => ({ id: 'link' + i, from: nodes[i].id, to: n.id }))
    const input = { resource: 'bistro', framework, driver: 'oxmysql', nodes, edges }
    for (const failure of [undefined, 'approval', 'account', 'write']) {
      const result = await runBranch(input, nodes[0].id, true, run, failure)
      assert.deepEqual(
        result.seen,
        nodes
          .slice(0, failure === 'approval' ? 0 : failure === 'account' ? 2 : failure === 'write' ? 3 : 6)
          .map((n) => n.id)
      )
      assert.deepEqual(
        result.effects,
        !failure ? ['-4.95 cash', '+3 baguette'] : failure === 'write' ? ['-4.95 cash'] : []
      )
    }
    Object.assign(nodes[2].config, { currency: 'gold', mode: 'add', amount: '2.2' })
    nodes[4].config.mode = 'remove'
    const result = await runBranch(input, nodes[0].id, true, run)
    assert.deepEqual(result.effects, ['+2.2 gold', '-3 baguette'])
  }
  for (const driver of ['oxmysql', 'feathersql', 'feather-mysql']) {
    const nodes = ['trigger_nui', 'db_select', 'if_rows', 'db_insert', 'db_update', 'act_notify'].map((k) =>
      createFlowNode(k)
    )
    const edges = [
      [0, 1],
      [1, 2],
      [2, 3, 'empty'],
      [2, 4, 'rows'],
      [4, 5],
    ].map(([a, b, branch], i) => ({ id: 'trial' + i, from: nodes[a].id, to: nodes[b].id, branch }))
    const input = { resource: 'market', framework: 'standalone', driver, nodes, edges }
    for (const rows of [true, false]) {
      for (const failure of [undefined, 'read', 'write']) {
        const result = await runBranch(input, nodes[0].id, rows, run, failure)
        const expected =
          failure === 'read' ? [0] : failure === 'write' ? [0, 1, 2] : rows ? [0, 1, 2, 4, 5] : [0, 1, 2, 3]
        assert.deepEqual(
          result.seen,
          expected.map((i) => nodes[i].id)
        )
        assert.equal(
          result.failed,
          failure === 'read' ? nodes[1].id : failure === 'write' ? nodes[rows ? 4 : 3].id : undefined
        )
      }
    }
  }
  const { compilePlaces } = await vite.ssrLoadModule('/src/core/studio/places.ts')
  const at = { x: 10, y: 20, z: 30 }
  const events = { enter: 'door:in', exit: 'door:out' }
  for (const zone of [
    {
      kind: 'box',
      id: 'square',
      name: 'Square',
      ...at,
      width: 4,
      length: 10,
      heading: 60,
      minZ: 28,
      maxZ: 33,
      events,
    },
    { kind: 'circle', id: 'circle', name: 'Round', ...at, radius: 5, events },
    {
      kind: 'polyzone',
      id: 'poly',
      name: 'Area',
      minZ: 28,
      maxZ: 33,
      points: [
        { x: 8, y: 18 },
        { x: 12, y: 18 },
        { x: 12, y: 22 },
        { x: 8, y: 22 },
      ],
      events,
    },
  ]) {
    const prop = {
      kind: 'blip',
      id: 'model1',
      role: 'prop',
      label: 'Sign',
      model: 'p_sign01x',
      heading: 22,
      ...at,
    }
    const places = compilePlaces([zone, prop])
    assert.deepEqual(places.errors, [])
    const res = await run('test', {
      side: 'client',
      scripts: [
        {
          path: 'fixtures.lua',
          code: "function CreateObject() TriggerEvent('placed','prop') return 301 end\nfunction DeleteEntity(id) TriggerEvent('removed',id) end",
        },
        { path: 'client.lua', code: places.client },
      ],
      coords: [10, 20, 30],
      actions: [
        {
          kind: 'startup',
          expect: [
            { kind: 'local', name: 'door:in', args: [zone.id] },
            { kind: 'local', name: 'placed', args: ['prop'] },
          ],
        },
        {
          kind: 'event',
          name: 'onResourceStop',
          args: ['rlvr_eval'],
          expect: [
            { kind: 'local', name: 'door:out', args: [zone.id] },
            { kind: 'local', name: 'removed', args: [301] },
          ],
        },
      ],
    })
    assert.ok(res.ok, res.error)
    assert.deepEqual(
      res.evidence.checks.filter((c) => !c.passed),
      []
    )
  }
  console.log(tested, 'sandboxed Lua runs passed, with mock frameworks. No game or live database used.')
} finally {
  await vite.close()
  rmSync(tmp, { recursive: true, force: true })
}
