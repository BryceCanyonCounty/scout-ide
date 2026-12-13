// Job outputs can appear in public logs. Only send a wrapped key.
import assert from 'node:assert/strict'
import { createCipheriv, createDecipheriv, privateDecrypt, publicEncrypt, randomBytes } from 'node:crypto'
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

export function seal(data, context, publicKey) {
  const key = randomBytes(32)
  const iv = randomBytes(12)
  const cipher = createCipheriv('aes-256-gcm', key, iv)
  cipher.setAAD(Buffer.from(context))
  const encrypted = Buffer.concat([iv, cipher.update(data), cipher.final(), cipher.getAuthTag()])
  const wrapped = publicEncrypt({ key: publicKey, oaepHash: 'sha256', oaepLabel: Buffer.from(context) }, key)
  return { encrypted, wrapped: wrapped.toString('base64') }
}

export function open(encrypted, wrapped, context, privateKey) {
  const key = privateDecrypt(
    { key: privateKey, oaepHash: 'sha256', oaepLabel: Buffer.from(context) },
    Buffer.from(wrapped, 'base64'),
  )
  const cipher = createDecipheriv('aes-256-gcm', key, encrypted.subarray(0, 12))
  cipher.setAAD(Buffer.from(context))
  cipher.setAuthTag(encrypted.subarray(-16))
  return Buffer.concat([cipher.update(encrypted.subarray(12, -16)), cipher.final()])
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const { GITHUB_SHA, GITHUB_RUN_ID, RUNNER_TEMP, GITHUB_OUTPUT, TRANSFER_PUBLIC_KEY, TRANSFER_PRIVATE_KEY, WRAPPED_KEY } = process.env
  assert(GITHUB_SHA && GITHUB_RUN_ID && RUNNER_TEMP)
  const context = GITHUB_SHA + '/' + GITHUB_RUN_ID
  const app = resolve('src-tauri/target/release/scout-ide.exe')
  const file = join(RUNNER_TEMP, 'scout-build', 'payload.bin')
  if (process.argv[2] === 'seal') {
    assert(TRANSFER_PUBLIC_KEY, 'Missing transfer public key')
    const { encrypted, wrapped } = seal(readFileSync(app), context, TRANSFER_PUBLIC_KEY)
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, encrypted, { flag: 'wx' })
    appendFileSync(GITHUB_OUTPUT, 'wrapped=' + wrapped + '\n')
  } else {
    assert.equal(process.argv[2], 'open')
    assert(TRANSFER_PRIVATE_KEY && WRAPPED_KEY, 'Missing signing runner transfer credentials')
    const data = open(readFileSync(file), WRAPPED_KEY, context, TRANSFER_PRIVATE_KEY)
    mkdirSync(dirname(app), { recursive: true })
    writeFileSync(app, data, { flag: 'wx' })
  }
}
