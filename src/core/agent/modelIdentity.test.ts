import { it, expect } from 'vitest'
import type { SlmStatus } from '@/composables/useBackend'
import { models } from '../../../docs/evaluation/training.json'
import { models as references } from '../../../docs/evaluation/reference.json'
import { localCandidate, localExecution, localName, localResults, measuredResults, publishedModelName } from './modelIdentity'

const status: SlmStatus = {
  running: false,
  loading: false,
  custom: true,
  port: 47322,
  endpoint: '',
  model_tier: 'Scout Custom',
  model_path: 'C:/example/scout-1-lite.gguf',
  model_present: true,
  llama_server_present: true,
  rdr2_running: false,
  execution_mode: 'standby',
}
it('recognises measured artifacts independently of their filenames and runtime aliases', () => {
  for (const [id, entry] of Object.entries(models)) {
    const selected = { ...status, model_bytes: entry.bytes, model_sha256: entry.sha256.gguf }
    expect(localName(selected)).toBe(id === 'v5' ? 'Scout 1 Studio v5' : `Scout Studio ${id} · experimental`)
    expect(localCandidate({ ...selected, custom: false })).toBeUndefined()
    expect(localCandidate({ ...selected, model_bytes: entry.bytes - 1 })).toBeUndefined()
    expect(localCandidate({ ...selected, model_sha256: entry.sha256.gguf.slice(0, 16) })).toBeUndefined()
  }
  expect(localName(status)).toBe('Local GGUF')
})
it('identifies the published file in both locations without trusting its name or alias', () => {
  const file = { ...status, model_path: 'C:/installed/scout-1-q4_k_m.gguf', model_tier: 'Scout 1.0' }
  for (const custom of [true, false]) {
    const selected = {
      ...file,
      custom,
      model_bytes: models.v5.bytes,
      model_sha256: models.v5.sha256.gguf.toUpperCase(),
    }
    expect(localName(selected)).toBe('Scout 1 Studio v5')
    expect(publishedModelName({ ...selected, model_bytes: selected.model_bytes - 1 })).toBeUndefined()
    expect(publishedModelName({ ...selected, model_sha256: models.v4.sha256.gguf })).toBeUndefined()
    expect(publishedModelName({ ...file, custom })).toBeUndefined()
    expect(
      publishedModelName({
        ...file,
        custom,
        model_bytes: references.Installed.bytes,
        model_sha256: references.Installed.sha256.gguf,
      })
    ).toBeUndefined()
  }
})

it('reports outcomes only for the measured file including its size', () => {
  const selected = {
    ...status,
    model_sha256: models.v5.sha256.gguf.toUpperCase(),
    model_bytes: models.v5.bytes,
  }
  expect(localResults(selected)).toMatchObject({
    label: 'v5',
    focused: { code: { passed: 21, total: 36 }, build: { passed: 8, total: 8 } },
    all: { build: { passed: 4, total: 8 } },
    direct: { passed: 22, total: 36 },
    field: { passed: 11, total: 24 },
    workshop: { passed: 16, total: 22 },
  })
  expect(localResults({ ...selected, model_bytes: 0 })).toBeUndefined()
  expect(localResults({ ...selected, model_sha256: 'a'.repeat(64) })).toBeUndefined()
  expect(localResults({ ...selected, model_sha256: 'constructor' })).toBeUndefined()
})
it('matches the reference files without converting them to experimental candidates', () => {
  for (const [label, m] of Object.entries(references)) {
    const installed = { ...status, custom: false, model_sha256: m.sha256.gguf, model_bytes: m.bytes }
    expect(measuredResults(installed)?.label).toBe(label)
    expect(measuredResults({ ...installed, model_bytes: m.bytes - 1 })).toBeUndefined()
    expect(localCandidate({ ...installed, custom: true })).toBeUndefined()
    expect(localName({ ...installed, custom: true })).toMatch(/^Local GGUF/)
  }
})
it('distinguishes launch policy from newly detected games', () => {
  const running = { ...status, running: true }
  expect(localExecution({ ...status, rdr2_running: true })).toContain('on start')
  expect(localExecution({ ...running, execution_mode: 'gpu', rdr2_running: true })).toContain('Restart')
  expect(localExecution({ ...running, execution_mode: 'cpu_rdr2_guard' })).toContain('Started in CPU mode')
})
