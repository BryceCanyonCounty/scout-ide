import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { assets, manifest, validateFeed, version } from './channel.mjs'

export function checkAssets(dir, notes, key) {
  const read = name => readFileSync(join(dir, name))
  const sample = 'river-bakery-' + version + '.zip'
  const names = Object.values(assets(version))
  assert.deepEqual(readdirSync(dir).sort(), [
    ...names, ...names.map(n => n + '.sig'), sample, 'SHA256SUMS.txt', 'latest.json',
  ].sort(), 'Unexpected asset inventory')
  const feed = JSON.parse(read('latest.json'))
  validateFeed(feed, version)
  const binaries = {}
  for (const [format, name] of Object.entries(assets(version))) {
    binaries[format] = { data: read(name), signature: read(name + '.sig').toString().trim() }
  }
  assert.deepEqual(feed, manifest(version, notes.trim(), binaries, key, feed.pub_date))
  const sums = [...names, sample].map(name =>
    createHash('sha256').update(read(name)).digest('hex') + '  ' + name + '\n')
  assert.equal(read('SHA256SUMS.txt').toString(), sums.join(''))
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  checkAssets(process.argv[2], readFileSync('docs/releases/' + version + '.md', 'utf8'))
  console.log('Verified both installers, update feed, notes, inventory and checksums.')
}
