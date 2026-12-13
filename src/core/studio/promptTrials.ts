import type { SimResult } from '@/composables/useBackend'
import type { PromptItem } from '@/composables/useResourceProject'
import type { MapFeature } from '@/components/map/mapStudioModel'
import type { Scenario, Step } from './simulation'
import { promptEvent } from './promptLinks'
import type { Interaction } from './interaction'
import promptFixture from './runtime/promptFixture.lua?raw'

type Build = { configLua: string; clientLua: string; res: string; errors: string[] }
export type PromptTrial = { title: string; task: Scenario }
export function promptTrials(
  p: PromptItem,
  points: MapFeature[],
  files: Build,
  style: 'native' | 'kibook' | 'bcc',
  design: Interaction | null
): PromptTrial[] {
  if (files.errors.length) throw Error(files.errors.join(' '))
  const place = points.find((pt) => pt.kind === 'blip' && pt.id === p.locationId)
  if (p.locationId && place?.kind !== 'blip') throw Error('Choose a place for ' + p.label + '.')
  const control = Number(p.controlHash)
  const at = place?.kind === 'blip' ? [place.x, place.y, place.z] : [0, 0, 0]
  const scripts = [
    { path: 'config.lua', code: files.configLua },
    ...(style === 'native'
      ? []
      : [{ path: 'prompt-fixture.lua', code: "ScoutPromptLibrary='" + style + "'\n" + promptFixture }]),
    { path: 'client/main.lua', code: files.clientLua },
  ]
  const trials: PromptTrial[] = []
  function trial(title: string, hit: boolean, completed: PromptItem['mode'], key = control, coords = at) {
    const count = hit ? 1 : 0
    const expect: Step['expect'] = [{ kind: 'prompt', name: String(control), args: [p.mode], count }]
    if (p.action === 'menu') {
      expect.push(
        { kind: 'call', name: 'SetNuiFocus', args: [true, true], count },
        { kind: 'call', name: 'SendNUIMessage', args: [{ action: 'open' }], count }
      )
    } else if (p.action === 'job' && !p.event?.trim() && design?.recipe === 'delivery') {
      expect.push({
        kind: 'server',
        name: files.res + ':order',
        args: [{ productId: design.products[0].id }],
        count,
      })
    } else if (p.action === 'display') {
      expect.push({ kind: 'local', name: files.res + ':prompt:' + p.id, count: 0 })
    } else {
      expect.push({ kind: 'local', name: promptEvent(p, files.res), args: [p.id, p.label], count })
    }
    trials.push({
      title,
      task: {
        side: 'client',
        scripts,
        control: key,
        completed,
        coords,
        dispatch_local: true,
        actions: [{ kind: 'startup', name: '', expect }],
      },
    })
  }
  trial((p.mode === 'hold' ? 'Hold ' : 'Tap ') + p.keyHint, true, p.mode)
  trial('Other key', false, p.mode, 0)
  trial('Other press type', false, p.mode === 'tap' ? 'hold' : 'tap')
  if (place)
    trial(
      'Far away',
      false,
      p.mode,
      control,
      at.map((n) => n + 100000)
    )
  return trials
}

export async function checkPrompt(
  trials: PromptTrial[],
  resource: string,
  run: (resource: string, task: Scenario) => Promise<SimResult>
) {
  for (const { title, task } of trials) {
    const result = await run(resource, task)
    const checks = result.evidence?.checks
    const failed = checks?.find((c) => !c.passed)
    if (!result.ok || failed || !checks?.length || checks.length !== task.actions?.[0]?.expect.length) {
      throw Error(
        title +
          ' · ' +
          (result.error ||
            (failed ? failed.expected + ' · ' + failed.observed : 'Missing prompt observations.'))
      )
    }
  }
  return trials.map((t) => t.title)
}
