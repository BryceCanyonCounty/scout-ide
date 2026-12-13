import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import { anonymous, assetUrl, endpoint, verifyPublic, version } from './channel.mjs'

const args = process.argv.slice(2)
assert(!args.length || (args.length === 1 && ['--published', '--candidate'].includes(args[0])))
const source = args[0] === '--published' ? assetUrl(version, 'latest.json') : endpoint
const read = args[0] === '--candidate'
  ? (url, limit) => url === endpoint ? readFileSync('channels/beta.json') : anonymous(url, limit)
  : anonymous
await verifyPublic(version, read, undefined, source)
console.log(`Verified Scout ${version} and both public installers with the embedded key (${args[0] || 'live channel'}).`)
