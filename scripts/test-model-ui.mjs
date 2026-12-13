// Uses disposable browser and Rust test profiles. No game, remote provider or real project is required.
import { createServer } from 'node:net'
import { once } from 'node:events'
import { spawn, spawnSync } from 'node:child_process'
import { existsSync, statSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { createHash, randomBytes } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { setTimeout as delay } from 'node:timers/promises'
import assert from 'node:assert/strict'

const root = join(process.env.LOCALAPPDATA || '', 'scout-ide')
const server = process.env.SCOUT_TEST_LLAMA_SERVER || join(root, 'bin', 'llama-server.exe')
const weights = process.env.SCOUT_TEST_GGUF || join(root, 'models', 'scout-1-q4_k_m.gguf')
const verifier = resolve(
  process.env.CARGO_TARGET_DIR || 'src-tauri/target',
  'debug',
  process.platform === 'win32' ? 'scout-verifier.exe' : 'scout-verifier'
)
for (const path of [server, weights, 'dist/index.html', verifier]) assert(existsSync(path), 'Missing ' + path)
const testBin = process.env.SCOUT_PANEL_HARNESS || buildTests()
function buildTests() {
  const result = spawnSync(
    'cargo',
    [
      'test',
      '--manifest-path',
      'src-tauri/Cargo.toml',
      '--locked',
      '--lib',
      '--features',
      'verifier',
      '--no-run',
      '--message-format=json',
    ],
    { windowsHide: true, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }
  )
  assert.equal(result.status, 0, result.stderr)
  const bin = result.stdout
    .trim()
    .split('\n')
    .map((row) => JSON.parse(row))
    .find((x) => x.target?.name === 'scout_ide_lib' && x.executable)
  assert(bin, 'Missing Rust test executable')
  return bin.executable
}
assert(existsSync(testBin), 'Missing local panel harness')
const checksum = createHash('sha256')
for await (const chunk of createReadStream(weights)) checksum.update(chunk)
const digest = checksum.digest('hex')
console.log('GGUF SHA-256', digest)
const listener = createServer().listen(0, '127.0.0.1')
await once(listener, 'listening')
const port = String(listener.address().port)
listener.close()
await once(listener, 'close')
const url = 'http://127.0.0.1:' + port
const key = randomBytes(32).toString('hex')
const runtimeEnv = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^LLAMA_/i.test(name)))
const proc = spawn(
  server,
  [
    '-m',
    weights,
    '--host',
    '127.0.0.1',
    '--no-webui', '--no-slots', '--cors-origins', 'localhost', '--no-cors-credentials',
    '--port',
    port,
    '-c',
    '8192',
    '-np',
    '1',
    '-ngl',
    '99',
    '--jinja',
    '--reasoning-format',
    'deepseek',
    '--alias',
    'scout-1',
  ],
  { stdio: 'ignore', windowsHide: true, env: { ...runtimeEnv, LLAMA_API_KEY: key } }
)
const closed = once(proc, 'close')
try {
  for (let i = 0; i < 180; i++) {
    assert.equal(proc.exitCode, null, 'Local model process exited during setup')
    const status = await fetch(url + '/health', { signal: AbortSignal.timeout(1200) }).catch(() => null)
    if (status?.ok) break
    await delay(500)
  }
  const options = () => ({ redirect: 'error', signal: AbortSignal.timeout(5000) })
  assert.equal((await fetch(url + '/v1/models', options())).status, 401)
  const ready = await fetch(url + '/v1/models', { ...options(), headers: { Authorization: 'Bearer ' + key } })
  assert(ready.ok && (await ready.json()).data.some((m) => m.id === 'scout-1'), 'Local model unavailable')
  const suite = spawn(
    process.execPath,
    [
      resolve('node_modules/@playwright/test/cli.js'),
      'test',
      'tests/ui/agent-actions.spec.ts',
      '--workers=1',
      '--trace',
      'on',
      '--output',
      resolve('output/playwright/creator/model-' + digest.slice(0, 12)),
      '-g',
      'Real model proposes',
    ],
    {
      stdio: 'inherit',
      windowsHide: true,
      env: {
        ...process.env,
        SCOUT_PANEL_HARNESS: testBin,
        SCOUT_PANEL_KEY: key,
        SCOUT_PANEL_URL: url + '/v1',
        SCOUT_PANEL_DIGEST: digest,
        SCOUT_PANEL_BYTES: String(statSync(weights).size),
      },
    }
  )
  const [code] = await once(suite, 'exit')
  assert.equal(code, 0, 'Local model or panel check failed')
} finally {
  if (proc.exitCode === null) proc.kill()
  await closed
}
