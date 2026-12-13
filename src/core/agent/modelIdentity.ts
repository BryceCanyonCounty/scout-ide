import type { SlmStatus } from '@/composables/useBackend'
import pinned from '../../../src-tauri/local-model.json'
import scorecards from '../../../docs/evaluation/scorecard.json'

// The file name and the API alias are user-controlled. Neither identifies a build.
export function localResults(status?: SlmStatus | null) {
  return status?.custom ? measuredResults(status) : undefined
}

export function measuredResults(status?: SlmStatus | null) {
  const digest = status?.model_sha256?.toLowerCase()
  if (!status || !digest || !/^[\da-f]{64}$/.test(digest)) return
  const card = scorecards[digest as keyof typeof scorecards]
  if (card && card.bytes === status.model_bytes) return card
}

// The previous Scout 1 release shares the filename. Only use the release name
// for the published digest and byte count, even for a manually selected file.
const studioV5Sha256 = pinned.model.sha256

export function publishedModelName(status?: SlmStatus | null) {
  if (status?.model_sha256?.toLowerCase() === studioV5Sha256 && measuredResults(status)?.label === 'v5')
    return pinned.release
}

export function localCandidate(status?: SlmStatus | null) {
  const label = localResults(status)?.label
  return label && /^v[1-9]\d*$/.test(label) ? label : undefined
}

export function localName(status?: SlmStatus | null) {
  const release = publishedModelName(status)
  if (release) return release
  if (!status?.custom) return status?.model_tier || 'Scout 1.0'
  const match = localCandidate(status)
  if (match) return `Scout Studio ${match} · experimental`
  const digest = status.model_sha256
  return digest && /^[\da-f]{64}$/i.test(digest) ? `Local GGUF · ${digest.slice(0, 10)}` : 'Local GGUF'
}

export function localExecution(status?: SlmStatus | null) {
  if (!status?.running) {
    if (status?.loading) return 'Loading the model on this PC…'
    return status?.rdr2_running
      ? 'Game detected. Scout will request CPU mode on start.'
      : 'Scout will request graphics acceleration if available.'
  }
  if (status.execution_mode === 'cpu_rdr2_guard')
    return status.rdr2_running
      ? 'Started in CPU mode to leave room for the game.'
      : 'Started in CPU mode. Restart the model to try graphics acceleration.'
  if (status.execution_mode === 'gpu')
    return status.rdr2_running
      ? 'Started with graphics acceleration requested. Restart the model for CPU mode while playing.'
      : 'Started with graphics acceleration requested.'
  return 'Running locally.'
}
