import { generateKeyPairSync } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { seal, open } from './transfer.mjs'

test('a signing job accepts only the intact binary from its own build', () => {
  const data = Buffer.from('Scout payload')
  const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 })
  const { encrypted, wrapped } = seal(data, 'commit/123', publicKey)
  const decrypt = (context, key = privateKey) => open(encrypted, wrapped, context, key)
  assert.deepEqual(decrypt('commit/123'), data)
  assert.throws(() => decrypt('other/123'))
  assert.throws(() => decrypt('commit/456'))
  assert.throws(() => decrypt('commit/123', publicKey))
  const other = generateKeyPairSync('rsa', { modulusLength: 2048 })
  assert.throws(() => decrypt('commit/123', other.privateKey))
  const second = seal(data, 'commit/123', publicKey)
  assert.throws(() => open(encrypted, second.wrapped, 'commit/123', privateKey))
  encrypted[12] ^= 1
  assert.throws(() => decrypt('commit/123'))
})

test('the compiler exports only a wrapped key and the signing runner can recover the executable', t => {
  const root = mkdtempSync(join(tmpdir(), 'scout-transfer-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const script = fileURLToPath(new URL('./transfer.mjs', import.meta.url))
  const app = 'src-tauri/target/release/scout-ide.exe'
  const compiler = join(root, 'compile')
  const signer = join(root, 'sign')
  mkdirSync(join(compiler, dirname(app)), { recursive: true })
  mkdirSync(signer)
  writeFileSync(join(compiler, app), 'test executable')
  const env = { GITHUB_SHA: 'abc', GITHUB_RUN_ID: '123', RUNNER_TEMP: root }
  const output = join(root, 'output')
  const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 })
  const pub = publicKey.export({ type: 'spki', format: 'pem' })
  const priv = privateKey.export({ type: 'pkcs8', format: 'pem' })
  const sealLog = execFileSync(process.execPath, [script, 'seal'], {
    cwd: compiler, env: { ...env, GITHUB_OUTPUT: output, TRANSFER_PUBLIC_KEY: pub },
  })
  assert.equal(sealLog.length, 0)
  const record = readFileSync(output, 'utf8')
  assert.match(record, /^wrapped=[A-Za-z0-9+/]+=*\n$/)
  const wrapped = record.trim().slice('wrapped='.length)
  assert.equal(Buffer.from(wrapped, 'base64').length, 256)
  const openLog = execFileSync(process.execPath, [script, 'open'], {
    cwd: signer, env: { ...env, TRANSFER_PRIVATE_KEY: priv, WRAPPED_KEY: wrapped },
  })
  assert.equal(openLog.length, 0)
  assert.equal(readFileSync(join(signer, app), 'utf8'), 'test executable')
})
