import { expect, it } from 'vitest';
import { plan, renameEdits, selectedEdits } from './review';

it('preserves unselected lines and original EOL, including no final newline', () => {
  const change = plan({ path: 'file', expected: 'one\r\ntwo\r\nthree', content: 'first\r\ntwo\r\nlast' });
  expect(change.hunks.map((h) => h.line)).toEqual([1, 3]);
  change.hunks[0].selected = false;
  expect(selectedEdits([change])[0].content).toBe('one\r\ntwo\r\nlast');
  change.hunks[1].selected = false;
  expect(selectedEdits([change])).toEqual([]);
});
it('distinguishes deleting all text from creating an empty file', () => {
  const changes = [
    plan({ path: 'a', expected: 'before', content: '' }),
    plan({ path: 'b', expected: null, content: '' }),
  ];
  expect(selectedEdits(changes)).toHaveLength(2);
});
it('handles UTF-16 columns and rejects overlapping or stale edits', () => {
  const reference = (character: number) => ({
    path: 'a',
    range: { start: { line: 1, character }, end: { line: 1, character: character + 1 } },
    text: 'name',
  });
  const rename = (cols: number[]) => renameEdits('a', '--\r\n"😃" x x', cols.map(reference), 'x', 'name');
  expect(rename([5, 7]).content).toBe('--\r\n"😃" name name');
  expect(() => rename([5, 5])).toThrow();
  expect(() => rename([4])).toThrow();
});
