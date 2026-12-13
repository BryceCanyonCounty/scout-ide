import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { posix } from 'node:path'
import { test } from 'node:test'

test('public model identities contain only file sizes and GGUF digests', () => {
  for (const name of ['training', 'reference']) {
    const report = JSON.parse(readFileSync('docs/evaluation/' + name + '.json', 'utf8'))
    assert.deepEqual(Object.keys(report), ['models'])
    for (const [label, model] of Object.entries(report.models)) {
      assert.match(label, /^(?:v\d+|Base|Installed)$/)
      assert.deepEqual(Object.keys(model).sort(), ['bytes', 'sha256'])
      assert(Number.isSafeInteger(model.bytes) && model.bytes > 0)
      assert.deepEqual(Object.keys(model.sha256), ['gguf'])
      assert.match(model.sha256.gguf, /^[a-f0-9]{64}$/)
    }
  }
})

test('local guide links resolve with the exact casing used on GitHub', () => {
  const files = new Set(execFileSync('git', ['ls-files', '-z'], { encoding: 'utf8' }).split('\0').filter(Boolean))
  const problems = []
  for (const file of files) {
    if (!file.endsWith('.md')) continue
    const text = readFileSync(file, 'utf8').replace(/^```[\s\S]*?^```/gm, '').replace(/`[^`\n]+`/g, '')
    for (const match of text.matchAll(/\]\(([^)\s]+)\)|(?:href|src)="([^"]+)"/g)) {
      const url = match[1] || match[2]
      if (/^https?:\/\/|^mailto:/i.test(url)) continue
      const [relative, anchor] = decodeURIComponent(url).split('#')
      const path = relative ? posix.join(posix.dirname(file), relative).replace(/\/$/, '') : file
      if (!files.has(path)) {
        if (![...files].some(f => f.startsWith(path + '/'))) problems.push(file + ' → ' + url)
      } else if (anchor && path.endsWith('.md')) {
        const headings = [...readFileSync(path, 'utf8').matchAll(/^#+ (.+)$/gm)]
        if (!headings.some(([, h]) => h.toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replaceAll(' ', '-') === anchor)) {
          problems.push(file + ' → ' + url)
        }
      }
    }
  }
  assert.deepEqual(problems, [])
})
