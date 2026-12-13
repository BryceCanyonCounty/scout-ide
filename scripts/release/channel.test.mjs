import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto'
import { assets, endpoint, manifest, validateFeed, verifyPublic, version } from './channel.mjs'
import { pack, unpack } from './symbols.mjs'

function signed() {
  const { privateKey, publicKey } = generateKeyPairSync('ed25519')
  const pk = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32)
  const id = randomBytes(8)
  const b64 = (bytes) => Buffer.from(bytes).toString('base64')
  const key = b64(`untrusted comment: test\n${b64(Buffer.concat([Buffer.from('Ed'), id, pk]))}\n`)
  const files = {}
  for (const [fmt, name] of Object.entries(assets(version))) {
    const data = randomBytes(512)
    const signature = sign(null, createHash('blake2b512').update(data).digest(), privateKey)
    const body = b64(Buffer.concat([Buffer.from('ED'), id, signature]))
    const comment = `timestamp:1234\tfile:${name.replace('Scout.IDE_', 'Scout IDE_')}\tversion:${version}`
    const proof = sign(null, Buffer.concat([signature, Buffer.from(comment)]), privateKey)
    files[fmt] = { data, signature: b64(`untrusted comment: test\n${body}\ntrusted comment: ${comment}\n${b64(proof)}\n`) }
  }
  const feed = manifest(version, 'Test release', files, key)
  const read = async (url) =>
    url === endpoint ? Buffer.from(JSON.stringify(feed)) : files[url.endsWith('.exe') ? 'nsis' : 'msi'].data
  return { files, key, feed, read }
}

test('beta feed serves each installer with its own signature and rejects tampering', async () => {
  const { key, files, feed, read } = signed()
  assert.deepEqual(await verifyPublic(version, read, key), feed)
  await assert.rejects(verifyPublic(version, read, signed().key))
  files.msi.data[0] ^= 1
  await assert.rejects(verifyPublic(version, read, key), /signature mismatch/)
  files.msi.data[0] ^= 1
  const entry = feed.platforms['windows-x86_64-msi']
  entry.signature = Buffer.from(Buffer.from(entry.signature, 'base64').toString().replace('1234', '1235')).toString('base64')
  await assert.rejects(verifyPublic(version, read, key), /Untrusted release metadata/)
})
test('an outdated, incomplete or off-site feed is rejected before downloading', () => {
  const { feed } = signed()
  assert.throws(() => validateFeed(feed, '0.0.0'))
  assert.throws(() => assets('latest'))
  feed.platforms['windows-x86_64-msi'].url = 'https://example.org/file.msi'
  assert.throws(() => validateFeed(feed, version))
  delete feed.platforms['windows-x86_64-msi']
  assert.throws(() => validateFeed(feed, version))
})
test('sealed symbols round-trip with the original key and reject modified archives', () => {
  const bytes = randomBytes(4096)
  const key = randomBytes(32)
  const archive = pack(bytes, key)
  assert(unpack(archive, key).equals(bytes))
  assert.throws(() => unpack(archive, randomBytes(32)))
  archive[archive.length - 1] ^= 1
  assert.throws(() => unpack(archive, key))
})
