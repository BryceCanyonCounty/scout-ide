// Network opt-in. Copies a previous Scout GGUF into a disposable profile,
// downloads the pinned runtime and model, starts it and tests rollback.
import { spawnSync } from 'node:child_process'
import { mkdtempSync, realpathSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import assert from 'node:assert/strict'

const previous = process.env.SCOUT_TEST_PREVIOUS || process.argv[2]
assert(previous, 'Set SCOUT_TEST_PREVIOUS to a trusted previous GGUF for the rollback check.')
const source = realpathSync(previous)
assert(/\.gguf$/i.test(source) && statSync(source).isFile(), 'Expected a GGUF file.')
const home = mkdtempSync(join(tmpdir(), 'scout-e2e-install-'))
try {
  const result = spawnSync('cargo', [
    'test', '--manifest-path', 'src-tauri/Cargo.toml', '--locked', '--lib', '--features', 'verifier',
    'slm::releases::tests::live_install_resume_launch_and_restore',
    '--', '--exact', '--ignored', '--test-threads=1', '--nocapture',
  ], {
    env: { ...process.env, SCOUT_TEST_HOME: home, SCOUT_TEST_PREVIOUS: source },
    windowsHide: true,
    encoding: 'utf8',
    maxBuffer: 8 * 1024 * 1024,
  })
  if (result.error) throw result.error
  process.stderr.write(result.stderr)
  process.stdout.write(result.stdout)
  assert.equal(result.status, 0)
  assert.match(result.stdout, /test result: ok\. 1 passed;/)
} finally {
  rmSync(home, { recursive: true, force: true, maxRetries: 6 })
}
