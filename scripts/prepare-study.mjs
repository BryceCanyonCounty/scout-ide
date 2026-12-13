import { mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync, lstatSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createHash } from 'node:crypto'

const sample = fileURLToPath(new URL('./fixtures/orchard/', import.meta.url))
const fixture = (name) => readFileSync(join(sample, name))
const slots = ['C1', 'C2', 'C3', 'C4', 'C5', 'D1', 'D2', 'D3']
const resources = join('resources', '[local]', 'orchard')
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex')
const names = readdirSync(sample).sort()

export function prepareStudy(parent = resolve('output/usability')) {
  mkdirSync(parent, { recursive: true })
  const study = mkdtempSync(join(parent, 'round-'))
  const hashes = Object.fromEntries(names.map((name) => [name, sha(fixture(name))]))
  for (const id of slots) {
    const folder = join(study, id, resources)
    mkdirSync(folder, { recursive: true })
    writeFileSync(
      join(study, id, 'server.cfg'),
      '# Offline practice only. No server key or automatic startup entries.\n',
      { flag: 'wx' }
    )
    for (const name of names) writeFileSync(join(folder, name), fixture(name), { flag: 'wx' })
  }
  writeFileSync(join(study, 'originals.json'), JSON.stringify({ fixture: 'orchard', hashes }, null, 2), {
    flag: 'wx',
  })
  return study
}

// Compare exact bytes including comments, whitespace, line endings and final newline.
export function verifyStudy(folder, stage = 'label') {
  if (!['original', 'label', 'patch'].includes(stage)) throw Error('Choose original, label or patch.')
  const root = join(folder, resources)
  const extras = readdirSync(root).filter((name) => !names.includes(name) && name !== '.scout')
  const differences = []
  for (const name of names) {
    let expected = fixture(name)
    if (stage !== 'original' && name === 'config.lua') {
      expected = Buffer.from(expected.toString().replace('Valentine Outpost', 'Orchard Counter'))
    }
    if (stage === 'patch' && name === 'button.lua') {
      expected = Buffer.from(expected.toString().replace('orchard:byu', 'orchard:buy'))
    }
    const target = join(root, name)
    if (!lstatSync(target).isFile() || !readFileSync(target).equals(expected)) differences.push(name)
  }
  return { stage, checked: names, differences, extras, matched: !differences.length && !extras.length }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv[2] === '--verify') {
    if (!process.argv[3])
      throw Error('Supply the participant folder, for example output/usability/round-EXAMPLE/D1.')
    const result = verifyStudy(resolve(process.argv[3]), process.argv[4])
    console.log(JSON.stringify(result, null, 2))
    if (!result.matched) process.exitCode = 1
  } else {
    console.log('Prepared eight independent, offline practice folders in', prepareStudy())
    console.log('Open docs/usability/index.html in a browser to record anonymized observations.')
  }
}
