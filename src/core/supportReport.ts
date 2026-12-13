import type { RedLookupStats, SlmStatus } from '@/composables/useBackend'

// Never include raw values from a project, settings, error message, log or
// model endpoint. Keep categorical fields exhaustive and unknowns generic.
export function supportReport(
  version: string,
  status: string,
  model: SlmStatus | null | undefined,
  reference: RedLookupStats | null,
  desktop: boolean
): string {
  const knownVersion = /^\d{1,5}\.\d{1,5}\.\d{1,5}$/.test(version) ? version : 'unknown'
  const updates = ['idle', 'checking', 'available', 'downloading', 'ready', 'installing', 'current', 'error']
  const origin = reference?.origin
  const catalog = !reference ? 'unknown' : !reference.total ? 'empty'
    : origin === 'api-v1' ? 'API cache' : origin === 'folder' ? 'local folder' : 'previous install'
  const selection = !model ? 'unknown' : model.custom ? 'custom' : !model.model_present ? 'none'
    : model.release?.studio_active ? 'Studio v5' : 'local'
  const state = !model ? 'unknown' : model.loading ? 'starting' : !model.running ? 'stopped'
    : model.execution_mode === 'cpu_rdr2_guard' ? 'running on CPU during game' : 'running'
  return [
    'Scout IDE ' + knownVersion + ' beta',
    desktop ? 'Windows desktop' : 'Browser preview',
    'Updater · ' + (updates.includes(status) ? status : 'unknown'),
    'RedLookup · ' + catalog,
    'Local model · ' + selection + ' · ' + state,
  ].join('\n')
}
