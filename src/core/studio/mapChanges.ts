import { featureValues, parseSpatialFeaturesFromLua, type MapFeature } from '@/components/map/mapStudioModel'
import { applyLiterals, revision, type SourceChange } from './literals'

function renderLiteral(key: string, raw: string, value: string) {
  if (/^['"]/.test(raw)) {
    if (!value.trim() || Array.from(value).some((ch) => ch.charCodeAt(0) < 32))
      throw new Error('Use a single line for the location name.')
    const quote = raw[0]
    return quote + value.replaceAll('\\', '\\\\').replaceAll(quote, '\\' + quote) + quote
  }
  if (/^(true|false)$/.test(raw) && /^(true|false)$/.test(value)) return value
  if (
    !/^-?\d+(?:\.\d+)?$/.test(value) ||
    !Number.isFinite(Number(value)) ||
    (['width', 'length', 'radius'].includes(key) && Number(value) <= 0)
  )
    throw new Error(`Check the value for ${key}.`)
  return value
}

export function changedMapFields(f: MapFeature) {
  const baseline = f.source?.baseline
  if (!baseline) return []
  return Object.entries(featureValues(f)).filter(([key, value]) => baseline[key] !== value)
}

/** Reparse the staged version before writing. Edits in a configuration file may also have moved a point. */
export function patchMapFile(features: MapFeature[], original: string, staged: string) {
  const digest = revision(original)
  const source = features[0].source!
  if (features.some((f) => f.source?.revision !== digest))
    throw new Error(`${source.fileName} changed on disk. Reopen it before editing the map.`)
  const imported =
    staged === original ? null : parseSpatialFeaturesFromLua(staged, source.filePath, source.fileName)
  const edits: SourceChange[] = []
  for (const f of features) {
    const s = f.source!
    const current = imported ? imported[s.ordinal!]?.source : s
    for (const [key, value] of changedMapFields(f)) {
      const field = current?.fields?.[key]
      if (!field) throw new Error(`${s.fileName} · ${key} is view only. Edit it directly in code.`)
      if (field.value !== s.fields?.[key]?.value && field.value !== value)
        throw new Error('A map field and a logic step changed the same setting.')
      edits.push({ field, next: renderLiteral(key, field.raw, value) })
    }
  }
  const result = applyLiterals(staged, edits)
  const restored = parseSpatialFeaturesFromLua(result, source.filePath, source.fileName)
  for (const f of features) {
    const next = restored[f.source!.ordinal!]
    if (!next || next.kind !== f.kind) throw new Error('The map could not be read back. No files were changed.')
    const actual = featureValues(next)
    for (const [key, value] of changedMapFields(f)) {
      if (actual[key] !== value) throw new Error(`Could not verify ${key} after reopening the planned changes.`)
    }
    f.source = next.source
    // The role and icon may be inferred from another file's use sites. Keep the displayed baseline.
    f.source!.baseline = featureValues(f)
  }
  return result
}
