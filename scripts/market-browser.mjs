// A generated shop, an actual FXServer and an isolated headless page. Only the
// game natives, player and NUI transport are simulated. No running app is used.
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { chromium, expect } from '@playwright/test'

export async function runBrowserCheckout({ m, db, ui, server, wait, exercise, rows, passed, errors }) {
  const out = 'output/playwright/market-headless'+(m.driver==='oxmysql'?'':'-'+m.driver)
  mkdirSync(out, { recursive: true })
  const html = readFileSync(join(m.folder, 'html/index.html'), 'utf8')
  const browser = await chromium.launch({ headless: true, channel: process.env.CI ? undefined : 'chrome' })
  const input = (op) => server.stdin.write('market_ui_' + m.tag + ' ' + op + '\n')
  const stages = []
  const calls = []
  const next = async (kind, predicate = () => true, timeout = 18000) => {
    const end = Date.now() + timeout
    while (Date.now() < end && server.exitCode === null) {
      assert.deepEqual([...errors], [])
      const index = ui.findIndex((row) => row.kind === kind && predicate(row.data))
      if (index >= 0) return ui.splice(index, 1)[0].data
      await delay(40)
    }
    throw Error(
      'Missing ' +
        kind +
        ' packet. Received ' +
        ui
          .map((r) => r.kind + (r.data.action ? ' ' + r.data.action : ''))
          .slice(-12)
          .join(', ')
    )
  }
  const message = async (page, action) => {
    const result = await next('message', (data) => data.action === action)
    await page.evaluate((data) => globalThis.dispatchEvent(new MessageEvent('message', { data })), result)
    return result
  }
  const sale = (id, state, balance) => [id, m.product, 'bread', 1, 5, state, balance + '.00'].join('\t')
  const load = async () => {
    const page = await browser.newPage({ viewport: { width: 1024, height: 680 } })
    page.on('pageerror', (err) => errors.add(err.name))
    await page.exposeFunction('scoutLocalMenu', async (url, body) => {
      if (url === 'https://' + m.resource + '/close') {
        assert.deepEqual(body, {})
        input('close')
        calls.push('close')
      } else {
        assert.equal(url, 'https://' + m.resource + '/' + m.callback)
        assert.deepEqual(body, { productId: m.product })
        assert.match(m.product, /^[\w-]{1,64}$/)
        input('buy ' + m.product)
        calls.push('order')
      }
      return await next('ack')
    })
    const adapter =
      '<script>window.GetParentResourceName=()=>' +
      JSON.stringify(m.resource) +
      ';' +
      'window.fetch=async(url,opts)=>new Response(JSON.stringify(await window.scoutLocalMenu(url,JSON.parse(opts.body))))</script>'
    await page.setContent(html.replace('<head>', '<head>' + adapter))
    await expect(page.getByRole('dialog')).toBeHidden()
    return page
  }
  const enter = async (page, remaining) => {
    input('hold')
    await next('focus', (data) => data.focused)
    const opened = await message(page, 'open')
    assert.equal(opened.refresh, true)
    assert.equal(opened.products[0].id, m.product)
    assert.equal(opened.products[0].price, 5)
    assert.equal((await message(page, 'stock')).remaining[m.product], remaining)
    const row = page.locator('#list button').first()
    await expect(row).toBeFocused()
    await expect(row).toContainText(remaining + ' left')
    await expect(row).toContainText('$5.00')
    return opened
  }
  const stop = async (page) => {
    server.stdin.write('stop ' + m.resource + '\n')
    await wait('STOPPED')
    await next('deleted')
    await next('focus', (data) => !data.focused)
    await message(page, 'close')
    await expect(page.getByRole('dialog')).toBeHidden()
    await page.close()
  }
  const checkTrace = (id, required) => {
    const rows = ui.filter((r) => r.kind === 'trace' && r.data.requestId === id).map((r) => r.data)
    for (const row of rows) {
      assert.equal(row.revision, m.revision)
      assert.equal(row.resource, m.resource)
    }
    const sequence = rows.map((r) => (r.stage === 'menu' ? 'menu-' + r.code : r.stage))
    assert.deepEqual(sequence, required)
    stages.push({ requestId: id, steps: rows.map((r) => ({ stage: r.stage, code: r.code })) })
  }
  try {
    const first = await load()
    const opened = await enter(first, 2)
    assert(!opened.pending)
    await expect(first.locator('#list button').first()).toContainText('Buy Bread')
    input('drop')
    await next('armed')
    await first.keyboard.press('Enter')
    const lost = await next('lost')
    assert.equal(lost.code, 'complete')
    assert.equal(lost.pending, true)
    assert.match(lost.requestId, /^[\w-]{1,64}$/)
    assert.equal((await message(first, 'stock')).remaining[m.product], 1)
    await expect(first.locator('#status')).toContainText('Waiting')
    await exercise('one')
    assert.equal(rows(), sale(lost.requestId, 'pending', 50))
    await first.screenshot({ path: join(out, 'interrupted.png') })
    passed(
      'Headless Chromium used the generated button. The Lua callback charged $5 on FXServer. Interrupted SQL and dropped the answer after one grant.'
    )
    await stop(first)
    // A fresh browser and restarted dependencies have no in-memory intent.
    server.stdin.write('restart scout_market_wallet\n')
    await wait('WALLET')
    db.query('DROP TRIGGER fail_once')
    server.stdin.write('ensure ' + m.resource + '\n')
    await wait('READY', 30000)
    const second = await load()
    const resumed = await enter(second, 1)
    assert.equal(resumed.pending.requestId, lost.requestId)
    await expect(second.locator('#list button').first()).toContainText('Try again Bread')
    await second.screenshot({ path: join(out, 'retry.png') })
    await second.keyboard.press('Enter')
    const replay = (await message(second, 'result')).result
    assert.equal(replay.requestId, lost.requestId)
    assert.equal(replay.replay, true)
    assert.equal(replay.balance, 45)
    assert(!replay.receiptPending)
    await expect(second.locator('#status')).toContainText('$45.00')
    await exercise('one')
    assert.equal(rows(), sale(lost.requestId, 'complete', 45))
    await second.screenshot({ path: join(out, 'recovered.png') })
    passed(
      'Restarted the shop, wallet and page. Try again used the same request, synchronized SQL and showed $45 with one loaf.'
    )
    const fresh = [
      'menu-selected',
      'submit',
      'receive',
      'validate',
      'journal',
      'charge',
      'grant',
      'receipt',
      'response',
    ]
    checkTrace(lost.requestId, [
      ...fresh,
      'menu-opened',
      'menu-selected',
      'submit',
      'receive',
      'receipt',
      'replay',
      'response',
      'reply',
    ])
    await second.keyboard.press('Escape')
    await next('focus', (r) => !r.focused)
    await message(second, 'close')
    await expect(second.getByRole('dialog')).toBeHidden()
    const reopened = await enter(second, 1)
    assert(!reopened.pending)
    await second.keyboard.press('Enter')
    assert.equal((await message(second, 'stock')).remaining[m.product], 0)
    const result = (await message(second, 'result')).result
    assert.equal(result.balance, 40)
    assert.notEqual(result.requestId, lost.requestId)
    assert(!result.replay)
    await expect(second.locator('#list button').first()).toBeDisabled()
    await expect(second.locator('#list button').first()).toContainText('Sold out')
    await expect(second.locator('#status')).toContainText('$40.00')
    await exercise('two')
    assert.equal(rows(), sale(lost.requestId, 'complete', 45) + '\n' + sale(result.requestId, 'complete', 40))
    checkTrace(result.requestId, [...fresh, 'reply'])
    assert.deepEqual(calls, ['order', 'order', 'close', 'order'])
    await second.screenshot({ path: join(out, 'sold-out.png') })
    await stop(second)
    assert.deepEqual([...errors], [])
    writeFileSync(
      join(out, 'evidence.json'),
      JSON.stringify(
        {
          run: new Date().toISOString(),
          revision: m.revision,
          resource: m.resource,
          engine: 'FXServer + '+m.driver+' + MariaDB + headless Chromium',
          simulated: ['player', 'game natives', 'NUI transport', 'client network'],
          stages,
          calls,
          result: { orders: 2, charged: 10, held: 2, remaining: 0, balance: 40, receipts: 2 },
        },
        null,
        2
      )
    )
    passed(
      'A fresh order used the last stock. Verified two charge and grant pairs, both receipts, Escape, two focus releases on stop and prompt cleanup at the simulated game boundary.'
    )
  } finally {
    await browser.close()
  }
}
