import { findLinkedFiles } from '../../src/components/nui/linkedFiles'
import { test, expect } from '@playwright/test'
import { compileVisualNuiHtml, createDefaultWidget } from '../../src/components/nui/nuiDesignerModel'

test('exported custom menu starts hidden, uses safe areas and recovers focus after a single request', async ({
  page,
}) => {
  const first = {
    ...createDefaultWidget('button', 30, 54, 1),
    text: 'Order',
    callbackName: 'basket',
    callbackPayload: '{"item":"oats","gift":false}',
    translations: { es: 'Pedir' },
    pinX: 'left' as const,
  }
  const last = {
    ...createDefaultWidget('button', 510, 54, 2),
    text: 'Cancel',
    callbackName: 'close',
    pinX: 'right' as const,
  }
  const errors: string[] = []
  page.on('pageerror', (err) => errors.push(err.message))
  await page.setViewportSize({ width: 1200, height: 530 })
  const harness = `<script>
      window.GetParentResourceName=()=> 'testmenu'
      window.entries=[]
      window.fetch=async(url,opt)=>{
        window.entries.push({url,data:JSON.parse(opt.body)})
        await new Promise(done=>setTimeout(done,110))
        return new Response('{"ok":true}')
      }
    </script>`
  await page.setContent(compileVisualNuiHtml([first, last], 'testmenu').replace('<head>', '<head>' + harness))
  const menu = page.locator('#nui-root')
  await expect(menu).toBeHidden()
  await page.evaluate(() => window.postMessage({ action: 'open', locale: 'es' }, '*'))
  const order = page.getByRole('button', { name: 'Pedir' })
  await expect(order).toBeFocused()
  const button = page.getByRole('button', { name: 'Cancel' })
  await page.keyboard.press('ArrowDown')
  await expect(button).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(order).toBeFocused()
  const left = await order.boundingBox(),
    right = await button.boundingBox()
  expect(left!.x).toBeGreaterThanOrEqual(48)
  expect(right!.x + right!.width).toBeLessThanOrEqual(1152)
  await order.evaluate((el) => {
    ;(el as HTMLButtonElement).click()
    ;(el as HTMLButtonElement).click()
  })
  await expect(order).toBeEnabled()
  await page.keyboard.press('Escape')
  await expect(menu).toBeHidden()
  expect(await page.evaluate(() => (window as unknown as { entries: unknown[] }).entries)).toEqual([
    { url: 'https://testmenu/basket', data: { item: 'oats', gift: false } },
    { url: 'https://testmenu/close', data: { reason: 'escape' } },
  ])
  await page.setViewportSize({ width: 480, height: 710 })
  await page.evaluate(() => window.postMessage({ action: 'open' }, '*'))
  await expect(page.getByRole('button', { name: 'Order' })).toBeFocused()
  await expect(button).toBeInViewport()
  await button.click()
  await expect(menu).toBeHidden()
  expect(errors).toEqual([])
})

test('file hints inspect inert markup without loading linked content', async ({ page }) => {
  const requests: string[] = []
  await page.route('**/*', route => {
    requests.push(route.request().url())
    return route.abort()
  })
  const files = await page.evaluate(findLinkedFiles, `
    <!-- <img src="ignored.png"> -->
    <script>const text = '<img src="example.png">'</script >
    <script src="client.js"></script><link href="theme.css">
    <img src="https://example.org/never.png"><img src="icon.png"><img src="icon.png">
    <audio src="nui://music/start.ogg"></audio>`)
  expect(files).toEqual(['client.js', 'theme.css', 'icon.png', 'nui://music/start.ogg'])
  expect(requests).toEqual([])
})
