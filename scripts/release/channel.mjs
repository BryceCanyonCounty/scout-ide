// Build a static Tauri beta manifest for immutable, versioned GitHub assets.
// The source of trust is the public key compiled into the installed app.
import assert from 'node:assert/strict'
import { createHash, createPublicKey, verify } from 'node:crypto'
import { readFileSync } from 'node:fs'

const config = JSON.parse(readFileSync(new URL('../../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
const repo = 'BryceCanyonCounty/scout-ide'
export const endpoint = `https://raw.githubusercontent.com/${repo}/main/channels/beta.json`
export const version = config.version
export const publicKey = config.plugins.updater.pubkey
assert.deepEqual(config.plugins.updater.endpoints, [endpoint])

export function assets(version) {
  assert.match(version, /^\d+\.\d+\.\d+$/, 'Use the three-part version in the app')
  return {
    nsis: `Scout.IDE_${version}_x64-setup.exe`,
    msi: `Scout.IDE_${version}_x64_en-US.msi`,
  }
}

const sha256 = (file) => createHash('sha256').update(file).digest('hex')
function strictBase64(s) {
  assert.equal(typeof s, 'string')
  const data = Buffer.from(s, 'base64')
  assert.equal(data.toString('base64'), s, 'Invalid base64')
  return data
}

// Tauri's .sig is a base64 minisign document. Check both the prehashed
// content and the signed file/version comment before advertising an update.
export function verifyInstaller(data, signature, name, expected, key = publicKey) {
  const lines = strictBase64(signature).toString().trimEnd().split(/\r?\n/)
  const pub = strictBase64(key).toString().trimEnd().split(/\r?\n/)
  assert.equal(lines.length, 4)
  assert.equal(pub.length, 2)
  const pk = strictBase64(pub[1])
  const sig = strictBase64(lines[1])
  const trusted = strictBase64(lines[3])
  assert.equal(pk.length, 42)
  assert.equal(sig.length, 74)
  assert.equal(trusted.length, 64)
  assert.equal(pk.subarray(0, 2).toString(), 'Ed')
  assert.equal(sig.subarray(0, 2).toString(), 'ED')
  assert(pk.subarray(2, 10).equals(sig.subarray(2, 10)), 'Updater key ID mismatch')
  const ed = createPublicKey({
    key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), pk.subarray(10)]),
    format: 'der',
    type: 'spki',
  })
  const hash = createHash('blake2b512').update(data).digest()
  const content = sig.subarray(10)
  assert(verify(null, hash, ed, content), 'Installer signature mismatch')
  assert(lines[2].startsWith('trusted comment: '))
  const comment = lines[2].slice('trusted comment: '.length)
  assert(verify(null, Buffer.concat([content, Buffer.from(comment)]), ed, trusted), 'Untrusted release metadata')
  const [time, file, label, ...extra] = comment.split('\t')
  assert.match(time, /^timestamp:\d+$/)
  assert.equal(file?.replace('Scout IDE_', 'Scout.IDE_'), 'file:' + name, 'Wrong signed installer')
  assert.equal(label, 'version:' + expected, 'Wrong signed version')
  assert.equal(extra.length, 0)
  return sha256(data)
}

export function assetUrl(v, name) {
  return `https://github.com/${repo}/releases/download/v${v}/${name}`
}

export function manifest(v, notes, binaries, key = publicKey, date = new Date().toISOString()) {
  const platforms = {}
  const files = assets(v)
  assert(notes.trim() && notes.length < 10_000)
  for (const [format, name] of Object.entries(files)) {
    const { data, signature } = binaries[format]
    const digest = verifyInstaller(data, signature, name, v, key)
    const platform = { signature, url: assetUrl(v, name), sha256: digest }
    platforms['windows-x86_64-' + format] = platform
    if (format === 'nsis') platforms['windows-x86_64'] = platform
  }
  return { version: v, notes, pub_date: date, platforms }
}

export function validateFeed(feed, expected) {
  assert.equal(feed.version, expected)
  assert.equal(new Date(feed.pub_date).toISOString(), feed.pub_date)
  assert.equal(typeof feed.notes, 'string')
  assert(feed.notes.trim() && feed.notes.length < 10_000)
  assert.deepEqual(Object.keys(feed.platforms).sort(), ['windows-x86_64', 'windows-x86_64-msi', 'windows-x86_64-nsis'])
  assert.deepEqual(feed.platforms['windows-x86_64'], feed.platforms['windows-x86_64-nsis'])
  for (const [format, name] of Object.entries(assets(expected))) {
    const p = feed.platforms['windows-x86_64-' + format]
    assert.equal(p.url, assetUrl(expected, name))
    assert.match(p.sha256, /^[a-f0-9]{64}$/)
    strictBase64(p.signature)
  }
}

export async function verifyPublic(expected, read, key = publicKey, source = endpoint) {
  const feed = JSON.parse((await read(source, 64 * 1024)).toString())
  validateFeed(feed, expected)
  for (const [format, name] of Object.entries(assets(expected))) {
    const entry = feed.platforms['windows-x86_64-' + format]
    const bytes = await read(entry.url, 250 * 1024 * 1024)
    assert.equal(verifyInstaller(bytes, entry.signature, name, expected, key), entry.sha256)
  }
  return feed
}

export async function anonymous(url, limit) {
  const res = await fetch(url, { credentials: 'omit', signal: AbortSignal.timeout(120000) })
  assert.equal(res.status, 200, `Anonymous download failed for ${url}`)
  assert.equal(new URL(res.url).protocol, 'https:')
  const chunks = []
  let size = 0
  for await (const chunk of res.body) {
    size += chunk.length
    assert(size <= limit, 'Unexpected release file size')
    chunks.push(chunk)
  }
  return Buffer.concat(chunks)
}
