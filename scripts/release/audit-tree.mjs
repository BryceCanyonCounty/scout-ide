// A small, offline release inventory. Report locations and categories only,
// never matching lines. This complements the host's secret scanning.
import { execFileSync } from 'node:child_process'
import { parse } from 'node:path'
import assert from 'node:assert/strict'

const history = process.argv.includes('--history')
assert(process.argv.slice(2).every((v) => v === '--history'))
function git(args, input) {
  try {
    return execFileSync('git', args, { input, maxBuffer: 128 * 1024 * 1024, windowsHide: true })
  } catch {
    // Child process exceptions can include raw object data in CI logs.
    throw new Error('Git inventory failed during ' + args[0] + '. Audit incomplete.')
  }
}
const objects = new Map()
const training = new Set()
const binary = new Set()
const flags = []
const signatures = [
  ['service secret', /(?:https:\/\/(?:discord(?:app)?\.com\/api\/webhooks\/\d+|hooks\.slack\.com\/services)\/[^\s"']{20,})/i],
  ['credential', /\b(?:gh[pours]_[A-Za-z0-9]{28,}|github_pat_[A-Za-z0-9_]{35,}|hf_[a-zA-Z0-9]{32,}|AKIA[A-Z0-9]{16}|sk-[A-Za-z0-9_-]{34,}|cfxk_[A-Za-z0-9_-]{22,})\b/],
  ['private key', /-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----/],
  ['URL credentials', /https?:\/\/[^\s/:@]+:[^\s/@]{4,}@/i],
  ['literal token', /\b(?:api[_-]?key|access[_-]?token|secret|password|authorization)\s*[:=]\s*["'][0-9a-z_.+/=-]{19,}["']/i],
  ['personal folder', /(?:[a-z]:[\\/]+Users[\\/]+(?!Public[\\/]|Default[\\/]|runneradmin[\\/]|<)[a-z0-9._-]{3,}[\\/]+|\/home\/[a-z0-9_-]{3,}\/(?:\.ssh|\.config|Documents)\/)/i],
  ['merge marker', /^(?:[<]{7} |[>]{7} |={7}$)/m],
]
const inventory = (hash, name) => {
  if (/^(?:packages\/slm-training\/|train-slm\.ps1$)/.test(name)) training.add(name)
  // Only the public Studio design and its directory may appear in the inventory.
  // The design still goes through every content check.
  const example = name === 'examples/river-bakery/.scout/studio.json' ||
    (history && name === 'examples/river-bakery/.scout')
  if (!example && /(?:^|\/)(?:\.env(?:\.[^/]+)?|server\.cfg|secrets\.cfg|scout-study[^/]*\.json|\.scout|\.venv|\.work|__pycache__|output|tmp|node_modules|target|[^/]*\.(?:sqlite3|p12|p8|p7b|jks|keystore|dpapi|db|gguf|safetensors|exe|msi|dll|pem|pfx|key|sqlite|log|pdb|dmp|zip|bin))(?=\/|$)/i.test(name)) {
    flags.push({ name, kind: 'private or build path', hash })
  }
  objects.set(hash, name)
}

if (history) {
  for (const row of git(['rev-list', '--objects', '--all']).toString().trimEnd().split('\n')) {
    const split = row.indexOf(' ')
    if (split < 0) objects.set(row, '(revision)')
    else inventory(row.slice(0, split), row.slice(split + 1))
  }
} else {
  for (const row of git(['ls-files', '--stage', '-z']).toString().split('\0').filter(Boolean)) {
    const [meta, name] = row.split('\t')
    const [mode, hash, stage] = meta.split(' ')
    assert.equal(stage, '0', 'Resolve index conflicts before auditing')
    assert(['100755', '100644'].includes(mode), 'Review links and submodules separately')
    inventory(hash, name)
  }
}
// Size batches by uncompressed bytes. Several revisions of generated data can
// exceed Node's subprocess buffer even in a small Git pack.
function* batches() {
  const list = [...objects.keys()].join('\n') + '\n'
  const info = git(['cat-file', '--batch-check'], list).toString().trimEnd().split('\n')
  let names = []
  let total = 0
  for (const row of info) {
    const [hash, type, count] = row.split(' ')
    const size = Number(count)
    assert(objects.has(hash) && Number.isSafeInteger(size), 'Missing Git object')
    if (type === 'tree') continue
    if (size > 96 * 1024 * 1024) {
      flags.push({ name: objects.get(hash), kind: 'oversized object requires manual inspection' })
      continue
    }
    if (names.length && (total + size > 16 * 1024 * 1024 || names.length >= 2048)) {
      yield names
      names = []
      total = 0
    }
    names.push(hash)
    total += size
  }
  if (names.length) yield names
}

let scanned = 0
for (const batch of batches()) {
  const bytes = git(['cat-file', '--batch'], batch.join('\n') + '\n')
  let offset = 0
  while (offset < bytes.length) {
    const newline = bytes.indexOf(10, offset)
    assert(newline > offset)
    const [hash, type, count] = bytes.subarray(offset, newline).toString().split(' ')
    const size = Number(count)
    assert(Number.isSafeInteger(size) && size >= 0)
    const name = objects.get(hash)
    offset = newline + 1 + size + 1
    assert(type !== 'tree' && offset <= bytes.length, 'Incomplete Git object')
    scanned++
    const blob = bytes.subarray(newline + 1, newline + 1 + size)
    if (blob.includes(0)) {
      binary.add(name)
      if (!['.png', '.bmp', '.ico', '.jpg', '.webp'].includes(parse(name).ext.toLowerCase())) {
        flags.push({ name, kind: 'unreviewed binary', hash })
      }
      continue
    }
    const source = blob.toString()
    for (const [kind, pattern] of signatures) {
      const match = pattern.exec(source)
      if (!match) continue
      const line = source.slice(0, match.index).split('\n').length
      flags.push({ name, line, kind, hash: hash.slice(0, 10) })
    }
  }
}
console.log(JSON.stringify({
  scope: history ? 'all locally available refs' : 'Git index',
  scanned, imagesOrBinaries: [...binary].sort(), historicalTrainingPaths: [...training].sort(), flags,
}, null, 2))
if (flags.length || training.size) process.exitCode = 1
