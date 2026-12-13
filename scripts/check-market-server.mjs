// No desktop or RedM client. This checks the generated handler, not a real player's input.
import { stripVTControlCharacters } from 'node:util'
import { once } from 'node:events'
import { spawn } from 'node:child_process'
import { createServer } from 'node:net'
import { randomBytes } from 'node:crypto'
import { basename, dirname, join } from 'node:path'
import { tmpdir } from 'node:os'
import { setTimeout as delay } from 'node:timers/promises'
import {
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  realpathSync,
  readFileSync,
  writeFileSync,
  rmSync,
} from 'node:fs'
import assert from 'node:assert/strict'
import { prepareMarket } from './live-market.mjs'
import { withDatabase } from './disposable-database.mjs'

const browser = process.argv.includes('--browser')
const install = process.env.SCOUT_E2E_SERVER
if (!install || !existsSync(join(install, 'cfx/FXServer.exe')))
  throw Error('SCOUT_E2E_SERVER must name a test installation with cfx and server-data.')
const key = readFileSync(join(install, 'server-data/server.cfg'), 'utf8').match(
  /^\s*sv_licenseKey\s+"?([a-z0-9_.-]{12,})/im
)?.[1]
if (!key) throw Error('Expected a configured test installation.')
const tag = randomBytes(6).toString('hex')
const passed = (message) => console.log('PASS', message)
const copyResource = (from, to) =>
  cpSync(from, to, { recursive: true, filter: (p) => !lstatSync(p).isSymbolicLink() })

