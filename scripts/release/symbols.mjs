// Keep private debug information out of public releases and plaintext CI artifacts.
import { createCipheriv, createDecipheriv, publicEncrypt, randomBytes } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { gzipSync, gunzipSync } from 'node:zlib'
import { pathToFileURL } from 'node:url'
import assert from 'node:assert/strict'

const magic = Buffer.from('SCOUT-PDB-1\n')
export function pack(data, key) {
  const iv = randomBytes(12)
  const cipher = createCipheriv('aes-256-gcm', key, iv)
  cipher.setAAD(magic)
  const body = Buffer.concat([cipher.update(gzipSync(data)), cipher.final()])
  return Buffer.concat([magic, iv, cipher.getAuthTag(), body])
}
export function unpack(data, key) {
  const pos = magic.length
  assert(data.subarray(0, pos).equals(magic), 'Expected Scout symbols')
  const cipher = createDecipheriv('aes-256-gcm', key, data.subarray(pos, pos + 12))
  cipher.setAAD(magic)
  cipher.setAuthTag(data.subarray(pos + 12, pos + 28))
  return gunzipSync(Buffer.concat([cipher.update(data.subarray(pos + 28)), cipher.final()]))
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , operation, input, output] = process.argv
  const key = operation === 'pack' ? randomBytes(32) : Buffer.from(process.env.SCOUT_SYMBOLS_KEY || '', 'base64')
  assert(key.length === 32 && ['pack', 'unpack'].includes(operation) && input && output,
    'Use pack with input and output paths or recover via restore-symbols.ps1.')
  const data = readFileSync(input)
  let result
  if (operation === 'pack') {
    const sealed = pack(data, key)
    assert(unpack(sealed, key).equals(data), 'Symbol backup did not round-trip')
    const publicKey = readFileSync(new URL('./symbols-public.txt', import.meta.url))
    const wrapped = publicEncrypt({ key: publicKey, oaepHash: 'sha256' }, key)
    assert.equal(wrapped.length, 384)
    result = Buffer.concat([Buffer.from('SCOUT-RSA-1\n'), wrapped, sealed])
  } else {
    result = unpack(data.subarray(12 + 384), key)
  }
  writeFileSync(output, result, { flag: 'wx', mode: 0o600 })
}
