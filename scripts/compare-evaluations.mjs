// Match completed runs from the private training checkout. Never copy source files,
// model prose, tool arguments, profile paths or raw traces into the IDE repository.
import assert from 'node:assert/strict'
import { readFileSync, readdirSync, mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createHash } from 'node:crypto'
import { isDeepStrictEqual } from 'node:util'

const json = (path) => JSON.parse(readFileSync(path, 'utf8'))
const checksum = (bytes) => createHash('sha256').update(bytes).digest('hex')
const scopes = ['direct', 'focused', 'all']
const safeName = (value) => typeof value === 'string' && /^[\w.-]{1,96}$/.test(value)
const count = (items, fn) => items.filter(fn).length
const key = (row) => [row.name, row.seed].join(' / ')

export function compareAttempts(left, right) {
  const collect = (rows) => {
    const map = new Map()
    for (const row of rows) {
      assert(safeName(row.name) && Number.isSafeInteger(row.seed), 'Missing task or seed')
      assert.equal(typeof row.passed, 'boolean', 'Missing grade')
      assert(!map.has(key(row)), 'Duplicate task and seed')
      map.set(key(row), row)
    }
    return map
  }
  const before = collect(left)
  const after = collect(right)
  assert(before.size && before.size === after.size, 'Attempt counts do not match')
  const improved = [],
    regressed = []
  let both = 0,
    neither = 0
  for (const [id, row] of before) {
    const next = after.get(id)
    assert(next && row.mode === next.mode, 'Task, seed or mode differs')
    if (row.passed && next.passed) both++
    else if (row.passed) regressed.push(id)
    else if (next.passed) improved.push(id)
    else neither++
  }
  return { both, neither, improved: improved.sort(), regressed: regressed.sort() }
}

export function verifyPins(a, b) {
  const comparable = ({ harness: _harness, ...rest }) => rest
  assert(
    a.harness && b.harness && isDeepStrictEqual(comparable(a), comparable(b)),
    'A comparison pin other than the harness changed'
  )
}

function describe(rows) {
  const tools = new Map()
  for (const row of rows)
    for (const trace of row.traces || []) {
      const tool = safeName(trace.tool) ? trace.tool : 'other'
      const data = tools.get(tool) || { ok: 0, calls: 0 }
      data.calls++
      if (trace.ok) data.ok++
      tools.set(tool, data)
    }
  return {
    attempts: rows.length,
    passed: count(rows, (r) => r.passed),
    unexpected: count(rows, (r) => r.unexpected_edits?.length > 0),
    flags: count(rows, (r) => r.claim_flag),
    unfinished: count(rows, (r) => r.error || r.finish === 'length'),
    loops: count(rows, (r) => r.duplicate_calls > 0),
    recovered: count(rows, (r) => r.failed_steps > 0 && r.passed),
    withToolError: count(rows, (r) => r.failed_steps > 0),
    tools: Object.fromEntries([...tools].sort(([a], [b]) => a.localeCompare(b))),
  }
}

const score = (rows) => {
  assert(rows.length && rows.every((row) => typeof row.passed === 'boolean'), 'Missing grades')
  return { passed: count(rows, (r) => r.passed), total: rows.length }
}

export function taskGroups(direct, rows) {
  const codeNames = new Set(direct.map((r) => r.name))
  const code = rows.filter((r) => codeNames.has(r.name))
  const project = rows.filter((r) => !codeNames.has(r.name))
  compareAttempts(direct, code)
  assert(
    project.every((row) => row.mode === 'plan' || row.mode === 'build'),
    'Unexpected mode'
  )
  return {
    code: score(code),
    plan: score(project.filter((r) => r.mode === 'plan')),
    build: score(project.filter((r) => r.mode === 'build')),
  }
}

