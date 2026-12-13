// Generate a Windows inventory from the installed, locked packages. Include
// transitive build dependencies from Cargo as well as the runtime libraries.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import assert from 'node:assert/strict'

const read = (file) => readFileSync(file, 'utf8').replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n')
const clean = (text) => text.split('\n').map((line) => line.trimEnd()).join('\n').trim()
const output = 'src-tauri/resources/THIRD-PARTY-NOTICES.txt'
const lock = JSON.parse(read('package-lock.json'))
const cargo = JSON.parse(execFileSync('cargo', [
  'metadata', '--format-version=1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc',
  '--manifest-path', 'src-tauri/Cargo.toml', '--features', 'custom-protocol',
], {encoding:'utf8', maxBuffer:32 * 1024 * 1024}))
// These crates omit a license file in the archive. The copies are from
// each .cargo_vcs_info.json revision (relative to its repository root).
const upstream = {
  'alloc-stdlib@0.3.0': 'LICENSE',
  'mlua-sys@0.6.8': 'LICENSE',
  'tauri-plugin@2.8.0': 'LICENSE-MIT',
  'tree-sitter-lua@0.5.0': 'LICENSE.md',
  'webview2-com@0.39.1': 'LICENSE',
  'webview2-com-macros@0.8.1': 'LICENSE',
  'webview2-com-sys@0.39.1': 'LICENSE',
}
const bodies = new Map()
const rows = []
function add(text) {
  const body = clean(text)
  assert(body.length > 0 && !body.includes('\u0000'), 'Expected a plain text license')
  const id = createHash('sha256').update(body).digest('hex').slice(0,12)
  if (bodies.has(id)) assert.equal(bodies.get(id), body)
  bodies.set(id, body)
  return id
}

function record(source, name, dir, pkg, url) {
  const key = name + '@' + pkg.version
  const entries = readdirSync(dir, {withFileTypes:true})
    .filter(f => f.isFile() && /^(licen[sc]e|notice|copying|unlicense|copyright|OFL)/i.test(f.name))
    .map(f => f.name).sort()
  const included = entries.map((entry) => read(join(dir,entry)))
  const ids = included.map(add)
  let origin = ''
  if (key === 'selectors@0.41.0') {
    assert.equal(pkg.license, 'MPL-2.0')
    const css = cargo.packages.find(p => p.name === 'cssparser' && p.license === 'MPL-2.0')
    ids.push(add(read(join(dirname(css.manifest_path), 'LICENSE'))))
  } else if (Object.hasOwn(upstream,key)) {
    const rev = JSON.parse(read(join(dir,'.cargo_vcs_info.json'))).git.sha1
    assert.match(rev,/^[0-9a-f]{40}$/)
    const file = name.startsWith('webview2-com') ? 'webview2-com' : name
    ids.push(add(read('scripts/release/licenses/'+file+'.txt')))
    origin = '\n    ' + pkg.repository + '/blob/' + rev + '/' + upstream[key]
  }
  if (name === 'lua-src') {
    const lua = read(join(dir,'lua-5.4.7/lua.h'))
    const notice = lua.slice(lua.lastIndexOf('* Copyright (C)')).split('*/')[0]
    assert.match(notice,/Permission is hereby granted/)
    rows.push('Lua 5.4.7  MIT  [' + add(notice.replace(/^\* ?/gm,'')) + ']\n    https://www.lua.org/ftp/lua-5.4.7.tar.gz')
  }
  assert(!entries.length || included.some(body => body.trim().length > 40), 'No full license for ' + key)
  assert(ids.length > 0 && pkg.license, 'Review license for ' + key)
  rows.push(source + ' ' + key + '  ' + pkg.license + '  [' + [...new Set(ids)].join(', ') + ']\n    ' + url + origin)
}
for (const [dir,pkg] of Object.entries(lock.packages)) {
  if (!dir || pkg.dev) continue
  const name = dir.split('node_modules/').at(-1)
  assert.equal(JSON.parse(read(join(dir,'package.json'))).version, pkg.version)
  record('npm', name, dir, pkg, 'https://www.npmjs.com/package/' + name + '/v/' + pkg.version)
}
for (const p of cargo.packages) {
  if (p.id === cargo.resolve.root) continue
  record('Cargo', p.name, dirname(p.manifest_path), p, 'https://crates.io/api/v1/crates/'+p.name+'/'+p.version+'/download')
}
const header = `Scout IDE · Windows · ${lock.version}
${clean(read('LICENSE'))}

Optional services and downloads

RedLookup is a reference service from BCC Scripts. The installer contains
no RedLookup database. Reference downloads credit alloc8or and contributors,
Cfx.re, femga and BCC. The active source revisions are at
https://redlookup.com/api/v1/index.json

Scout 1, llama.cpp, RedM and FXServer are separate downloads. Their own
terms apply. Microsoft Edge WebView2 may be installed by Windows setup.
https://developer.microsoft.com/microsoft-edge/webview2/
https://huggingface.co/BCCScripts/scout-1
https://github.com/ggml-org/llama.cpp

Dependency inventory and source access

The list includes frontend packages, fonts and Windows Cargo dependencies,
including build tools. The IDs in brackets refer to the full texts below.
Each source URL identifies the corresponding upstream release. This includes
unmodified Mozilla Public License sources. SQLite is in the public domain.
https://sqlite.org/copyright.html
`
const text = header + '\n' + rows.sort().join('\n') + '\n\n' +
    [...bodies.keys()].sort().map(id => '['+id+']\n'+bodies.get(id)).join('\n\n') + '\n'
if (process.argv.includes('--check')) {
  assert(read(output) === text, 'Windows notices changed. Run npm run notices and review the changes.')
} else writeFileSync(output,text)
console.log('Verified ' + rows.length + ' component records and ' + bodies.size + ' distinct license texts.')
