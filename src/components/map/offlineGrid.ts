import L from 'leaflet'
import { RDR2_LAT_OFFSET, RDR2_LNG_OFFSET, RDR2_SCALE, RDR3_LANDMARKS } from './mapStudioModel'

/** A local underlay for slow, unavailable or deliberately disabled imagery.
 * Draw across tile boundaries in world space to keep marks fixed when panning.
 * Towns are known reference points. No terrain or ground height is inferred.
 */
export class CoordinateGrid extends L.GridLayer {
  override createTile(coords: L.Coords): HTMLCanvasElement {
    const tile = document.createElement('canvas')
    tile.className = 'coordinate-grid'
    const size = this.getTileSize().x
    const dpr = Math.min(2, Math.max(1, window.devicePixelRatio))
    tile.width = tile.height = Math.round(size * dpr)
    const ctx = tile.getContext('2d')
    if (!ctx) return tile
    ctx.scale(dpr, dpr)
    ctx.fillStyle = '#1a1a18'
    ctx.fillRect(0, 0, size, size)

    const zoom = 2 ** coords.z
    const step = RDR2_SCALE * zoom
    const originX = RDR2_LNG_OFFSET * zoom - coords.x * size
    const originY = -RDR2_LAT_OFFSET * zoom - coords.y * size
    const px = (x: number) => originX + step * x
    const py = (y: number) => originY - step * y
    const major = [50, 100, 200, 250, 500, 1000, 2000, 5000].find((n) => n * step >= 98) ?? 5000
    const minor = major / 5
    const x0 = Math.floor(-originX / major) * major
    const y0 = Math.ceil(originY / major) * major
    const xs: number[] = []
    const ys: number[] = []
    for (let x = x0; px(x) <= size + 1; x += minor) {
      ctx.fillStyle = x % major ? '#242523' : '#383a34'
      ctx.fillRect(Math.round(px(x)), 0, 1, size)
      if (x % major === 0) xs.push(x)
    }
    for (let y = y0; py(y) <= size + 1; y -= minor) {
      ctx.fillStyle = y % major ? '#242523' : '#383a34'
      ctx.fillRect(0, Math.round(py(y)), size, 1)
      if (y % major === 0) ys.push(y)
    }
    ctx.font = '10px Consolas, monospace'
    for (const x of xs)
      for (const y of ys) {
        const u = Math.round(px(x)),
          v = Math.round(py(y))
        ctx.fillStyle = '#716e61'
        ctx.fillRect(u - 3, v, 7, 1)
        ctx.fillRect(u, v - 3, 1, 7)
        ctx.fillStyle = '#999789'
        ctx.fillText(x + ', ' + y, u + 6, v + 14)
      }

    ctx.font = '600 13px "Segoe UI", sans-serif'
    ctx.lineJoin = 'round'
    ctx.lineWidth = 4
    for (const town of RDR3_LANDMARKS) {
      const x = px(town.x),
        y = py(town.y)
      if (x < -135 || y < -24 || x > size + 10 || y > size + 10) continue
      ctx.fillStyle = '#c8b685'
      ctx.strokeStyle = '#1a1a18'
      ctx.beginPath()
      ctx.arc(x, y, 3, 0, 2 * Math.PI)
      ctx.stroke()
      ctx.fill()
      ctx.strokeText(town.name, x + 8, y + 16)
      ctx.fillText(town.name, x + 8, y + 16)
    }
    return tile
  }
}
