// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import { highlightingFor } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';
import { luaLang, luaTags } from './luaLanguage';
import { syntaxExtForTheme } from './syntaxTheme';
import { semanticPlugin, type SemanticTokens } from './luaSemantics';

const legend = {
  tokenTypes: ['function', 'variable', 'parameter'],
  tokenModifiers: ['global', 'readonly', 'deprecated'],
};
let view: EditorView;
function mount(doc: string, request: (text: string) => Promise<SemanticTokens | null>) {
  vi.useFakeTimers();
  view = new EditorView({
    parent: document.body,
    doc,
    extensions: [luaLang, syntaxExtForTheme('dark'), semanticPlugin(request)],
  });
}

afterEach(() => {
  view.destroy();
  vi.useRealTimers();
});

it('uses server legend indices and relative UTF-16 positions inside lexical spans', async () => {
  mount('local x = "🐎" .. ref\narg = x + G', async () => ({
    legend, data: [0, 18, 3, 0, 0, 1, 0, 3, 2, 0, 0, 6, 1, 1, 2, 0, 4, 1, 1, 1],
  }));
  await vi.advanceTimersByTimeAsync(100);
  const spans = [...view.dom.querySelectorAll('[data-lua-token]')];
  expect(spans.map(span => span.textContent)).toEqual(['ref', 'arg', 'x', 'G']);
  const tags = [t.function(t.variableName), luaTags.parameter, t.constant(t.name), luaTags.global];
  expect(spans.map(span => span.className)).toEqual(tags.map(tag => highlightingFor(view.state, [tag])));
  expect(spans[0].parentElement?.className).toBe(highlightingFor(view.state, [t.variableName]));
});

it('coalesces edits, discards obsolete responses and falls back on failure', async () => {
  let resolve!: (tokens: SemanticTokens) => void;
  const request = vi.fn()
    .mockImplementationOnce(() => new Promise<SemanticTokens>(done => { resolve = done; }))
    .mockResolvedValueOnce({ legend, data: [0, 0, 3, 0, 0] })
    .mockRejectedValueOnce(new Error('offline'));
  mount('a', request);
  await vi.advanceTimersByTimeAsync(100);
  for (const insert of ['b', 'c']) view.dispatch({ changes: { from: view.state.doc.length, insert } });
  await vi.advanceTimersByTimeAsync(300);
  expect(request).toHaveBeenCalledTimes(1);
  resolve({ legend, data: [0, 0, 1, 0, 0] });
  await vi.advanceTimersByTimeAsync(1);
  expect(view.dom.querySelector('[data-lua-token]')).toBeNull();
  await vi.advanceTimersByTimeAsync(250);
  expect(request).toHaveBeenLastCalledWith('abc');
  expect(view.dom.querySelector('[data-lua-token]')?.textContent).toBe('abc');
  view.dispatch({ changes: { from: 3, insert: 'd' } });
  await vi.advanceTimersByTimeAsync(300);
  expect(view.dom.querySelector('[data-lua-token]')).toBeNull();
  expect(view.dom.querySelector('.cm-line span')?.textContent).toBe('abcd');
});
