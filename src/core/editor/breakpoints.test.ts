import { EditorState } from '@codemirror/state';
import { describe, expect, test } from 'vitest';
import { moveBreakpoints, restoredBreakpoints } from './breakpoints';

describe('Lua breakpoint locations', () => {
  function move(from: number, to: number, insert: string) {
    const before = EditorState.create({ doc: 'one\n  two\nthree\nfour' });
    const tr = before.update({ changes: { from, to, insert } });
    return moveBreakpoints([2, 3, 4], before.doc, tr.newDoc, tr.changes);
  }
  test('tracks insertions above and at the statement', () => {
    expect(move(0, 0, 'zero\n')).toEqual([3, 4, 5]);
    expect(move(6, 6, '-- test\n  ')).toEqual([3, 4, 5]);
  });
  test('drops markers from deleted statements and keeps replacements', () => {
    expect(move(4, 10, '')).toEqual([2, 3]);
    expect(move(6, 9, 'new')).toEqual([2, 3, 4]);
    expect(move(16, 20, '')).toEqual([2, 3]);
  });
  test('sanitizes recovered markers', () => {
    expect(restoredBreakpoints([3, 0, '2', 1, 0.5, 4, 3], 'a\nb\nc')).toEqual([1, 3]);
    expect(restoredBreakpoints(undefined, 'a')).toEqual([]);
  });
});
