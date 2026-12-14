import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { createServer } from 'vite'

const dir = resolve('examples/river-bakery')
const read = rel => readFileSync(join(dir, rel), 'utf8')
const design = read('.scout/studio.json')
const vite = await createServer({
  server: { middlewareMode: true, watch: null, hmr: false, ws: false },
  optimizeDeps: { noDiscovery: true, include: [] },
})
try {
  const project = await vite.ssrLoadModule('/src/composables/useResourceProject.ts')
  // Scout takes the resource name from the workspace folder on open.
  project.resourceName.value = basename(dir)
  assert(project.importStudioDesign(design), 'Invalid River Bakery design')
  assert.deepEqual(project.assembledFiles.value.errors, [])
  assert.equal(project.framework.value, 'standalone')
  assert.equal(project.interaction.value.receipt, 'local')
  assert.deepEqual(project.interaction.value.products.map(item => [item.label, item.price]),
    [['Bread', 5], ['Coffee', 2], ['Apple pie', 8]])

  const generate = () => project.plannedResourceWrites('', '/').map(file => ({
    rel: file.path.slice(1), content: file.content.replaceAll('\r\n', '\n'),
  }))
  const source = generate()
  assert.deepEqual(source.map(file => file.rel).sort(), [
    'client/main.lua', 'config.lua', 'fxmanifest.lua', 'html/index.html', 'server/main.lua',
  ])
  assert.deepEqual(readdirSync(join(dir, '.scout')), ['studio.json'])
  // Check the recorded fingerprints against the saved files. A newer compiler
  // or different line endings in its templates can produce a new revision.
  const saved = source.map(({ rel }) => ({ rel, content: read(rel) }))
  for (const content of [design, ...saved.map(file => file.content)]) {
    assert.doesNotMatch(content, /\b[A-Z]:[\\/]|sv_licenseKey|mysql_connection_string|USERPROFILE|(?:Bearer|sk-)\s*[A-Za-z0-9]{20,}/i)
  }
  assert.equal(project.exportStudioDesign(saved, false), design)
  assert(project.importStudioDesign(project.exportStudioDesign(source, false)))
  assert.deepEqual(generate(), source)
  console.log('Reopened River Bakery and verified its five runtime files and Studio design.')
} finally {
  await vite.close()
}
