import { test, expect, type Page } from '@playwright/test'
import { readFileSync } from 'node:fs'

const contents = readFileSync('src/core/studio/runtime/menu.html', 'utf8')
const fixture = readFileSync('scripts/fixtures/live-market/menu.js', 'utf8')
const config = {
  recipe: 'shop',
  callback: 'placeOrder',
  ink: '#000',
  appearance: { lang: 'en', safe: 4, width: 520, anchor: 'center', accent: '#dea85a' },
}
const open = {
  action: 'open',
  title: 'Scout bakery',
  refresh: true,
  products: [
    { id: 'bread', label: 'Bread', price: 5, stock: 2 },
    { id: 'tea', label: 'Tea', price: 2 },
  ],
}
const stock = { action: 'stock', remaining: { bread: 2 } }
const order = {
  ok: true,
  code: 'complete',
  price: 5,
  productId: 'bread',
  balance: 45,
  remaining: 1,
  receiptPending: true,
  requestId: 'trial-1',
}

type Menu = Window & {
  calls: { name: string; data: unknown }[]
  finishOrder: (data: unknown) => void
  button: number
}
const send = (page: Page, data: unknown) =>
  page.evaluate((value) => {
    window.dispatchEvent(new MessageEvent('message', { data: value }))
  }, data)
const calls = (page: Page) => page.evaluate(() => (window as unknown as Menu).calls)

async function load(page: Page, probe = false) {
  const adapter = `<script>
    window.calls=[]
    window.GetParentResourceName=()=>'localtest'
    window.button=-1
    Object.defineProperty(navigator,'getGamepads',{value:()=>[
      {buttons:Array.from({length:14},(_,i)=>({pressed:i===window.button}))}
    ]})
    window.fetch=async(url,opts)=>{
      const name=url.split('/').pop()
      window.calls.push({name,data:JSON.parse(opts.body)})
      let data={ok:true}
      if(name==='placeOrder')data=await new Promise(resolve=>window.finishOrder=resolve)
      return new Response(JSON.stringify(data))
    }
  </script>`
  await page.setContent(
    contents.replace('/*SCOUT_MENU*/', JSON.stringify(config)).replace('<head>', '<head>' + adapter) +
      (probe ? '<script>' + fixture + '</script>' : '')
  )
  await expect(page.getByRole('dialog')).toBeHidden()
}

test('market probe checks the rendered price, stock, receipt and Escape with a stub NUI transport', async ({
  page,
}) => {
  await load(page, true)
  await send(page, { action: 'fixture', method: 'buy' })
  await send(page, open)
  await send(page, stock)
  await expect
    .poll(() => calls(page))
    .toEqual([
      { name: 'fixtureObserved', data: { stage: 'button', matches: true } },
      { name: 'placeOrder', data: { productId: 'bread' } },
    ])
  await page.evaluate(() => (window as unknown as Menu).finishOrder({ pending: true, requestId: 'trial-1' }))
  await send(page, { action: 'stock', remaining: { bread: 1 } })
  await send(page, { action: 'result', result: order })
  await expect(page.getByRole('dialog')).toBeHidden()
  expect((await calls(page)).slice(2)).toEqual([
    { name: 'fixtureObserved', data: { stage: 'result', matches: true, code: 'complete', id: 'trial-1' } },
    { name: 'close', data: {} },
  ])
})

test('a late HTTP result and a different request cannot settle the current order', async ({ page }) => {
  await load(page)
  await send(page, open)
  await send(page, stock)
  await page.getByRole('button', { name: /Buy Bread/ }).click()
  await page.keyboard.press('Escape')
  await send(page, { ...open, pending: { productId: 'bread', requestId: 'trial-1' } })
  await send(page, stock)
  const again = page.getByRole('button', { name: /Try again Bread/ })
  await expect(again).toBeEnabled()
  await page.evaluate(() => (window as unknown as Menu).finishOrder({ ok: false, code: 'sold' }))
  await send(page, { action: 'result', result: { ...order, requestId: 'trial-0' } })
  await expect(again).toBeEnabled()
  await expect(page.locator('#status')).not.toContainText('trial-0')
  await send(page, { action: 'result', result: order })
  await expect(page.locator('#status')).toContainText('trial-1')
  await expect(page.getByRole('button', { name: /Buy Bread/ })).toBeFocused()
})

test('controller navigation and activation honor button release and menu focus', async ({ page }) => {
  await load(page)
  const button = (n: number) =>
    page.evaluate((value) => {
      ;(window as unknown as Menu).button = value
    }, n)
  await send(page, open)
  await send(page, stock)
  await expect(page.getByRole('button', { name: /Buy Bread/ })).toBeFocused()
  await button(13)
  await expect(page.getByRole('button', { name: /Buy Tea/ })).toBeFocused()
  await button(-1)
  // Wait for the release to be observed by the gamepad poll, then press A.
  await page.waitForTimeout(220)
  await button(0)
  await expect.poll(() => calls(page)).toEqual([{ name: 'placeOrder', data: { productId: 'tea' } }])
  await button(-1)
  await page.waitForTimeout(220)
  await button(1)
  await expect(page.getByRole('dialog')).toBeHidden()
  expect(await calls(page)).toHaveLength(2)
})
