import { test, expect } from '@playwright/test'
import { writeFileSync } from 'node:fs'
import AxeBuilder from '@axe-core/playwright'

for (const theme of ['dark', 'light'])
  test('Creator path labelled controls and contrast · ' + theme, async ({ page }, info) => {
    test.setTimeout(90000)
    page.setDefaultTimeout(6000)
    const reports: { screen: string; id: string; summary: string; selectors: string[] }[] = []
    async function inspect(screen: string) {
      await page.evaluate(() => document.fonts.ready.then(() => true))
      const { violations } = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
        .analyze()
      for (const v of violations) {
        reports.push({
          screen,
          id: v.id,
          summary: v.help,
          selectors: v.nodes.map((n) => n.target.join(' / ') + ' · ' + n.failureSummary),
        })
      }
    }
    await page.setViewportSize({ width: 1280, height: 820 })
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await page.route('https://map-tiles.b-cdn.net/**', (route) => route.abort())
    await page.addInitScript(
      (theme) => localStorage.setItem('scout-ide:prefs:v1', JSON.stringify({ theme })),
      theme
    )
    await page.goto('/')
    const begin = page.getByRole('button', { name: /Create something/ })
    await expect(begin).toBeVisible()
    await inspect('home')
    await begin.click()
    const wizard = page.getByRole('dialog')
    await wizard.getByLabel('Resource name').fill('river-bakery')
    await wizard.getByRole('button', { name: /^Shop\b/ }).click()
    await inspect('wizard')
    await wizard.getByRole('button', { name: 'Design in Studio' }).click()
    await expect(page.getByRole('heading', { name: 'River Bakery', exact: true })).toBeVisible()
    await expect(
      page.frameLocator('iframe[title="Generated player menu"]').getByRole('button', { name: /Buy Bread/ })
    ).toBeVisible()
    await inspect('shop')
    const nav = page.getByRole('navigation', { name: 'Connected activity' })
    await nav.getByRole('button', { name: 'Hold G', exact: true }).click()
    await expect(page.getByLabel('Press type')).toBeVisible()
    await inspect('prompt')
    const extra = page.getByRole('button', { name: 'Extra prompts', exact: true })
    await extra.click()
    await page.getByRole('button', { name: 'Add Prompt', exact: true }).click()
    await inspect('extra prompts')
    await page.getByRole('button', { name: 'Guided', exact: true }).click()
    await nav.getByRole('button', { name: 'River Bakery', exact: true }).click()
    await page.getByRole('button', { name: 'Offline grid' }).click()
    await expect(page.getByRole('slider', { name: /Approach preview/ })).toBeVisible()
    await inspect('map')
    await page
      .getByRole('navigation', { name: 'Resource parts' })
      .getByRole('button', { name: /Overview/ })
      .click()
    const goto = async (name: string) => nav.getByRole('button', { name, exact: true }).click()
    await goto('Menu')
    await expect(page.getByLabel('Menu controls')).toBeVisible()
    await inspect('menu')
    await goto('Records')
    await page.getByLabel('Receipt storage').selectOption('sql')
    await inspect('records')
    await goto('Logic')
    await page.getByRole('button', { name: 'Developer', exact: true }).click()
    await inspect('logic')
    await page.getByRole('button', { name: 'Custom graph', exact: true }).click()
    await page.getByRole('button', { name: 'Steps & tests', exact: true }).click()
    await inspect('custom graph')
    const parts = page.getByRole('navigation', { name: 'Resource parts' })
    await parts.getByRole('button', { name: /^Assets/ }).click()
    await expect(parts.getByRole('button', { name: /^Assets/ })).toHaveAttribute('aria-current', 'page')
    await inspect('assets')
    await parts.getByRole('button', { name: /^Database/ }).click()
    const tables = page.getByRole('button', { name: 'Custom tables', exact: true })
    if ((await tables.getAttribute('aria-pressed')) !== 'true') await tables.click()
    await inspect('custom tables')
    writeFileSync(info.outputPath('report.json'), JSON.stringify(reports, null, 2))
    await info.attach('accessibility.json', {
      body: JSON.stringify(reports, null, 2),
      contentType: 'application/json',
    })
    expect(reports).toEqual([])
  })
