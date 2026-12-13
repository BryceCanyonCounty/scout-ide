import { expect, test } from '@playwright/test'
import { pathToFileURL } from 'node:url'
import { resolve, join } from 'node:path'
import { readFileSync, writeFileSync } from 'node:fs'
import { prepareStudy, verifyStudy } from '../../scripts/prepare-study.mjs'

test('Every participant starts with the same bytes and the comparison detects unrelated changes', async ({
  browserName: _browserName,
}, info) => {
  const root = prepareStudy(info.outputPath('rounds'))
  for (const slot of ['C1', 'C2', 'C3', 'C4', 'C5', 'D1', 'D2', 'D3']) {
    expect(verifyStudy(join(root, slot), 'original').matched).toBe(true)
  }
  const developer = join(root, 'D1')
  const file = join(developer, 'resources', '[local]', 'orchard', 'config.lua')
  const changed = readFileSync(file, 'utf8').replace('Valentine Outpost', 'Orchard Counter')
  writeFileSync(file, changed)
  expect(verifyStudy(developer).matched).toBe(true)
  writeFileSync(file, changed.replace('base * 3', '15'))
  expect(verifyStudy(developer).differences).toEqual(['config.lua'])
  expect(verifyStudy(join(root, 'D2'), 'original').matched).toBe(true)
  expect(prepareStudy(info.outputPath('rounds'))).not.toBe(root)
})

test('The offline study distinguishes no observation, assisted completion and a timed first sale', async ({
  page,
}, info) => {
  const url = pathToFileURL(resolve('docs/usability/index.html')).href
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.context().setOffline(true)
  await page.goto(url)
  await expect(page.locator('#sales')).toHaveText('Awaiting observations')
  const slot = page.getByLabel('Participant folder')
  const start = page.getByRole('button', { name: 'Start task' })
  const stop = page.getByRole('button', { name: 'Stop timer' })
  const outcome = page.getByLabel('Outcome')
  await start.click()
  await expect(slot).toBeDisabled()
  await expect(outcome).toBeDisabled()
  await page.getByText('Staff gave help').click()
  await stop.click()
  await outcome.selectOption('complete')
  await expect(page.locator('#sales')).toHaveText('0 of 1 observed')
  await slot.selectOption('C2')
  await start.click()
  await stop.click()
  await outcome.selectOption('complete')
  await expect(page.locator('#sales')).toHaveText('1 of 2 observed')
  const download = page.waitForEvent('download')
  await page.getByText('Export JSON').click()
  const json = info.outputPath('round.json')
  await (await download).saveAs(json)
  const data = JSON.parse(readFileSync(json, 'utf8'))
  expect(Object.keys(data.observations)).toEqual(['C1/sale', 'C2/sale'])
  expect(Object.keys(data.observations['C1/sale']).sort()).toEqual([
    'code',
    'help',
    'hesitation',
    'ms',
    'outcome',
  ])
  data.observations['C2/sale'].ms = 600001
  await page.reload()
  await expect(page.locator('#sales')).toHaveText('Awaiting observations')
  const send = (data: unknown) =>
    page
      .locator('#file')
      .setInputFiles({
        name: 'round.json',
        mimeType: 'application/json',
        buffer: Buffer.from(JSON.stringify(data)),
      })
  await send(data)
  await expect(page.locator('#sales')).toHaveText('0 of 2 observed')
  data.observations['C2/sale'].name = 'ignore this extra field'
  await send(data)
  await expect(page.getByRole('alert')).toContainText('Could not load')
  await expect(page.locator('#sales')).toHaveText('0 of 2 observed')
  await slot.selectOption('D1')
  await expect(page.getByRole('heading', { name: 'Preserve custom Lua' })).toBeVisible()
  await page.getByRole('button', { name: 'Reconnect in game' }).click()
  await page.getByText('Observer criteria').click()
  await expect(page.locator('#criteria')).toContainText('observed RedM reconnect')
  await page.setViewportSize({ width: 390, height: 712 })
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
  expect(errors).toEqual([])
})
