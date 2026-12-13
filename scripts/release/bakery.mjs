import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { unzipSync, zipSync, strToU8 } from 'fflate'
import { createServer } from 'vite'
import { version } from './channel.mjs'

export const sampleName = 'river-bakery-' + version + '.zip'

// Export an ordinary Studio project. The editable copy includes only the
// design record. A server ZIP created inside Scout excludes this record.
export async function bakery() {
  const vite = await createServer({
    server:{ middlewareMode:true, watch:null, hmr:false, ws:false },
    optimizeDeps:{ noDiscovery:true, include:[] },
  })
  try {
    const p = await vite.ssrLoadModule('/src/composables/useResourceProject.ts')
    p.startActivity('river-bakery','shop','standalone')
    Object.assign(p.interaction.value.products[2], {label:'Apple pie',item:'apple_pie'})
    // Stable sample IDs across operating systems and builds, without changing
    // the UUID generator used by real projects.
    const ids = new Map()
    const initial = p.exportStudioDesign([], false).replace(
      /[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}/gi, key => {
        if (!ids.has(key)) ids.set(key,'00000000-0000-4000-8000-' + String(ids.size+1).padStart(12,'0'))
        return ids.get(key)
      })
    assert(p.importStudioDesign(initial), 'Invalid sample project')
    assert.deepEqual(p.assembledFiles.value.errors, [])
    const files = () => p.plannedResourceWrites('', '/').map(f => ({
      rel:f.path.slice(1), content:f.content.replaceAll('\r\n','\n'),
    }))
    const source = files()
    assert.deepEqual(source.map(f => f.rel).sort(), [
      'client/main.lua','config.lua','fxmanifest.lua','html/index.html','server/main.lua',
    ])
    const design = p.exportStudioDesign(source, false)
    const entries = [...source, {rel:'.scout/studio.json',content:design}]
    for (const file of entries) {
      assert.doesNotMatch(file.content, /\b[A-Z]:[\\/]|sv_licenseKey|mysql_connection_string|USERPROFILE|(?:Bearer|sk-)\s*[A-Za-z0-9]{20,}/i)
    }
    const zip = zipSync(Object.fromEntries(entries.map(f =>
      ['river-bakery/'+f.rel,strToU8(f.content)])), { level:9, mtime:new Date(2020,0,1) })
    const packed = unzipSync(zip)
    assert.equal(Object.keys(packed).length,entries.length)
    for (const f of entries) assert.deepEqual(packed['river-bakery/'+f.rel],strToU8(f.content))
    assert(p.importStudioDesign(design))
    assert.equal(p.framework.value,'standalone')
    assert.equal(p.interaction.value.receipt,'local')
    assert.deepEqual(p.interaction.value.products.map(item => [item.label,item.price]),[['Bread',5],['Coffee',2],['Apple pie',8]])
    assert.deepEqual(files(),source)
    return Buffer.from(zip)
  } finally {
    await vite.close()
  }
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dir = resolve('output/usability')
  mkdirSync(dir,{recursive:true})
  const sample = await bakery()
  assert(sample.equals(await bakery()),'Sample must be reproducible')
  writeFileSync(join(dir,sampleName),sample)
  console.log('Reopened and verified ' + sampleName + ' with five runtime files and an editable Studio design.')
}