await withDatabase(async (db) => {
  const home = mkdtempSync(join(tmpdir(), 'scout-counter-'))
  const root = join(home, 'server-data')
  const cfg = join(root, 'server.cfg')
  let server
  const stages = []
  const ui = []
  const errors = new Set()
  const milestones = new Set()
  const diagnostics = [
    [/scanning for resources/i, 'resource discovery'],
    [/authenticating server license/i, 'license check'],
    [/license key authentication succeeded/i, 'license accepted'],
    [/failed to authenticate|license key authentication failed|invalid license/i, 'license unavailable'],
    [/\b429\b|rate limit/i, 'rate limited'],
    [/could not resolve|timed out|curl error/i, 'connection issue'],
    [/failed to bind|address already in use/i, 'port in use'],
    [/started resource (?:oxmysql|feather-mysql)/i, 'driver loaded'],
    [/started resource scout_market_wallet/i, 'wallet loaded'],
    [/unable to connect to the database|access denied for user/i, 'database unavailable'],
    [/could not find resource|failed to start resource|couldn.t start resource/i, 'dependency failure'],
  ]
  try {
    mkdirSync(join(root, 'resources'), { recursive: true })
    copyResource(join(install, 'cfx'), join(home, 'cfx'))
    const m = await prepareMarket({ root, tag, db, copyResource, passed, headless: true, browser })
    const socket = createServer()
    socket.listen(0, '127.0.0.1')
    await once(socket, 'listening')
    const port = socket.address().port
    await new Promise((resolve) => socket.close(resolve))
    writeFileSync(
      cfg,
      [
        'endpoint_add_tcp "127.0.0.1:' + port + '"',
        'endpoint_add_udp "127.0.0.1:' + port + '"',
        'sv_master1 ""',
        'sv_endpointprivacy true',
        'sv_maxclients 1',
        'sv_hostname "Scout isolated checkout test"',
        'sets sv_projectName "Scout checkout"',
        'sets sv_projectDesc "Local handler test"',
        'set gamename rdr3',
        'sv_enforceGameBuild 1491',
        'set onesync on',
        'sv_licenseKey "' + key + '"',
        m.startup,
      ].join('\n'),
      { flag: 'wx' }
    )
    server = spawn(join(home, 'cfx/FXServer.exe'), ['+exec', 'server.cfg', '+set', 'gamename', 'rdr3'], {
      cwd: root,
      windowsHide: true,
      stdio: ['pipe', 'pipe', 'pipe'],
    })
    server.stdin.on('error', () => {})
    for (const stream of [server.stdout, server.stderr]) {
      let buffer = ''
      stream.setEncoding('utf8')
      stream.on('data', (s) => {
        const parts = (buffer + s).split(/\r?\n/)
        buffer = parts.pop().slice(-16384)
        for (const raw of parts) {
          const line = stripVTControlCharacters(raw)
          for (const [match, label] of diagnostics) if (match.test(line)) milestones.add(label)
          const code = line.match(/(?:CURL error|HTTP(?: status)?)[ :]+(\d{1,3})\b/i)
          if (code) milestones.add('connection status ' + code[1])
          const marker = line.match(
            new RegExp('MARKET' + tag + ' (READY|WALLET|STOPPED|(?:PASS|FAIL) [a-z]+(?: [a-z_]+)?)')
          )
          if (marker) stages.push(marker[1])
          if (browser) {
            const data = line.split('SCOUTUI' + tag + ' ')[1]
            if (data) {
              try {
                ui.push(JSON.parse(data))
              } catch {
                errors.add('unreadable fixture packet')
              }
            }
          }
          // Keep only fixture error locations. Never copy server output into a report.
          const error = line.match(
            /(?:SCRIPT ERROR: |Error parsing script )@((?:studio-market-[\w-]+|scout_market_wallet)\/[\w/.-]+:\d+)/
          )
          if (error) errors.add(error[1])
        }
      })
    }
    async function wait(stage, timeout = 18000) {
      const end = Date.now() + timeout
      while (Date.now() < end && server.exitCode === null) {
        const next = stages.shift()
        if (next) {
          assert.equal(next, stage)
          return
        }
        await delay(150)
      }
      throw Error(
        'FXServer did not report ' +
          stage +
          '. Startup: ' +
          ([...milestones].join(', ') || 'no milestones') +
          '. Errors in fixture files: ' +
          ([...errors].join(', ') || 'none observed')
      )
    }
    async function exercise(op) {
      server.stdin.write('market_' + tag + ' ' + op + '\n')
      await wait('PASS ' + op)
    }
    const rows = () =>
      db.query('SELECT purchase_id,product,item,quantity,amount,state,balance FROM ' + m.table + ' ORDER BY id')
    const sale = (state, balance, suffix = '') =>
      ['experiment-' + tag + suffix, m.product, 'bread', 1, 5, state, balance + '.00'].join('\t')
    await wait('WALLET', 185000)
    await wait('READY', 80000)
    writeFileSync(cfg, '# test configuration cleared\n')
    await exercise('logic')
    passed('FXServer dispatched local approvals to a simulated account. Only two authorized grants succeeded. Duplicate, missing, nested and failed calls did not grant an item.')
    const logic=db.query("SELECT status FROM scout_sample WHERE char_id='test:buyer' ORDER BY id")
    assert.equal(logic,'processed\nsecond')
    passed('Generated table and Logic steps selected zero, one and two rows, inserted a quoted value and updated only the matching player.')
    db.query("CREATE TRIGGER fail_insert BEFORE INSERT ON scout_sample FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='Scout disposable logic interruption'")
    await exercise('writefail')
    db.query('DROP TRIGGER fail_insert')
    db.query('RENAME TABLE scout_sample TO scout_sample_offline')
    await exercise('readfail')
    db.query('RENAME TABLE scout_sample_offline TO scout_sample')
    assert.equal(db.query('SELECT status FROM scout_sample ORDER BY id'), logic)
    passed('Interrupted a write and a read. Each named the failed step, skipped success and left both saved rows unchanged.')
    await exercise('initial')
    assert.equal(rows(), '')
    if (browser) {
      const { runBrowserCheckout } = await import('./market-browser.mjs')
      await runBrowserCheckout({ m, db, ui, server, wait, exercise, rows, passed, errors })
      assert.deepEqual([...errors], [])
      return
    }
    await exercise('first')
    assert.equal(rows(), sale('pending', 50))
    passed(
      'A simulated customer ordered Bread using the actual generated Lua, wallet exports, '+m.driver+' and MariaDB. One $5 debit, one loaf and one pending receipt after interrupting the final write.'
    )
    db.query('DROP TRIGGER fail_once')
    await exercise('retry')
    assert.equal(rows(), sale('complete', 45))
    passed('Retry synchronized just the receipt. No extra charge or grant.')
    // A restarting dependency can stop its dependants. A stopped resource needs ensure.
    server.stdin.write('stop ' + m.resource + '\n')
    await wait('STOPPED')
    server.stdin.write('restart scout_market_wallet\n')
    await wait('WALLET')
    server.stdin.write('ensure ' + m.resource + '\n')
    await wait('READY', 30000)
    await exercise('reopen')
    assert.equal(rows(), sale('complete', 45))
    passed('Restarted the wallet and shop. The same request returned one sale and $45.')
    await exercise('stale')
    assert.equal(rows(), sale('complete', 45))
    await exercise('refused')
    const baseline = sale('complete', 45) + '\n' + sale('refunded', 50, '-refusal')
    assert.equal(rows(), baseline)
    await exercise('uncertain')
    assert.equal(rows(), baseline + '\n' + sale('recovery', 45, '-unknown'))
    server.stdin.write('restart ' + m.resource + '\n')
    await wait('STOPPED')
    await wait('READY', 30000)
    await exercise('review')
    const reviewed = baseline + '\n' + sale('reviewed', 50, '-unknown')
    assert.equal(rows(), reviewed)
    passed('Rejected a stale request, refunded a failed grant and held uncertain stock across restart until explicit operator review.')
    db.query('CREATE TRIGGER slow_race BEFORE INSERT ON ' + m.table + ' FOR EACH ROW SET @scout_delay = SLEEP(0.35)')
    await exercise('race')
    db.query('DROP TRIGGER slow_race')
    assert.equal(rows(), reviewed + '\n' + sale('complete', 40, '-2'))
    passed('Overlapping purchases from two test accounts sold the last loaf once. The other account kept all its cash and received nothing.')
    for (const name of ['old', 'sold']) {
      await exercise(name)
      assert.equal(rows(), reviewed + '\n' + sale('complete', 40, '-2'))
    }
    passed(
      'An old request and a sold-out order preserved all four receipts and both completed purchases.'
    )
    assert.deepEqual([...errors], [])
  } finally {
    if (server?.pid && server.exitCode === null) {
      const done = once(server, 'exit')
      server.stdin.write('quit\n')
      const fallback = setTimeout(() => server.kill(), 14000)
      try {
        await done
      } finally {
        clearTimeout(fallback)
      }
    }
    assert.equal(dirname(realpathSync(home)), realpathSync(tmpdir()))
    assert(basename(home).startsWith('scout-counter-'))
    rmSync(home, { recursive: true, force: true, maxRetries: 25, retryDelay: 250 })
  }
})
passed('Stopped the temporary servers and removed their private test directories.')
