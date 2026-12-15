import { describe, expect, it } from 'vitest';
import { highlightTree, tagHighlighter, tags as t } from '@lezer/highlight';
import { luaLang, luaTags } from './luaLanguage';

const highlighter = tagHighlighter([
  { tag: luaTags.parameter, class: 'param' },
  { tag: t.variableName, class: 'variable' },
  { tag: t.function(t.variableName), class: 'function' },
  { tag: t.propertyName, class: 'field' },
  { tag: t.comment, class: 'comment' },
  { tag: t.string, class: 'string' },
  { tag: t.escape, class: 'escape' },
  { tag: t.number, class: 'number' },
  { tag: t.operator, class: 'operator' },
  { tag: t.bracket, class: 'bracket' },
]);

function tokens(code: string, role: string) {
  const result: string[] = [];
  highlightTree(luaLang.parser.parse(code), highlighter, (from, to, style) => {
    if (style === role) result.push(code.slice(from, to));
  });
  return result;
}

describe('Lua highlighting', () => {
  it('tracks parameters through callbacks and releases them at the correct end', () => {
    const code = [
      'function F.Run(owner)',
      '  Run(function(item)',
      '    if item then return owner.id end',
      '  end)',
      '  return item, owner',
      'end',
      'print(owner)',
    ].join('\n');
    expect(tokens(code, 'param')).toEqual(['owner', 'item', 'item', 'owner', 'owner']);
    expect(tokens(code, 'variable')).toEqual(['item', 'owner']);
    expect(tokens(code, 'function')).toEqual(['Run', 'Run', 'print']);
  });

  it('distinguishes fields, methods, manifest calls and Cfx hashes', () => {
    const code = "game 'rdr3'\nlocal entry = { hash = `p_crate01x` }\nConfig.Grants:Check(entry.hash)";
    expect(tokens(code, 'field')).toEqual(['hash', 'Grants', 'hash']);
    expect(tokens(code, 'function')).toEqual(['game', 'Check']);
    expect(tokens(code, 'string')).toEqual(["'rdr3'", '`p_crate01x`']);
  });

  it('isolates long literals, comments and escaped quotes', () => {
    const code = '--[=[ function fake()\n]] end ]=]\nprint([==[a\n]=] b]==], "a\\"b")';
    expect(tokens(code, 'comment')).toEqual(['--[=[ function fake()', ']] end ]=]']);
    expect(tokens(code, 'function')).toEqual(['print']);
    expect(tokens(code, 'string')).toEqual(['[==[a', ']=] b]==]', '"a', 'b"']);
    expect(tokens(code, 'escape')).toEqual(['\\"']);
  });

  it('separates arithmetic and concatenation from adjacent identifiers and numerals', () => {
    const code = 'a-b%2 .. .5e-3 + 0x1.fp+2';
    expect(tokens(code, 'number')).toEqual(['2', '.5e-3', '0x1.fp+2']);
    expect(tokens(code, 'operator')).toEqual(['-', '%', '..', '+']);
  });
});
