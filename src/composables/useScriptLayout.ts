import { computed, watch, type Ref } from 'vue'
import { revision } from '@/core/studio/literals'

type ScriptLayout = {
  sidebarWidth: number
  rightDockWidth: number
  bottomHeight: number
  mirror: boolean
  left: boolean
  right: boolean
  bottom: boolean
  rightTab: 'inspector' | 'agent'
  bottomTab: 'diagnostics' | 'simulator' | 'hmr' | 'tools'
}
type Panels = { [K in keyof ScriptLayout]: Ref<ScriptLayout[K]> }

const store = 'scout.script-layouts.v1'
const clamp = (n: number, min: number, max: number) => Math.max(min, Math.min(n, max))

export function fitLayout(layout: ScriptLayout, width: number, height: number): ScriptLayout | undefined {
  if (
    !layout ||
    ![layout.sidebarWidth, layout.rightDockWidth, layout.bottomHeight].every(Number.isFinite) ||
    ![layout.left, layout.right, layout.bottom, layout.mirror].every((b) => typeof b === 'boolean') ||
    !['inspector', 'agent'].includes(layout.rightTab) ||
    !['diagnostics', 'simulator', 'hmr', 'tools'].includes(layout.bottomTab)
  )
    return
  const value = {
    ...layout,
    sidebarWidth: clamp(layout.sidebarWidth, 190, 460),
    rightDockWidth: clamp(layout.rightDockWidth, 240, 540),
    bottomHeight: clamp(layout.bottomHeight, 120, Math.min(440, height - 360)),
  }
  // Keep a usable editor when a saved wide layout is reopened on a laptop.
  const room = Math.max(240, width - 390)
  if (value.left && value.right && room < 430) value.right = false
  value.sidebarWidth = Math.min(value.sidebarWidth, room - (value.right && value.left ? 240 : 0))
  value.rightDockWidth = Math.max(
    240,
    Math.min(value.rightDockWidth, room - (value.left && value.right ? value.sidebarWidth : 0))
  )
  return value
}

function load() {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(store) ?? '[]')
    if (Array.isArray(list))
      return list.filter((row) => row && typeof row.id === 'string') as { id: string; layout: ScriptLayout }[]
  } catch {
    /* Private windows can disable local settings. */
  }
  return []
}

// Applies only to code tabs. Studio hides panels temporarily, and keeps its own
// guided/developer preference. Never treat those automatic changes as a code preset.
export function useScriptLayout(root: () => string | undefined, panels: Panels) {
  const key = computed(() => {
    const path = root()
    return path && revision(path.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase())
  })
  function read(): ScriptLayout {
    return Object.fromEntries(
      Object.entries(panels).map(([name, value]) => [name, value.value])
    ) as ScriptLayout
  }
  function apply(layout: ScriptLayout) {
    const current = fitLayout(layout, window.innerWidth, window.innerHeight)
    if (!current) return
    for (const name of Object.keys(panels) as (keyof ScriptLayout)[]) {
      const panel: Ref<ScriptLayout[keyof ScriptLayout]> = panels[name]
      panel.value = current[name]
    }
  }
  let fallback: ScriptLayout | undefined
  watch(key, (id) => {
    if (!id) return
    fallback ??= read()
    apply(load().find((row) => row.id === id)?.layout || fallback)
  })
  watch(
    [key, read],
    ([id, layout]) => {
      if (!id) return
      try {
        const prior = load()
          .filter((row) => row.id !== id)
          .slice(0, 63)
        localStorage.setItem(store, JSON.stringify([{ id, layout }, ...prior]))
      } catch {
        /* Work remains editable without layout persistence. */
      }
    },
    { flush: 'post' }
  )
}
