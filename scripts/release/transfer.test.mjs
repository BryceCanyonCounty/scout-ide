import assert from 'node:assert/strict'
import { test } from 'node:test'
import { seal, open } from './transfer.mjs'

test('a signing job accepts only the intact binary from its own build', () => {
  const data = Buffer.from('Scout payload')
  const { key, encrypted } = seal(data, 'commit/123')
  assert.deepEqual(open(encrypted, key, 'commit/123'), data)
  assert.throws(() => open(encrypted, key, 'other/123'))
  assert.throws(() => open(encrypted, key, 'commit/456'))
  assert.throws(() => open(encrypted, '0'.repeat(64), 'commit/123'))
  encrypted[12] ^= 1
  assert.throws(() => open(encrypted, key, 'commit/123'))
})