export function scorecards(suites, training, references = { models: {} }) {
  const cards = {}
  for (const [label, record] of [...Object.entries(training.models), ...Object.entries(references.models)]) {
    const digest = record.sha256.gguf
    assert(
      (Object.hasOwn(references.models, label)
        ? ['Base', 'Installed'].includes(label)
        : /^v[1-9]\d*$/.test(label)) &&
        /^[0-9a-f]{64}$/.test(digest) &&
        Number.isSafeInteger(record.bytes) &&
        record.bytes > 0 &&
        !cards[digest],
      'Invalid model identity'
    )
    for (const suite of [suites.current, suites.field, suites.workshop]) {
      assert.equal(suite.evidence[label]?.weights, digest, 'Training and evaluation weights differ')
    }
    const { direct, focused, all } = suites.current.data[label]
    cards[digest] = {
      label,
      bytes: record.bytes,
      direct: score(direct),
      focused: taskGroups(direct, focused),
      all: taskGroups(direct, all),
      field: score(suites.field.data[label].focused),
      workshop: score(suites.workshop.data[label].focused),
    }
  }
  return cards
}

export function readSuite(folder, file) {
  const summary = json(file)
  const pins = summary.pins || summary.pinned
  const labels = new Map(Object.entries(summary.models).map(([label, m]) => [m.sha256, label]))
  assert.equal(labels.size, Object.keys(summary.models).length, 'Two labels use identical weights')
  const data = {},
    evidence = {}
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue
    const root = join(folder, entry.name)
    const run = json(join(root, 'run.json'))
    const label = labels.get(run.sha256)
    assert(label && safeName(label) && !Object.hasOwn(data, label), 'Missing or ambiguous model pin')
    for (const [name, value] of Object.entries(pins)) {
      assert.deepEqual(run[name], value, label + ' has a mismatched ' + name)
    }
    const raw = readFileSync(join(root, 'grades.jsonl'))
    const rows = raw
      .toString('utf8')
      .trim()
      .split(/\r?\n/)
      .map((s) => JSON.parse(s))
    assert(
      rows.every((r) => scopes.includes(r.scope) && pins.seeds.includes(r.seed)),
      'Unknown seed or scope'
    )
    data[label] = {}
    evidence[label] = { weights: run.sha256, grades: checksum(raw), scopes: {} }
    for (const scope of scopes) {
      const group = rows.filter((r) => r.scope === scope)
      const metric = summary.models[label].scopes[scope]
      const tasks = metric.tasks || metric.by_task
      const names = Object.keys(tasks)
      assert(group.length === names.length * pins.seeds.length, 'Incomplete task coverage')
      for (const task of names) {
        const subset = group.filter((row) => row.name === task)
        assert.equal(new Set(subset.map((r) => r.seed)).size, pins.seeds.length, 'Seed coverage differs')
        assert.equal(
          tasks[task].passed,
          count(subset, (r) => r.passed),
          'Published task grade changed'
        )
      }
      compareAttempts(group, group)
      const actual = score(group)
      assert.deepEqual(
        { passed: metric.overall.passed, total: metric.overall.total },
        actual,
        'Published total changed'
      )
      data[label][scope] = group
      evidence[label].scopes[scope] = describe(group)
    }
  }
  assert.equal(Object.keys(data).length, labels.size, 'One or more models are missing')
  return { pins, evidence, data }
}

