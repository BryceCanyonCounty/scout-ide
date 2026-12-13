// Accept only the freshly built installer pair and their updater signatures.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { bakery, sampleName } from './bakery.mjs'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { assets, manifest, validateFeed, version } from './channel.mjs'

const bundle = resolve('src-tauri/target/release/bundle')
const output = resolve(process.argv[2] || '.work/release-' + version)
const files = assets(version)
const binaries = {}
for (const [format, name] of Object.entries(files)) {
  const file = join(bundle, format, name.replace('Scout.IDE_', 'Scout IDE_'))
  binaries[format] = { data: readFileSync(file), signature: readFileSync(file + '.sig', 'utf8').trim() }
}
const notes = readFileSync(`docs/releases/${version}.md`, 'utf8').trim()
const feed = manifest(version, notes, binaries)
validateFeed(feed, version)
const candidate = process.env.GITHUB_EVENT_NAME === 'workflow_dispatch'
if (process.env.GITHUB_ACTIONS) {
  assert.equal(process.env.GITHUB_REF, 'refs/heads/main')
  if (candidate) {
    const event = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, 'utf8'))
    assert.equal(event.repository.private, true)
    assert.equal(event.inputs.sign_candidate, 'true')
    assert.equal(process.env.GITHUB_ACTOR, 'AndrewR3K')
    assert.equal(process.env.GITHUB_TRIGGERING_ACTOR, 'AndrewR3K')
  } else {
    assert.equal(process.env.GITHUB_EVENT_NAME, 'push')
    assert.equal(process.env.GITHUB_REF_PROTECTED, 'true')
  }
}
mkdirSync(output, { recursive: false })
const sums = []
for (const [format, name] of Object.entries(files)) {
  const { data, signature } = binaries[format]
  writeFileSync(join(output, name), data, { flag: 'wx' })
  writeFileSync(join(output, name + '.sig'), signature, { flag: 'wx' })
  sums.push(feed.platforms['windows-x86_64-' + format].sha256 + '  ' + name)
}
const sample = await bakery()
writeFileSync(join(output, sampleName), sample, { flag: 'wx' })
sums.push(createHash('sha256').update(sample).digest('hex') + '  ' + sampleName)
writeFileSync(join(output, 'SHA256SUMS.txt'), sums.join('\n') + '\n', { flag: 'wx' })
if (!candidate) writeFileSync(join(output, 'latest.json'), JSON.stringify(feed, null, 2) + '\n', { flag: 'wx' })
console.log('Verified both updater signatures.')
