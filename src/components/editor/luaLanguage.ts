import { StreamLanguage, type StringStream } from '@codemirror/language';
import { Tag, tags as t } from '@lezer/highlight';

export const luaTags = {
  global: Tag.define(t.variableName),
  parameter: Tag.define(t.variableName),
  bracketOne: Tag.define(t.bracket),
  bracketTwo: Tag.define(t.bracket),
  bracketThree: Tag.define(t.bracket),
};

const brackets = ['bracketOne', 'bracketTwo', 'bracketThree'];
const control = new Set('if then else elseif end do for while repeat until in break goto return'.split(' '));
const libraries = new Set('_G coroutine debug io math os package string table utf8 Citizen exports'.split(' '));
const builtins = new Set(
  ('assert collectgarbage dofile error getmetatable ipairs load loadfile next pairs pcall print ' +
   'rawequal rawget rawlen rawset require select setmetatable tonumber tostring type warn xpcall').split(' ')
);

// CodeMirror snapshots parser state between chunks. Never mutate a shared outer scope.
interface Scope {
  parent: Scope | null;
  parameters: readonly string[];
}
interface State {
  scope: Scope | null;
  blocks: number;
  depth: number;
  header: 'name' | 'params' | null;
  previous: string;
  long: { close: string; kind: 'string' | 'blockComment' } | null;
  quote: string | null;
}

function readLong(stream: StringStream, state: State) {
  const { close, kind } = state.long!;
  const end = stream.string.indexOf(close, stream.pos);
  if (end < 0) stream.skipToEnd();
  else {
    stream.pos = end + close.length;
    state.long = null;
  }
  return kind;
}

function readQuoted(stream: StringStream, state: State) {
  if (stream.peek() === '\\' && stream.pos === stream.start) {
    stream.match(/^\\(?:x[\da-fA-F]{2}|u\{[\da-fA-F]+\}|\d{1,3}|.?)/);
    return 'escape';
  }
  while (!stream.eol() && stream.peek() !== '\\') {
    if (stream.next() === state.quote) {
      state.quote = null;
      break;
    }
  }
  // Recover from an unfinished quote while typing.
  if (stream.eol()) state.quote = null;
  return 'string';
}

function identifier(word: string, stream: StringStream, state: State, prev: string) {
  if (word === 'function' || word === 'if' || word === 'do' || word === 'repeat') {
    state.scope = { parent: state.scope, parameters: [] };
    state.blocks++;
    state.header = word === 'function' ? 'name' : null;
  } else if (word === 'end' || word === 'until') {
    state.scope = state.scope?.parent ?? null;
    state.blocks = Math.max(0, state.blocks - 1);
    state.header = null;
  }
  if (word === 'function' || word === 'local') return 'definitionKeyword';
  if (control.has(word)) return 'controlKeyword';
  if (word === 'and' || word === 'or' || word === 'not') return 'operatorKeyword';
  if (word === 'true' || word === 'false') return 'bool';
  if (word === 'nil') return 'null';
  if (prev === 'goto' || prev === '::') return 'labelName';

  if (state.header === 'params' && state.scope) {
    state.scope = { ...state.scope, parameters: [...state.scope.parameters, word] };
    return 'parameter';
  }
  const member = prev === '.' || prev === ':';
  const receiver = stream.match(/^\s*(?:\.(?!\.)|:(?!:))/, false);
  if ((state.header === 'name' && !receiver) || stream.match(/^\s*=\s*function\b/, false))
    return 'variableName.function';
  if (stream.match(/^\s*(?:[({'"]|\[=*\[)/, false)) return 'variableName.function';
  if (member || (['{', ',', ';'].includes(prev) && stream.match(/^\s*=(?!=)/, false)))
    return 'propertyName';
  for (let scope = state.scope; scope; scope = scope.parent) {
    if (scope.parameters.includes(word)) return 'parameter';
  }
  if (word === 'self') return 'self';
  if (libraries.has(word) || (receiver && /^[A-Z]/.test(word))) return 'namespace';
  if (builtins.has(word)) return 'variableName.function';
  if (/^[A-Z_][A-Z_0-9]+$/.test(word)) return 'variableName.constant';
  return 'variableName';
}

export const luaLang = StreamLanguage.define<State>({
  name: 'lua',
  tokenTable: luaTags,
  startState: () => ({
    scope: null, blocks: 0, depth: 0, header: null, previous: '', long: null, quote: null,
  }),
  token(stream, state) {
    if (state.long) return readLong(stream, state);
    if (state.quote) return readQuoted(stream, state);
    if (stream.eatSpace()) return null;
    const comment = stream.match('--');
    const open = stream.match(/^\[=*\[/);
    if (open) {
      state.long = {
        close: ']' + stream.current().slice(comment ? 3 : 1, -1) + ']',
        kind: comment ? 'blockComment' : 'string',
      };
      if (!comment) state.previous = 'string';
      return readLong(stream, state);
    }
    if (comment) {
      stream.skipToEnd();
      return stream.current().startsWith('---') ? 'docComment' : 'lineComment';
    }

    const prev = state.previous;
    if (stream.match(/^[a-zA-Z_]\w*/)) {
      state.previous = stream.current();
      return identifier(state.previous, stream, state, prev);
    }
    if (stream.match(/^0x(?:[\da-f]+(?:\.(?!\.)[\da-f]*)?|\.[\da-f]+)(?:p[+-]?\d+)?/i) ||
        stream.match(/^(?:\d+(?:\.(?!\.)\d*)?|\.\d+)(?:e[+-]?\d+)?/i)) {
      state.previous = 'number';
      return 'number';
    }
    if (stream.match(/^\.\.\.?|^::|^~=|^[=<>]=|^<<|^>>|^\/\//)) {
      state.previous = stream.current();
      return state.previous === '...' ? 'parameter' : 'operator';
    }
    const ch = stream.next()!;
    state.previous = ch;
    if (ch === '"' || ch === "'" || ch === '`') {
      state.quote = ch;
      return readQuoted(stream, state);
    }
    if ('([{'.includes(ch)) {
      if (ch === '(' && state.header === 'name') state.header = 'params';
      return brackets[state.depth++ % brackets.length];
    }
    if (')]}'.includes(ch)) {
      if (ch === ')' && state.header === 'params') state.header = null;
      state.depth = Math.max(0, state.depth - 1);
      return brackets[state.depth % brackets.length];
    }
    return '.,:;'.includes(ch) ? 'punctuation' : 'operator';
  },
  indent(state, after, context) {
    const closing = /^(?:end\b|until\b|else\b|elseif\b|[)\]}])/.test(after);
    return Math.max(0, state.blocks + state.depth - Number(closing)) * context.unit;
  },
  languageData: {
    commentTokens: { line: '--' },
    closeBrackets: { brackets: ['(', '[', '{', "'", '"', '`'] },
  },
});
