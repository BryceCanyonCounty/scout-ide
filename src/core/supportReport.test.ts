import { describe, expect, it } from 'vitest'
import type { RedLookupStats, SlmStatus } from '@/composables/useBackend'
import { supportReport } from './supportReport'

describe('the user-visible support report', () => {
  it('never forwards an unexpected key, folder, prompt or URL', () => {
    const untrusted = 'https://private.example/player-123'
    const model = { custom:true, model_path:untrusted, endpoint:untrusted, model_alias:untrusted,
      model_sha256:untrusted, execution_mode:untrusted, running:true } as SlmStatus
    const reference = { total:42, origin:untrusted, source_dir:untrusted } as RedLookupStats
    const text = supportReport(untrusted,untrusted,model,reference,true)
    expect(text.split('\n')).toHaveLength(5)
    expect(text).not.toContain(untrusted)
    expect(text).toContain('custom · running')
  })
  it('distinguishes missing data from a verified cache and missing service information', () => {
    expect(supportReport('0.2.0','ready',null,null,false)).toContain('Browser preview')
    expect(supportReport('0.2.0','error',null,{total:0} as RedLookupStats,true)).toContain('RedLookup · empty')
    const report = supportReport('0.2.0','current',null,{total:1,origin:'api-v1'} as RedLookupStats,true)
    expect(report).toContain('API cache')
  })
})
