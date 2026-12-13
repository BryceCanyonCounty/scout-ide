import { expect, it } from 'vitest'
import { trainingExample, scrubExample } from './trainingExample'
const base = {
  content: 'private reply',
  traces: [
    {
      tool: 'edit_file',
      ok: false,
      args: JSON.stringify({ path: 'C:\\Town\\market.lua', target: 'old', replacement: 'token = bad123' }),
      summary: 'no match in C:\\Town\\market.lua',
    },
    { tool: 'read_game_log', ok: true, args: '{}', summary: 'sensitive command output' },
  ],
}
it('excludes text and tool payloads unless selected, keeping anonymous decisions', () => {
  const x = trainingExample('private request', base, false, 'incorrect', 'secret correction')
  expect(x.steps[0]).toMatchObject({ tool: 'edit_file', ok: false, request: { file: 'file-1.lua' } })
  expect(JSON.stringify(x)).not.toMatch(/Town|bad123|private |sensitive command|correction|old/)
})
it('redacts included text, drops live log results and preserves the outcome', () => {
  const x = trainingExample('Fix it\napi_key=abcd', base, true, 'incorrect', 'Use >=', true)
  expect(x.decision).toBe('undone')
  expect(x.request).toContain('Fix it')
  expect(x.correction).toBe('Use >=')
  expect(JSON.stringify(x)).not.toMatch(/abcd|Town|bad123|sensitive command/)
  expect(
    scrubExample('abc@town.org discord:3322 10.0.1.2 http://localhost/test\nset mysql_connection_string hello')
  ).not.toMatch(/abc@|3322|10\.0|localhost|hello/)
})
