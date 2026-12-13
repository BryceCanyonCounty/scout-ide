// Headless exercise of Scout's actual local runtime manager and session-only selection.
import { spawnSync } from 'node:child_process'
import { mkdtempSync, realpathSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import assert from 'node:assert/strict'

const file = process.env.SCOUT_TEST_GGUF || process.argv[2]
assert(file, 'Pass the path of a trusted GGUF file or set SCOUT_TEST_GGUF.')
const weights = realpathSync(file)
assert(/\.gguf$/i.test(weights) && statSync(weights).isFile(), 'Expected a GGUF file.')
const home = mkdtempSync(join(tmpdir(), 'scout-e2e-session-'))
try {
  const test = spawnSync(
    'cargo',
    [
      'test',
      '--manifest-path',
      'src-tauri/Cargo.toml',
      '--locked',
      '--lib',
      '--features',
      'verifier',
      'slm::selection::tests::local_session_model_lifecycle',
      '--',
      '--exact',
      '--ignored',
      '--test-threads=1',
      '--nocapture',
    ],
    {
      env: { ...process.env, SCOUT_TEST_GGUF: weights, SCOUT_TEST_HOME: home },
      windowsHide: true,
      encoding: 'utf8',
      maxBuffer: 8 * 1024 * 1024,
    }
  )
  if (test.error) throw test.error
  process.stderr.write(test.stderr)
  process.stdout.write(test.stdout)
  assert.equal(test.status, 0, 'Local model session test failed.')
  assert.match(test.stdout, /test result: ok\. 1 passed;/)
} finally {
  rmSync(home, { recursive: true, force: true, maxRetries: 6 })
}