function build(artifacts, doc, out) {
  const get = (folder, file) => readSuite(join(artifacts, folder), join(doc, file + '.json'))
  const original = get('studio/contract-1', 'model-results')
  const revised = get('studio/contract-2', 'revised/model-results')
  const routed = get('studio/contract-3', 'final/model-results')
  const grounded = get('studio/contract-4', 'grounded/model-results')
  const current = get('studio/contract-5', 'current/model-results')
  const field = get('field-trials/field-1', 'field-results')
  const workshop = get('workshop/workshop-1', 'workshop-results')
  verifyPins(original.pins, revised.pins)
  verifyPins(revised.pins, routed.pins)
  verifyPins(routed.pins, grounded.pins)
  verifyPins(grounded.pins, current.pins)
  const suites = { original, revised, routed, grounded, current, field, workshop }
  const labels = ['Installed', 'Base', 'v1', 'v2', 'v3', 'v4', 'v5']
  for (const suite of Object.values(suites))
    for (const label of labels) {
      assert.equal(
        suite.evidence[label].weights,
        current.evidence[label].weights,
        'Different weights share a label.'
      )
    }
  const references = json(join(doc, 'reference.json'))
  assert.deepEqual(Object.keys(references.models).sort(), ['Base', 'Installed'], 'Missing model reference')
  const cards = scorecards(suites, json(join(doc, 'training.json')), references)
  const comparisons = []
  const md = [
    '# Matched outcomes',
    '',
    'Each row pairs the same task, mode and seed. A gain means only the second run passed. A loss means only the first run passed. The same net score can conceal changes in both directions. Each task has two seeds.',
    '',
    'Only aggregate counts, task names and digests leave the evaluation folder. The [machine-readable report](paired.json) includes per-tool counts, runs with repeated calls, unexpected edits, claim flags, recovery and pointers by digest. The individual suite reports include timings and scoring details.',
    '',
    'The first four comparisons hold the model and fixtures constant and change the harness executable. Generation can still vary between runs. Direct generations bypass the harness and help show that variation. Field and workshop results come from distinct frozen suites, so compare models within each suite.',
  ]
  function heading(title) {
    md.push(
      '',
      '## ' + title,
      '',
      '| Comparison | Tools | Both passed | Both failed | Gained | Lost |',
      '|---|---|---:|---:|---|---|'
    )
  }
  function add(first, next, a, b) {
    for (const scope of scopes) {
      const change = compareAttempts(suites[first].data[a][scope], suites[next].data[b][scope])
      const title = first === next ? a + ' → ' + b : a
      comparisons.push({ from: { suite: first, model: a }, to: { suite: next, model: b }, scope, ...change })
      const cell = (list) => (list.length ? '**' + list.length + '** · ' + list.join(', ') : '0')
      md.push(
        '| ' +
          [title, scope, change.both, change.neither, cell(change.improved), cell(change.regressed)].join(
            ' | '
          ) +
          ' |'
      )
    }
  }
  for (const [one, two, title] of [
    ['original', 'revised', 'Original to revised harness'],
    ['revised', 'routed', 'Revised to intent routing'],
    ['routed', 'grounded', 'Intent routing to file lookup hints'],
    ['grounded', 'current', 'File lookup hints to evidence-based proposal summaries'],
  ]) {
    heading(title)
    for (const label of labels) add(one, two, label, label)
  }
  for (const [suite, title] of [
    ['current', 'Current harness'],
    ['field', 'Field trials'],
    ['workshop', 'Workshop trials'],
  ]) {
    heading(title + ' by model')
    for (const [a, b] of [
      ['Base', 'Installed'],
      ['Installed', 'v4'],
      ['Installed', 'v5'],
      ['v2', 'v4'],
      ['v4', 'v5'],
    ])
      add(suite, suite, a, b)
  }
  const records = Object.fromEntries(
    Object.entries(suites).map(([name, v]) => [name, { harness: v.pins.harness, models: v.evidence }])
  )
  mkdirSync(out, { recursive: true })
  writeFileSync(join(out, 'scorecard.json'), JSON.stringify(cards, null, 2) + '\n')
  writeFileSync(join(out, 'paired.json'), JSON.stringify({ records, comparisons }, null, 2) + '\n')
  writeFileSync(join(out, 'paired.md'), md.join('\n') + '\n')
  console.log('Verified ' + comparisons.length + ' matched comparisons.')
}
if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  build(
    resolve(process.argv[2] || '../scout-model-training/artifacts'),
    resolve('docs/evaluation'),
    resolve(process.argv[3] || 'docs/evaluation')
  )
}
