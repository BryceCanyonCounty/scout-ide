import { test, expect, type Page } from '@playwright/test'

async function practice(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: /Create something/ }).click()
  const wizard = page.getByRole('dialog')
  await wizard.getByLabel('Resource name').fill('river-bakery')
  await wizard.getByRole('button', { name: /^Shop\b/ }).click()
  await wizard.getByRole('button', { name: 'Design in Studio' }).click()
  await expect(page.getByRole('heading', { name: 'River Bakery', exact: true })).toBeVisible()
  await expect(page.getByLabel('Player accounts')).toHaveValue('standalone')
  await expect(page.getByLabel('Database library')).toHaveCount(0)
}
for (const [width, height] of [
  [1480, 920],
  [1024, 680],
  [820, 615],
])
  test(
    'Practice shop at ' + width + ' × ' + height + ', edit and operate the generated menu',
    async ({ page }) => {
      await page.setViewportSize({ width, height })
      await page.emulateMedia({ reducedMotion: 'reduce', forcedColors: width === 820 ? 'active' : 'none' })
      const errors: string[] = []
      page.on('pageerror', (e) => errors.push(e.message))
      await practice(page)
      const guide = page.getByRole('region', { name: 'First sale' })
      await expect(guide).toContainText('The web preview shows sample replies')
      await expect(guide.getByRole('button', { name: 'Try a purchase' })).toBeDisabled()
      await expect(guide).toContainText('Buyer has $4')
      const frame = page.frameLocator('iframe[title="Generated player menu"]')
      const loaf = frame.getByRole('button', { name: /Buy Bread/ })
      await expect(loaf).toContainText('$5.00')
      await page.getByLabel('Total price ($)').fill('3')
      await expect(loaf).toContainText('$3.00')
      await expect(frame.getByRole('button', { name: /Coffee/ })).toContainText('$2.00')
      await page.getByRole('button', { name: 'Narrow', exact: true }).click()
      await loaf.click()
      await expect(frame.locator('#status')).toContainText('$3.00')
      await expect(page.getByText('Sample reply only. No Lua or server ran.')).toBeVisible()
      await expect(loaf).toBeFocused()
      await page.keyboard.press('ArrowDown')
      await expect(frame.getByRole('button', { name: /Coffee/ })).toBeFocused()
      await page.keyboard.press('Escape')
      await expect(frame.getByRole('dialog')).toBeHidden()
      await page.getByRole('button', { name: 'Reopen', exact: true }).click()
      await expect(loaf).toBeFocused()
      await page.getByLabel('Preview result').selectOption('full')
      await loaf.click()
      await expect(frame.locator('#status')).toContainText('Your bag is full')
      await page.getByLabel('Preview result').selectOption('sold')
      await expect(loaf).toBeDisabled()
      expect(await frame.locator('body').evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBe(true)
      expect(
        await page.locator('.activity-studio').evaluate((el) => el.scrollWidth <= el.clientWidth + 1)
      ).toBe(true)
      await page.getByRole('button', { name: 'Developer', exact: true }).click()
      await expect(page.getByText(/Stable product ID/)).toBeVisible()
      await expect(page.getByLabel('Total price ($)')).toHaveValue('3')
      await page.getByRole('button', { name: 'Run activity test' }).click()
      await expect(page.getByText(/Use Scout Desktop to run the exported Lua/)).toBeInViewport()
      expect(errors).toEqual([])
    }
  )
test('Live stock updates keep the order, keyboard focus and localized result together', async ({ page }) => {
  await practice(page)
  await page.getByLabel('Limit sales').check()
  await page.getByLabel('Total orders in stock').fill('2')
  const frame = page.frameLocator('iframe[title="Generated player menu"]')
  const bread = frame.getByRole('button', { name: /Buy Bread/ })
  await expect(bread).toContainText('2 left')
  const send = async (payload: unknown) =>
    frame
      .locator('body')
      .evaluate((_, value) => window.dispatchEvent(new MessageEvent('message', { data: value })), payload)
  const id = await bread.getAttribute('data-product')
  expect(id).toBeTruthy()
  const open = {
    action: 'open',
    title: 'Bakery',
    products: [
      { id, label: 'Bread', price: 5, stock: 2 },
      { id: 'tea', label: 'Tea', price: 2 },
    ],
    refresh: true,
  }
  await send(open)
  await expect(bread).toBeDisabled()
  await expect(bread).toContainText('Waiting')
  await send({ action: 'stock', remaining: { [id!]: 1 } })
  await expect(bread).toContainText('1 left')
  await expect(bread).toBeFocused()
  await send({ action: 'stock', remaining: { [id!]: 0 } })
  await expect(bread).toBeDisabled()
  await expect(frame.getByRole('button', { name: /Buy Tea/ })).toBeFocused()
  await send({ ...open, pending: { productId: id, requestId: 'retry-1' } })
  await send({ action: 'stock', remaining: { [id!]: 0 } })
  await expect(frame.getByRole('button', { name: /Try again Bread/ })).toBeEnabled()
  await send({
    action: 'result',
    result: {
      ok: true,
      productId: id,
      price: 5,
      balance: 45,
      remaining: 0,
      requestId: 'retry-1',
      receiptPending: true,
    },
  })
  await expect(frame.locator('#status')).toContainText('Balance $45.00 · Receipt pending')
  await expect(frame.locator('#status')).toContainText('retry-1')
  await expect(bread).toBeDisabled()
  await page.getByRole('button', { name: 'Menu', exact: true }).click()
  await page.getByLabel('Menu controls').selectOption('fr')
  await page.getByLabel('Preview result').selectOption('full')
  await frame.getByRole('button', { name: /Acheter Bread/ }).click()
  await expect(frame.locator('#status')).toContainText('Votre sac est plein')
  await send({ action: 'result', result: { ok: false, code: 'stock_review', productId: id } })
  await expect(frame.locator('#status')).toContainText('Stock en cours de vérification. Aucun débit.')
})

test('A rapid language switch replaces the preview and keeps the latest sample response', async ({ page }) => {
  await practice(page)
  await page.getByRole('button', { name: 'Menu', exact: true }).click()
  const locale = page.getByLabel('Menu controls')
  const frame = page.frameLocator('iframe[title="Generated player menu"]')
  await expect(frame.getByRole('button', { name: /Buy Bread/ })).toBeVisible()
  await locale.selectOption('es')
  await locale.selectOption('en')
  await locale.selectOption('fr')
  await page.getByLabel('Preview result').selectOption('full')
  await page.getByRole('button', { name: 'Narrow', exact: true }).click()
  await expect(frame.getByRole('button', { name: 'Fermer' })).toBeVisible()
  await frame.getByRole('button', { name: /Acheter Bread/ }).click()
  await expect(frame.getByRole('status').filter({ hasText: 'Votre sac est plein' })).toBeVisible()
  await locale.selectOption('en')
  await expect(frame.getByRole('button', { name: /Buy Bread/ })).toBeVisible()
})

test('Studio ignores window messages outside the sandboxed menu channel', async ({ page }) => {
  await practice(page)
  await page.getByRole('button', { name: 'Menu', exact: true }).click()
  const menu = page.locator('iframe[title="Generated player menu"]')
  const bread = menu.contentFrame().getByRole('button', { name: /Buy Bread/ })
  await expect(bread).toBeVisible()
  await bread.evaluate(() => new Promise<void>(resolve => {
    function ack(event: MessageEvent) {
      if (event.source === window && event.data === 'checked') {
        window.removeEventListener('message', ack)
        resolve()
      }
    }
    window.addEventListener('message', ack)
    window.postMessage({ action: 'close' }, '*')
    window.postMessage('checked', '*')
  }))
  await expect(bread).toBeVisible()
})

test('Feature switching preserves the selected product and what the player is shown', async ({ page }) => {
  await practice(page)
  await page
    .locator('.catalog')
    .getByRole('button', { name: /Lantern oil/i })
    .click()
  await page.getByLabel('Total price ($)').fill('9')
  await page.getByRole('button', { name: 'Menu', exact: true }).click()
  await page.getByLabel('Menu controls').selectOption('es')
  await expect(
    page
      .frameLocator('iframe[title="Generated player menu"]')
      .getByRole('button', { name: /Comprar Lantern oil/i })
  ).toContainText('9,00')
  await page.getByRole('button', { name: 'Records', exact: true }).click()
  await page.getByLabel('Receipt storage').selectOption('sql')
  await expect(page.getByText(/installation unverified/)).toBeVisible()
  await page
    .getByRole('navigation', { name: 'Resource parts' })
    .getByRole('button', { name: /Overview/ })
    .click()
  await expect(page.getByLabel('Total price ($)')).toHaveValue('9')
  await expect(page.getByLabel('Receipt storage')).toHaveValue('sql')
})

for (const scale of [1, 1.25, 1.5])
  test.describe('Studio at ' + scale * 100 + '%', () => {
    const width = Math.floor(1480 / scale)
    const height = Math.floor(920 / scale)
    test.use({ viewport: { width, height }, deviceScaleFactor: scale, reducedMotion: 'reduce' })
    test('The keyboard reaches the map, input settings and linked catalog with a long title', async ({
      page,
    }) => {
      const errors: string[] = []
      page.on('pageerror', (e) => errors.push(e.message))
      await practice(page)
      const capture = async (name: string) => {
        if (process.env.SCOUT_SCREENSHOTS)
          await page.screenshot({
            path: 'output/playwright/creator/' + name + '-' + scale * 100 + '.png',
            scale: 'css',
            animations: 'disabled',
          })
      }
      const nav = page.getByRole('navigation', { name: 'Connected activity' })
      const parts = page.getByRole('navigation', { name: 'Resource parts' })
      const go = async (name: string) => {
        const control = nav.getByRole('button', { name, exact: true })
        await control.focus()
        await page.keyboard.press('Enter')
      }
      await expect(
        page.frameLocator('iframe[title="Generated player menu"]').getByRole('button', { name: /Buy Bread/ })
      ).toBeVisible()
      await capture('overview')
      await go('Hold G')
      await page.getByLabel('Press type').selectOption('tap')
      await expect(nav.getByRole('button', { name: 'Tap G' })).toBeVisible()
      await capture('prompt')
      await page.route('https://map-tiles.b-cdn.net/**', (route) => route.abort())
      await go('River Bakery')
      await expect(page.getByText(/Tiles unavailable/)).toBeVisible()
      await page.getByRole('button', { name: 'Offline grid' }).click()
      await expect(page.getByText(/Tiles unavailable/)).toHaveCount(0)
      await expect(page.locator('.leaflet-host canvas.coordinate-grid').first()).toBeVisible()
      await expect(page.locator('.coord-float')).toContainText('-324.72, 803.20, 117.88')
      const approach = page.getByRole('slider', { name: /Approach preview/ })
      await expect(approach).toHaveCount(1, { timeout: 8000 })
      await approach.focus()
      await page.keyboard.press('End')
      await expect(page.getByText(/Out of range · limit/)).toBeVisible()
      await page.keyboard.press('Home')
      await expect(page.getByText(/Inside range · limit/)).toBeVisible()
      await capture('map')
      await parts.getByRole('button', { name: /Overview/ }).click()
      await page.getByLabel('Display name').fill('River Bakery and General Goods by the Valentine Station')
      await go('Menu')
      await page.getByLabel('Menu controls').selectOption('fr')
      await page.getByRole('button', { name: 'Narrow', exact: true }).click()
      const frame = page.frameLocator('iframe[title="Generated player menu"]')
      const close = frame.getByRole('button', { name: 'Fermer' })
      await expect(close).toBeVisible()
      await expect(frame.getByRole('heading', { name: /River Bakery and General/ })).toBeVisible()
      await close.focus()
      expect(
        await close.evaluate((el) => {
          const text = document.createRange()
          text.selectNodeContents(el)
          return text.getClientRects().length
        })
      ).toBe(1)
      expect(await frame.locator('#panel').evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBe(true)
      await capture('menu')
      expect(errors).toEqual([])
    })
  })
