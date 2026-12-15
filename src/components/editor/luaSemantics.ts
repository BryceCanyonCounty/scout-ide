import { highlightingFor } from '@codemirror/language';
import { Prec, StateEffect, type EditorState, type Range } from '@codemirror/state';
import { Decoration, ViewPlugin, type EditorView, type ViewUpdate } from '@codemirror/view';
import { tags as t, type Tag } from '@lezer/highlight';
import { invoke } from '@tauri-apps/api/core';
import { isTauriRuntime } from '@/composables/useBackend';
import { luaTags } from './luaLanguage';

export interface SemanticTokens {
  legend: { tokenTypes: string[]; tokenModifiers: string[] };
  data: number[];
}

const roles = new Map<string, Tag>([
  ['namespace', t.namespace], ['class', t.className], ['type', t.typeName],
  ['enum', t.typeName], ['interface', t.typeName], ['struct', t.typeName],
  ['typeParameter', t.typeName], ['parameter', luaTags.parameter],
  ['variable', t.variableName], ['property', t.propertyName],
  ['enumMember', t.constant(t.name)], ['event', t.labelName],
  ['function', t.function(t.variableName)], ['method', t.function(t.propertyName)],
  ['decorator', t.annotation], ['macro', t.macroName], ['modifier', t.modifier],
  ['keyword', t.keyword], ['string', t.string], ['number', t.number],
  ['regexp', t.regexp], ['operator', t.operator], ['comment', t.comment],
]);

export function semanticMarks(state: EditorState, { data, legend }: SemanticTokens) {
  const marks: Range<Decoration>[] = [];
  if (!Array.isArray(data) || data.length % 5) return Decoration.none;
  const bit = (name: string) => {
    const index = legend.tokenModifiers.indexOf(name);
    return index < 0 || index > 30 ? 0 : 1 << index;
  };
  const readonly = bit('readonly'), global = bit('global'), library = bit('defaultLibrary');
  const deprecated = bit('deprecated');
  const cache = new Map<string, Decoration>();
  let line = state.doc.line(1), column = 0;
  // LSP positions and CodeMirror offsets both count UTF-16 code units.
  for (let i = 0; i < data.length; i += 5) {
    const delta = data[i];
    if (delta) {
      if (line.number + delta > state.doc.lines) break;
      line = state.doc.line(line.number + delta);
      column = 0;
    }
    column += data[i + 1];
    const length = data[i + 2], kind = legend.tokenTypes[data[i + 3]], flags = data[i + 4];
    if (length <= 0 || column < 0 || column + length > line.length) continue;
    let tag = roles.get(kind);
    if (!tag) continue;
    if (kind === 'variable') {
      if (flags & readonly) tag = t.constant(t.name);
      else if (flags & library) tag = t.namespace;
      else if (flags & global) {
        // Unresolved Cfx natives are often reported as plain globals.
        if (/^\s*\(/.test(line.text.slice(column + length))) continue;
        tag = luaTags.global;
      }
    }
    const key = kind + ':' + flags;
    let mark = cache.get(key);
    if (!mark) {
      const style = highlightingFor(state, [tag]);
      if (!style) continue;
      mark = Decoration.mark({
        class: style,
        attributes: { 'data-lua-token': kind, ...(flags & deprecated ? { style: 'text-decoration: line-through' } : {}) },
      });
      cache.set(key, mark);
    }
    marks.push(mark.range(line.from + column, line.from + column + length));
  }
  return Decoration.set(marks);
}

export function luaSemantics(root: string | null | undefined, path: string) {
  if (!root || !/\.lua$/i.test(path) || !isTauriRuntime()) return [];
  return semanticPlugin(text => invoke('lua_semantic_tokens', { root, path, text }));
}

export function semanticPlugin(request: (text: string) => Promise<SemanticTokens | null>) {
  const received = StateEffect.define<SemanticTokens | null>();
  // Higher precedence places semantic marks inside the lexical spans.
  return Prec.highest(ViewPlugin.fromClass(class {
    decorations = Decoration.none;
    timer?: ReturnType<typeof setTimeout>;
    pending = false;
    disposed = false;

    constructor(readonly view: EditorView) {
      this.schedule(80);
    }

    schedule(delay: number) {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => void this.refresh(), delay);
    }

    async refresh() {
      if (this.pending || this.disposed) return;
      const doc = this.view.state.doc;
      this.pending = true;
      let result = null;
      try {
        result = await request(doc.toString());
      } catch {
        // LuaLS is optional. A later edit can retry after the server recovers.
      } finally {
        this.pending = false;
      }
      if (this.disposed) return;
      if (this.view.state.doc !== doc) this.schedule(250);
      else this.view.dispatch({ effects: received.of(result) });
    }

    update(update: ViewUpdate) {
      if (update.docChanged) {
        this.decorations = this.decorations.map(update.changes);
        this.schedule(250);
      }
      for (const tr of update.transactions) {
        for (const effect of tr.effects) {
          if (effect.is(received))
            this.decorations = effect.value ? semanticMarks(update.state, effect.value) : Decoration.none;
        }
      }
    }

    destroy() {
      this.disposed = true;
      clearTimeout(this.timer);
    }
  }, { decorations: plugin => plugin.decorations }));
}
