// End-to-end acceptance of the generated resource, a Studio plugin wallet, a real SQL driver,
// MariaDB and the actual NUI transport. Input probes are confined to this test copy.
import assert from 'node:assert/strict'
import { createServer } from 'vite'
import {logicFixture} from './logic-fixture.mjs'
import { appendFileSync, readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { createHash } from 'node:crypto'
import { setTimeout as delay } from 'node:timers/promises'
const read = (path) => readFileSync(path, 'utf8')
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')

export async function prepareMarket({
  db,
  root,
  tag,
  copyResource,
  passed,
  headless = false,
  browser = false,
}) {
  const driver = process.env.SCOUT_E2E_DB_DRIVER || 'oxmysql'
  assert(['oxmysql','feather-mysql'].includes(driver),'Use oxmysql or feather-mysql for the private server check.')
  const feather=driver==='feather-mysql'
  const pathVar=feather?'SCOUT_E2E_FEATHER_MYSQL':'SCOUT_E2E_OXMYSQL'
  const source=process.env[pathVar]
  const library=feather?'lib/DB.lua':'lib/MySQL.lua'
  assert(
    source && existsSync(join(source, library)) && existsSync(join(source, 'fxmanifest.lua')),
    'Set '+pathVar+' to your installed '+driver+' resource folder.'
  )
  if(feather)assert(existsSync(join(source,'node_modules/mysql2/promise.js')), 'Install the locked feather-mysql dependencies first.')
  const version = read(join(source, 'fxmanifest.lua')).match(/^\s*version\s+["']([\w.-]+)/m)?.[1] || 'unknown'
  const kit = 'packages/plugins/market-kit'
  const resource = 'studio-market-' + tag
  const folder = join(root, 'resources', resource)
  const vite = await createServer({
    server: { middlewareMode: true, watch: null, hmr: false, ws:false },
    optimizeDeps: { noDiscovery: true, include: [] },
  })
  let table, revision, product, callback
  try {
    const project = await vite.ssrLoadModule('/src/composables/useResourceProject.ts')
    const { updateExtensions, studioAdapters } = await vite.ssrLoadModule('/src/core/studio/extensions.ts')
    const manifest = JSON.parse(read(join(kit, 'plugin.json')))
    updateExtensions([{ manifest, enabled: true, fingerprint: digest(read(join(kit, 'plugin.json'))) }])
    project.startActivity(resource, 'shop', 'standalone')
    const {flowStudioState}=await vite.ssrLoadModule('/src/components/flow/flowModel.ts')
    flowStudioState.dbDriver=driver
    const design = project.interaction.value
    design.title = 'River Bakery'
    design.adapter = studioAdapters.value[0].ref
    design.receipt = 'sql'
    design.hours = { open: 0, close: 0 }
    Object.assign(design.products[0], { label: 'Bread', price: 5, quantity: 1, stock: 2, item: 'bread' })
    product = design.products[0].id
    callback = design.callback
    const result = project.assembledFiles.value
    assert.deepEqual(result.errors, [])
    const position=result.fxmanifest.indexOf("'@"+driver+"/"+library+"'")
    assert(position>=0 && position<result.fxmanifest.indexOf("'server/main.lua'"),'SQL library must run before the server file')
    assert.ok(result.fxmanifest.includes("'"+driver+"'"),'Missing SQL driver dependency')
    table = project.compiledActivity.value.tableName
    revision = project.compiledActivity.value.revision
    assert.match(table, /^\w+$/)
    const files = project.plannedResourceWrites(folder, '/')
    for (const f of files) {
      mkdirSync(dirname(f.path), { recursive: true })
      writeFileSync(f.path, f.content, { flag: 'wx' })
    }
    db.query(read(join(folder, 'sql/install.sql')))
    db.query(
      'CREATE TRIGGER fail_once BEFORE UPDATE ON ' +
        table +
        " FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='Scout disposable receipt interruption';"
    )
    const probe = (file) => read(join('scripts/fixtures/live-market', file)).replaceAll('__TAG__', tag)
    if (headless) {
      // Only the disposable server has an isolated test buyer. The order handler and SQL stay intact.
      const server = join(folder, 'server/main.lua')
      const client = browser
        ? probe('browser.lua').replace('-- CLIENT_BODY', () => read(join(folder, 'client/main.lua')))
        : ''
      const logic=await logicFixture(vite,driver,db,probe('logic.lua'))
      writeFileSync(server, [probe('buyer.lua'), read(server),logic,probe('exercise.lua'), client].join('\n'))
    } else {
      for (const side of ['client', 'server']) {
        writeFileSync(join(folder, side + '/fixture.lua'), probe(side + '.lua').replace('-- FOCUS_HELPER',probe('focus.lua')))
        appendFileSync(join(folder, 'fxmanifest.lua'), '\n' + side + "_script '" + side + "/fixture.lua'\n")
      }
      appendFileSync(join(folder, 'html/index.html'), '\n<script>' + probe('menu.js') + '</script>\n')
      // Observe focus even after the test shop itself has stopped.
      appendFileSync(join(root, 'resources/scout-live-test/fxmanifest.lua'), "\nclient_script 'observer.lua'\n")
      writeFileSync(
        join(root, 'resources/scout-live-test/observer.lua'),
        probe('observer.lua').replace('-- FOCUS_HELPER',probe('focus.lua')).replace('__RESOURCE__',resource)
      )
    }
    copyResource(source, join(root, 'resources',driver))
    copyResource(join(kit, 'fixture/scout_market_wallet'), join(root, 'resources/scout_market_wallet'))
    if (headless) {
      const wallet = join(root, 'resources/scout_market_wallet/server.lua')
      const source =
        "local function GetPlayerIdentifierByType(src) if src==61001 then return 'fixture:" +
        tag +
        "' elseif src>=61002 and src<=61004 then return 'fixture:" + tag + ":'..src end end\n"
      const testWallet = read(wallet).replace('wallet.items[item]=count', [
        'if src==61003 then return false end',
        'wallet.items[item]=count',
        'if src==61004 and n>0 then save(id,wallet) return false end',
      ].join('\n    '))
      assert(testWallet.includes('src==61004'), 'Test grant instrumentation did not apply')
      writeFileSync(wallet, source + testWallet + "\nprint('MARKET" + tag + " WALLET')\n")
    }
    passed(
      'Staged Studio checkout ' +
        revision +
        ' with Market Kit ' +
        manifest.version +
        ', '+driver+' ' +
        version +
        ' (' +
        digest(read(join(source, 'fxmanifest.lua'))).slice(0, 12) +
        ') and disposable MariaDB ' +
        db.query('SELECT VERSION()') +
        '.'
    )
  } finally {
    await vite.close()
  }
  const prefix = '[market-' + tag + '] '
  return {
    driver,
    table,
    revision,
    product,
    prefix,
    resource,
    db,
    tag,
    callback,
    folder,
    startup:
      '\nset mysql_connection_string "' +
      db.connection +
      '"\nensure '+driver+'\nensure scout_market_wallet\nensure ' +
      resource +
      '\n',
  }
}

export async function runMarket(m, { page, openTab, gameCount, until, passed, out, reconnect }) {
  const { db, product, table, resource, revision, prefix, tag } = m
  const sql = () =>
    db.query('SELECT purchase_id,item,quantity,amount,state,balance,product FROM ' + table + ' ORDER BY id')
  await openTab('Server Console')
  const input = page.getByLabel('Server command', { exact: true })
  const send = async (text) => {
    await input.fill(text)
    await input.press('Enter')
  }
  const fixture = (op) => send('fixture_' + tag + ' ' + op)
  const lines = page.locator('.hmr-logs .sim-line')
  const serverCount = async (msg) => lines.filter({ hasText: prefix + msg }).count()
  const checkState = async (state) => {
    const n = await serverCount(state)
    await fixture('state')
    await until(state, async () => (await serverCount(state)) > n, 15000)
  }
  const client = async (msg, n = 0, time = 25000) =>
    until('private market ' + msg, () => gameCount(prefix + msg) > n, time, 500)
  const info = await (await fetch('http://127.0.0.1:31179/info.json')).json()
  assert(info.resources.includes(resource), 'Test market missing. Inspect dependency startup.')
  await client('READY ' + revision, 0, 120000)
  await delay(6000)
  await checkState('STATE balance=50 held=0 sold=0')
  await fixture('buy')
  await client('NEAR true')
  await client('BUTTON true focus=true')
  await client('UI complete body=true')
  await client('CLOSED focus=false')
  await checkState('STATE balance=45 held=1 sold=1')
  const rows = sql().split('\n')
  assert.equal(rows.length, 1, 'Expected one durable intent')
  const id = rows[0].split('\t')[0]
  assert.match(id, /^[a-zA-Z0-9_-]{1,64}$/)
  assert.equal(rows[0], [id, 'bread', '1', '5', 'pending', '50.00', product].join('\t'))
  await client('UI complete body=true request=' + id)
  passed(
    'Real RedM NUI rendered Bread $5 and selected it twice. Observed one $5 charge, one loaf, one sale, one pending SQL row, a matching UI receipt and Escape releasing focus.'
  )
  const required = [
    'menu',
    'submit',
    'receive',
    'validate',
    'journal',
    'charge',
    'grant',
    'receipt',
    'response',
    'reply',
  ]
  async function events() {
    const rows = await lines.filter({ hasText: 'scout-activity:' }).evaluateAll((entries) =>
      entries.map((el) => ({
        side: el.getAttribute('data-source'),
        text: el.lastElementChild?.textContent ?? '',
      }))
    )
    return rows.flatMap(({ side, text }) => {
      const raw = text.split('scout-activity:')[1]
      if (!raw) return []
      try {
        const data = JSON.parse(raw.trim())
        if (data.requestId === id && data.resource === resource && data.revision === revision)
          return [{ stage: data.stage, code: data.code, requestId: id, revision, at: data.at, side }]
      } catch {
        /* incomplete line */
      }
      return []
    })
  }
  await until(
    'correlated trace',
    async () => {
      const data = await events()
      return required.every((s) => data.some((row) => row.stage === s))
    },
    16000
  )
  const trace = await events()
  writeFileSync(join(out, 'checkout.json'), JSON.stringify(trace, null, 2))
  for (const stage of required) {
    const expectedSide = ['menu', 'submit', 'reply'].includes(stage) ? 'client' : 'server'
    const hits = trace.filter((r) => r.stage === stage)
    assert.equal(hits.length, 1, stage + ' must be recorded exactly once before retry')
    assert.equal(hits[0].side, expectedSide, stage + ' reported by the wrong runtime')
    assert(Number.isFinite(hits[0].at), 'Missing event timestamp')
  }
  assert.equal(trace.find((r) => r.stage === 'receipt').code, 'pending')
  assert.equal(trace.find((r) => r.stage === 'reply').code, 'complete')
  assert.equal(trace.find((r) => r.stage === 'submit').code, product)
  passed(
    'Matched ten client and server stages to the same purchase ID and generated revision in the Scout console.'
  )
  db.query('DROP TRIGGER fail_once')
  const expected = [id, 'bread', '1', '5', 'complete', '45.00', product].join('\t')
  async function replay() {
    const before = gameCount(prefix + 'REPLAY complete')
    await fixture('retry ' + id)
    await client('REPLAY complete balance=45 remaining=1 request=' + id, before)
    await checkState('STATE balance=45 held=1 sold=1')
    assert.equal(sql(), expected)
  }
  await replay()
  passed(
    'Recovered a failed receipt through '+m.driver+'. Retrying the same purchase preserved the wallet, inventory and stock counters.'
  )
  const before = gameCount(prefix + 'READY ' + revision)
  await send('restart ' + resource)
  await client('READY ' + revision, before, 40000)
  await replay()
  passed('After resource restart the same purchase returned its recorded result with no extra debit or grant.')
  if (reconnect) {
    const departed = await serverCount('TEST PLAYER LEFT')
    await fixture('disconnect')
    await until('FXServer playerDropped', async () => (await serverCount('TEST PLAYER LEFT')) > departed, 120000)
    await until('empty FXServer player list', async () => {
      await fixture('vacant')
      return (await serverCount('NO TEST PLAYERS')) > 0
    }, 45000, 1200)
    passed('FXServer observed the disconnect and zero remaining players before reconnect.')
    // joinGame sets a fresh log boundary before launching the new client.
    await reconnect()
    await openTab('Server Console')
    await client('READY ' + revision, 0, 150000)
    await replay()
    passed(
      'Same account reconnected to the private server. Its balance, inventory, stock and SQL row survived a replay.'
    )
  }
  const count = gameCount(prefix + 'OPEN focus=true')
  await fixture('hold')
  await client('OPEN focus=true', count)
  const stopped = gameCount(prefix + 'STOP focus=false')
  await send('stop ' + resource)
  await client('STOP focus=false', stopped)
  passed('Stopping an open shop returned keyboard focus to the game.')
}
