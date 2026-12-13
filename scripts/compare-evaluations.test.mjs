import { test } from 'node:test'
import assert from 'node:assert/strict'
import { compareAttempts, verifyPins, scorecards, taskGroups, readSuite } from './compare-evaluations.mjs'

import { mkdtempSync, writeFileSync, mkdirSync, rmSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const task = (seed, passed) => ({ seed, name: 'oats', mode: 'build', passed })
const batch = [task(3, true), task(1, false)]

test('every score shown in Settings matches the same file in all three public summaries', () => {
  // This runs on a clean checkout without a model, private training data or generation logs.
  const report = (name) => JSON.parse(readFileSync(new URL('../docs/evaluation/' + name + '.json', import.meta.url)))
  const cards = report('scorecard')
  const records = { ...report('training').models, ...report('reference').models }
  const current = report('current/model-results')
  const field = report('field-results')
  const workshop = report('workshop-results')
  assert.deepEqual(Object.keys(cards).sort(), Object.values(records).map((r) => r.sha256.gguf).sort())
  const count = ({ passed, total }) => ({ passed, total })
  const groups = (metrics) =>
    Object.fromEntries(['code', 'plan', 'build'].map((key) => [key, count(metrics.groups[key])]))
  for (const [label, model] of Object.entries(records)) {
    const digest = model.sha256.gguf
    for (const summary of [current, field, workshop]) {
      assert.equal(summary.models[label].sha256, digest, 'Weight mismatch for ' + label)
    }
    const { direct, focused, all } = current.models[label].scopes
    assert.deepEqual(cards[digest], {
      label,
      bytes: model.bytes,
      direct: count(direct.overall),
      focused: groups(focused),
      all: groups(all),
      field: count(field.models[label].scopes.focused.overall),
      workshop: count(workshop.models[label].scopes.focused.overall),
    })
  }
})

test('matching detects different wins and losses even at the same score', () => {
  assert.deepEqual(compareAttempts(batch, [task(1, true), task(3, false)]), {
    both: 0,
    neither: 0,
    improved: ['oats / 1'],
    regressed: ['oats / 3'],
  })
})
test('do not pair incomplete or duplicate attempts or mix Plan and Build', () => {
  assert.throws(() => compareAttempts(batch, [task(1, true)]), /counts/)
  assert.throws(() => compareAttempts(batch, [task(1, true), task(1, false)]), /Duplicate/)
  assert.throws(() => compareAttempts(batch, [task(1, true), { ...task(3, false), mode: 'plan' }]), /mode/)
  assert.throws(() => compareAttempts(batch, [task(1, true), task(3, undefined)]), /Missing grade/)
})
test('keep the data, server, seeds and tool scope matched', () => {
  const pins = { seeds: [1, 3], options: ['-c', '8192'], server: 'v1', harness: 'a' }
  verifyPins(pins, { ...pins, harness: 'b' })
  assert.throws(() => verifyPins(pins, { ...pins, options: ['-c', '16384'] }), /pin/)
})
test('count the actual project attempts and bind a scorecard to the exact training digest', () => {
  const digest = '3'.repeat(64)
  const direct = batch.map((r) => ({
    ...r,
    mode: 'plan',
    reply: 'do not publish',
    unexpected_edits: ['user.lua'],
  }))
  const project = [
    ...direct,
    { ...task(3, false), name: 'shop' },
    { ...task(3, true), name: 'read', mode: 'plan' },
  ]
  const suite = {
    evidence: { v1: { weights: digest } },
    data: { v1: { direct, focused: project, all: project } },
  }
  const suites = { current: suite, field: suite, workshop: suite }
  const training = { models: { v1: { sha256: { gguf: digest }, bytes: 500 } } }
  const cards = scorecards(suites, training)
  assert.deepEqual(cards[digest].focused, {
    code: { passed: 1, total: 2 },
    plan: { passed: 1, total: 1 },
    build: { passed: 0, total: 1 },
  })
  assert.equal(cards[digest].bytes, 500)
  assert.doesNotMatch(JSON.stringify(cards), /do not publish|user\.lua/)
  assert.throws(() => taskGroups(direct, project.slice(1)), /counts/)
  const installed = 'e'.repeat(64)
  suite.evidence.Installed = { weights: installed }
  suite.data.Installed = suite.data.v1
  assert.equal(
    scorecards(suites, training, { models: { Installed: { sha256: { gguf: installed }, bytes: 600 } } })[
      installed
    ].label,
    'Installed'
  )
  assert.throws(
    () => scorecards(suites, training, { models: { Installed: { sha256: { gguf: digest }, bytes: 600 } } }),
    /Invalid model identity/
  )
  suite.evidence.v1.weights = '9'.repeat(64)
  assert.throws(() => scorecards(suites, training), /weights differ/)
})
test('reject mismatched task and overall summaries even when the run pins agree', () => {
  const tmp = mkdtempSync(join(tmpdir(), 'scout-evaluation-'))
  try {
    const folder = join(tmp, 'test')
    mkdirSync(folder)
    const scopes = ['direct', 'focused', 'all']
    const pins = { seeds: [1, 3], harness: 'harness' }
    const meta = { passed: 1, total: 2 }
    const metrics = { tasks: { oats: meta }, overall: { ...meta } }
    const summary = {
      pins,
      models: { v1: { sha256: 'hash', scopes: Object.fromEntries(scopes.map((scope) => [scope, metrics])) } },
    }
    const run = () => {
      writeFileSync(join(tmp, 'summary.json'), JSON.stringify(summary))
      return readSuite(tmp, join(tmp, 'summary.json'))
    }
    writeFileSync(join(folder, 'run.json'), JSON.stringify({ ...pins, sha256: 'hash' }))
    writeFileSync(
      join(folder, 'grades.jsonl'),
      scopes.flatMap((scope) => batch.map((row) => JSON.stringify({ ...row, scope }))).join('\n')
    )
    assert.equal(run().evidence.v1.scopes.focused.passed, 1)
    metrics.overall.passed = 2
    assert.throws(run, /Published total/)
    metrics.overall.passed = 1
    metrics.tasks.oats.passed = 2
    assert.throws(run, /Published task/)
  } finally {
    rmSync(tmp, { recursive: true, force: true })
  }
})
