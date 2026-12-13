import { type BlipItem, type MapFeature, mapLayerInfo } from '@/components/map/mapStudioModel'
import { luaData } from './compiler'
import program from './runtime/places.lua?raw'
export type PlaceRole = 'ped' | 'vehicle' | 'prop' | 'blip'
export function displayModel(model: string) {
  return (
    model
      .replace(/^(a_[cmuf]_|[ups]_)/i, '')
      .replace(/_?\d{2,3}x?$/, '')
      .replace(/_/g, ' ')
      .trim()
      .replace(/\b[a-z]/g, (c) => c.toUpperCase()) || model
  )
}
export function createPlacement(at: BlipItem, role: PlaceRole, model: string, heading: number): BlipItem {
  return {
    id: crypto.randomUUID(),
    kind: 'blip',
    role,
    model: role === 'blip' ? undefined : model,
    sprite: role === 'blip' ? model : 'blip_shop_store',
    x: at.x,
    y: at.y,
    z: at.z,
    heading,
    anchorId: at.id,
    label: displayModel(model),
    color: mapLayerInfo(role).color,
    group: at.group || at.label,
    freeze: true,
    streamDistance: 70,
    cleanup: 'leave',
  }
}
export function snap(n: number, increment: number) {
  return Math.round((increment > 0 ? Math.round(n / increment) * increment : n) * 100) / 100
}
export function followAnchor(features: MapFeature[], id: string, offset: { x: number; y: number; z: number }) {
  const visited = new Set([id])
  function move(parent: string) {
    for (const f of features)
      if (f.kind === 'blip' && !f.source && f.anchorId === parent && !visited.has(f.id)) {
        visited.add(f.id)
        f.x = snap(f.x + offset.x, 0)
        f.y = snap(f.y + offset.y, 0)
        f.z = snap(f.z + offset.z, 0)
        move(f.id)
      }
  }
  move(id)
}
export function compilePlaces(features: MapFeature[]) {
  const errors: string[] = []
  const linked: MapFeature[] = []
  for (const p of features) {
    if (p.source) continue
    const events = Object.fromEntries(Object.entries(p.events || {}).filter(([, v]) => v))
    const label = p.kind === 'blip' ? p.label : p.name
    const model = p.kind === 'blip' && p.role && ['ped', 'vehicle', 'prop'].includes(p.role)
    const bound = Object.keys(events).length > 0
    if (!Object.values(events).every((v) => typeof v === 'string' && /^[\w:.-]{1,96}$/.test(v)))
      errors.push('Choose valid event names at ' + label + '.')
    if (p.kind === 'polyzone') {
      if (p.points.length < 3 || !p.points.every((v) => [v.x, v.y].every(Number.isFinite)))
        errors.push('Place at least three valid corners at ' + label + '.')
    } else if (![p.x, p.y, p.z].every(Number.isFinite)) errors.push('Enter coordinates for ' + label + '.')
    if (
      (p.kind === 'box' || p.kind === 'polyzone') &&
      (![p.minZ, p.maxZ].every(Number.isFinite) || p.minZ >= p.maxZ)
    )
      errors.push('Check the height range at ' + label + '.')
    if (p.kind === 'box' && ![p.length, p.width].every((n) => Number.isFinite(n) && n > 0))
      errors.push('Check the dimensions at ' + label + '.')
    if (
      (p.kind === 'circle' || p.kind === 'blip') &&
      (!Number.isFinite(p.radius ?? 2.5) || (p.radius ?? 2.5) <= 0)
    )
      errors.push('Enter a positive radius for ' + label + '.')
    if (p.kind === 'blip') {
      if (p.anchorId && !features.some((f) => f.kind === 'blip' && f.id === p.anchorId))
        errors.push('Choose a new anchor for ' + label + '.')
      if (
        model &&
        (!/^[\w-]{1,80}$/.test(p.model || '') ||
          !Number.isFinite(p.streamDistance ?? 70) ||
          (p.streamDistance ?? 70) < 5 ||
          (p.streamDistance ?? 70) > 500)
      )
        errors.push('Check the model and loading distance for ' + label + '.')
    }
    if (!bound && !model) continue
    linked.push({
      ...p,
      events: bound ? events : undefined,
      ...(p.kind === 'blip'
        ? {
            model: model ? p.model : undefined,
            radius: p.radius ?? 2.5,
            streamDistance: p.streamDistance ?? 70,
            cleanup: p.cleanup ?? 'leave',
            freeze: p.freeze !== false,
          }
        : {}),
    })
  }
  return {
    errors,
    client: linked.length ? program.replace('-- PLACE_DATA', () => luaData(linked)) : '',
    linked,
  }
}
