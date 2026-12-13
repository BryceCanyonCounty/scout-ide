import { describe, expect, it } from 'vitest'
import { fitLayout } from './useScriptLayout'

const wide = {
  sidebarWidth: 460,
  rightDockWidth: 540,
  bottomHeight: 440,
  left: true,
  right: true,
  bottom: true,
  rightTab: 'agent' as const,
  bottomTab: 'simulator' as const,
  mirror: false,
}

describe('script layouts', () => {
  it('fits a saved large profile to the current editor and leaves it unchanged', () => {
    const small = fitLayout(wide, 1024, 680)!
    expect(small.sidebarWidth + small.rightDockWidth).toBeLessThanOrEqual(634)
    expect(small.bottomHeight).toBe(320)
    expect(fitLayout(wide, 760, 540)?.right).toBe(false)
    expect(fitLayout(wide, 1520, 940)).toEqual(wide)
  })
  it('ignores invalid stored geometry or tabs', () => {
    expect(fitLayout({ ...wide, bottomHeight: NaN }, 1280, 800)).toBeUndefined()
    expect(fitLayout({ ...wide, rightTab: 'unknown' as never }, 1280, 800)).toBeUndefined()
  })
})
