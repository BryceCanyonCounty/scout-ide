// Keep the unsigned executable out of downloadable artifacts. The one-use
// key travels as a workflow output. Publisher and updater keys never enter
// this job. Debug symbols have separate, long-term public-key encryption.
import assert from 'node:assert/strict'
import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto'
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

export function seal(data, context) {
  const key = randomBytes(32)
  const iv = randomBytes(12)
  const cipher = createCipheriv('aes-256-gcm', key, iv)
  cipher.setAAD(Buffer.from(context))
  const encrypted = Buffer.concat([iv, cipher.update(data), cipher.final(), cipher.getAuthTag()])
  return { encrypted, key: key.toString('hex') }
}

export function open(encrypted, key, context) {
  assert(typeof key === 'string' && /^[0-9a-f]{64}$/.test(key), 'Missing build transfer key')
  const cipher = createDecipheriv('aes-256-gcm', Buffer.from(key, 'hex'), encrypted.subarray(0, 12))
  cipher.setAAD(Buffer.from(context))
  cipher.setAuthTag(encrypted.subarray(-16))
  return Buffer.concat([cipher.update(encrypted.subarray(12, -16)), cipher.final()])
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const { GITHUB_SHA, GITHUB_RUN_ID, RUNNER_TEMP, GITHUB_OUTPUT, TRANSFER_KEY } = process.env
  assert(GITHUB_SHA && GITHUB_RUN_ID && RUNNER_TEMP)
  const context = GITHUB_SHA + '/' + GITHUB_RUN_ID
  const app = resolve('src-tauri/target/release/scout-ide.exe')
  const file = join(RUNNER_TEMP, 'scout-build', 'payload.bin')
  if (process.argv[2] === 'seal') {
    const { encrypted, key } = seal(readFileSync(app), context)
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, encrypted, { flag: 'wx' })
    appendFileSync(GITHUB_OUTPUT, 'transfer=' + key + '\n')
  } else {
    assert.equal(process.argv[2], 'open')
    const data = open(readFileSync(file), TRANSFER_KEY, context)
    mkdirSync(dirname(app), { recursive: true })
    writeFileSync(app, data, { flag: 'wx' })
  }
}
