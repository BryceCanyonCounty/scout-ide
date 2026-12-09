<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { EditorState, StateEffect, StateField, Compartment, RangeSetBuilder } from '@codemirror/state';
import {
  EditorView,
  Decoration,
  type DecorationSet,
  WidgetType,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  drawSelection,
  rectangularSelection,
  crosshairCursor,
  dropCursor,
  highlightSpecialChars,
  hoverTooltip,
  type Tooltip,
} from '@codemirror/view';
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
  toggleComment,
  moveLineUp,
  moveLineDown,
  copyLineDown,
  selectAll,
} from '@codemirror/commands';
import {
  searchKeymap,
  highlightSelectionMatches,
  openSearchPanel,
  selectNextOccurrence,
} from '@codemirror/search';
import {
  closeBrackets,
  closeBracketsKeymap,
  autocompletion,
  completionKeymap,
  type CompletionContext,
} from '@codemirror/autocomplete';
import {
  StreamLanguage,
  syntaxHighlighting,
  HighlightStyle,
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
} from '@codemirror/language';
import { lua } from '@codemirror/legacy-modes/mode/lua';
import { javascript } from '@codemirror/lang-javascript';
import { html } from '@codemirror/lang-html';
import { css } from '@codemirror/lang-css';
import { json } from '@codemirror/lang-json';
import { sql } from '@codemirror/lang-sql';
import { setDiagnostics, lintGutter, type Diagnostic as CmDiagnostic } from '@codemirror/lint';
import { tags as t } from '@lezer/highlight';
import type { Diagnostic, RedLookupEntry, SymbolResolution } from '@/composables/useBackend';
import { prefs } from '@/composables/usePreferences';

const props = withDefaults(
  defineProps<{
    modelValue: string;
    filePath: string;
    diagnostics: Diagnostic[];
    symbols: SymbolResolution[];
    wordWrap?: boolean;
    ghostText?: string | null;
  }>(),
  {
    wordWrap: true,
    ghostText: null,
  }
);

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void;
  (e: 'save'): void;
  (e: 'format'): void;
  (e: 'select-symbol', entry: RedLookupEntry): void;
  (e: 'cursor-change', pos: { line: number; col: number; selectedLines: number; selectedChars: number; selectedText: string }): void;
  (e: 'context-menu', payload: { x: number; y: number; selectedText: string }): void;
  (e: 'accept-ghost'): void;
  (e: 'trigger-fim'): void;
  (e: 'goto-definition', payload: { token: string; lineText: string }): void;
}>();

const hostEl = ref<HTMLElement | null>(null);
let view: EditorView | null = null;
const langCompartment = new Compartment();
const syntaxCompartment = new Compartment();
const wrapCompartment = new Compartment();

const setSymbolMapEffect = StateEffect.define<Map<string, RedLookupEntry | null>>();
const setGhostEffect = StateEffect.define<string | null>();
const setDiagLinesEffect = StateEffect.define<Array<{ line: number; severity: 'error' | 'warning' | 'info' }>>();

// Inline Ghost Text Widget (for Phase 3 local 1.5B SLM FIM / Next-Edit Prediction!)
class GhostTextWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  eq(other: GhostTextWidget) {
    return this.text === other.text;
  }
  toDOM() {
    const span = document.createElement('span');
    span.className = 'cm-scout-ghost';
    span.textContent = this.text;
    return span;
  }
  ignoreEvent() {
    return true;
  }
}

class ScoutSymbolWidget extends WidgetType {
  constructor(
    readonly token: string,
    readonly entry: RedLookupEntry | null,
    readonly onSelect: (entry: RedLookupEntry) => void
  ) {
    super();
  }

  eq(other: ScoutSymbolWidget) {
    return this.token === other.token && this.entry?.id === other.entry?.id;
  }

  toDOM() {
    const span = document.createElement('span');
    if (!this.entry) {
      span.className = 'cm-scout-pill cm-scout-pill--unknown';
      span.textContent = '⚠ unverified hash';
      span.title = `${this.token} not found in RedLookup RDR3/CFX DB`;
      return span;
    }

    const e = this.entry;
    if (e.kind === 'native') {
      span.className = 'cm-scout-pill cm-scout-pill--native';
      const label = prefs.nativeCase === 'pascal' && e.camel_name ? e.camel_name : e.name;
      span.textContent = `✓ ${label}`;
      span.title = `${e.namespace ?? 'RDR3'} · ${e.apiset ?? 'client'} · ${e.hash_hex}`;
    } else if (e.kind === 'control') {
      span.className = 'cm-scout-pill cm-scout-pill--control';
      span.textContent = `[${e.key_hint ?? '?'}] ${e.name}`;
      span.title = `${e.name} (${e.hash_hex})`;
    } else {
      span.className = 'cm-scout-pill cm-scout-pill--asset';
      span.textContent = `${e.kind}: ${e.hash_hex}`;
      span.title = `${e.kind} · ${e.name} · ${e.hash_hex}`;
    }

    span.addEventListener('mousedown', (ev) => {
      ev.preventDefault();
      this.onSelect(e);
    });
    return span;
  }

  ignoreEvent() {
    return true;
  }
}

function buildInlineDecorations(
  docText: string,
  symbolMap: Map<string, RedLookupEntry | null>,
  onSelect: (entry: RedLookupEntry) => void
): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  if (symbolMap.size === 0) return builder.finish();

  const matches: Array<{ pos: number; token: string; entry: RedLookupEntry | null }> = [];

  const hexRe = /\b(0x[0-9A-Fa-f]{8,16})\b/g;
  let m: RegExpExecArray | null;
  while ((m = hexRe.exec(docText)) !== null) {
    const tok = m[1];
    if (symbolMap.has(tok)) {
      const entry = symbolMap.get(tok) ?? null;
      const lineStart = docText.lastIndexOf('\n', m.index) + 1;
      const linePrefix = docText.slice(lineStart, m.index);
      if (entry || (tok.length >= 10 && linePrefix.includes('InvokeNative'))) {
        matches.push({ pos: m.index + tok.length, token: tok, entry });
      }
    }
  }

  const strRe = /['"`]([a-zA-Z0-9_]{3,64})['"`]/g;
  while ((m = strRe.exec(docText)) !== null) {
    const tok = m[1];
    const entry = symbolMap.get(tok);
    if (entry) {
      matches.push({ pos: m.index + m[0].length, token: tok, entry });
    }
  }

  matches.sort((a, b) => a.pos - b.pos);
  let lastPos = -1;
  for (const item of matches) {
    if (item.pos <= lastPos) continue;
    lastPos = item.pos;
    builder.add(
      item.pos,
      item.pos,
      Decoration.widget({
        widget: new ScoutSymbolWidget(item.token, item.entry, onSelect),
        side: 1,
      })
    );
  }
  return builder.finish();
}

// Built-in instant RedM/Cfx Lua autocomplete suggestions
const REDM_COMPLETIONS = [
  { label: 'CreateThread', type: 'function', info: 'Cfx.re async coroutine thread' },
  { label: 'Wait', type: 'function', info: 'Yield thread for ms milliseconds' },
  { label: 'RegisterNetEvent', type: 'function', info: 'Register networked Cfx event' },
  { label: 'AddEventHandler', type: 'function', info: 'Attach local/net event listener' },
  { label: 'TriggerServerEvent', type: 'function', info: 'Client -> Server network event' },
  { label: 'TriggerClientEvent', type: 'function', info: 'Server -> Client network event' },
  { label: 'Citizen.InvokeNative', type: 'function', info: 'Invoke RDR3 native by 64-bit hex hash' },
  { label: 'GetCurrentResourceName', type: 'function', info: 'Current resource folder name' },
  { label: 'PlayerPedId', type: 'function', info: 'Local player Ped handle' },
  { label: 'GetEntityCoords', type: 'function', info: 'Returns vector3 world coordinates' },
  { label: 'UiPromptRegisterBegin', type: 'function', info: 'Begin RDR3 native UI prompt' },
  { label: 'UiPromptSetControlAction', type: 'function', info: 'Bind control hash to prompt' },
  { label: 'UiPromptSetText', type: 'function', info: 'Set prompt label via CreateVarString' },
  { label: 'UiPromptSetHoldMode', type: 'function', info: 'Enable hold-to-confirm prompt' },
  { label: 'UiPromptRegisterEnd', type: 'function', info: 'Finalize UI prompt registration' },
  { label: 'UiPromptDelete', type: 'function', info: 'Clean up UI prompt on onResourceStop' },
  { label: 'SendNUIMessage', type: 'function', info: 'Send JSON message to ui_page NUI' },
  { label: 'RegisterNUICallback', type: 'function', info: 'Handle fetch() callback from NUI' },
  { label: 'SetNuiFocus', type: 'function', info: 'Toggle NUI mouse & keyboard focus' },
  { label: 'MySQL.prepare.await', type: 'function', info: 'oxmysql cached prepared statement' },
  { label: 'exports.vorp_core:GetCore()', type: 'keyword', info: 'Modern VORP Core export' },
  { label: "exports['feather-core']:RequireSession(src)", type: 'keyword', info: 'Feather Framework session contract' },
  { label: "exports['bcc-utils'].initiate()", type: 'keyword', info: 'BCC Utils API (Prompts/Blips/RPC)' },
  { label: "exports['rsg-core']:GetCoreObject()", type: 'keyword', info: 'RSG-Core framework object' },
  { label: "exports['redem_roleplay']:RedEM()", type: 'keyword', info: 'RedEM:RP 2023 Reboot core' },
];

function redmCompletionSource(context: CompletionContext) {
  const word = context.matchBefore(/[\w.:'[\]]*/);
  if (!word || (word.from === word.to && !context.explicit)) return null;
  if (word.text.length < 2 && !context.explicit) return null;
  return {
    from: word.from,
    options: REDM_COMPLETIONS,
  };
}

const saloonDarkHighlight = HighlightStyle.define([
  { tag: t.keyword, color: '#e76b6b', fontWeight: '600' },
  { tag: [t.name, t.deleted, t.character, t.macroName, t.variableName, t.propertyName], color: '#ede8e1' },
  { tag: [t.function(t.variableName), t.labelName], color: '#e0a44a' },
  { tag: [t.color, t.constant(t.name), t.standard(t.name)], color: '#6fa8e8' },
  { tag: [t.definition(t.name), t.separator, t.punctuation], color: '#d6d0c6' },
  { tag: [t.typeName, t.className, t.number, t.changed, t.annotation, t.modifier, t.self, t.namespace], color: '#b48ce8' },
  { tag: [t.operator, t.operatorKeyword], color: '#d6d0c6' },
  { tag: [t.url, t.escape, t.regexp, t.link, t.special(t.string)], color: '#6fb98a' },
  { tag: [t.meta, t.comment], color: '#8a837a', fontStyle: 'italic' },
  { tag: t.string, color: '#9fd8ae' },
  { tag: t.bool, color: '#e0a44a' },
]);

const parchmentLightHighlight = HighlightStyle.define([
  { tag: t.keyword, color: '#b32d2d', fontWeight: '600' },
  { tag: [t.name, t.deleted, t.character, t.macroName, t.variableName, t.propertyName], color: '#1e1b17' },
  { tag: [t.function(t.variableName), t.labelName], color: '#8f5200', fontWeight: '500' },
  { tag: [t.color, t.constant(t.name), t.standard(t.name)], color: '#1a569c' },
  { tag: [t.definition(t.name), t.separator, t.punctuation], color: '#3d3730' },
  { tag: [t.typeName, t.className, t.number, t.changed, t.annotation, t.modifier, t.self, t.namespace], color: '#6838a8' },
  { tag: [t.operator, t.operatorKeyword], color: '#3d3730' },
  { tag: [t.url, t.escape, t.regexp, t.link, t.special(t.string)], color: '#1d6b36' },
  { tag: [t.meta, t.comment], color: '#6f675d', fontStyle: 'italic' },
  { tag: t.string, color: '#1b6b38' },
  { tag: t.bool, color: '#9c4e00', fontWeight: '600' },
]);

function syntaxExtForTheme(theme: 'dark' | 'light') {
  return syntaxHighlighting(theme === 'light' ? parchmentLightHighlight : saloonDarkHighlight, {
    fallback: true,
  });
}

const scoutEditorTheme = EditorView.theme({
  '&': {
    height: '100%',
    backgroundColor: 'var(--code)',
    color: 'var(--text)',
    fontFamily: 'var(--mono)',
    fontSize: '13px',
  },
  '.cm-scroller': {
    overflow: 'auto',
    fontFamily: 'var(--mono)',
    lineHeight: '1.62',
  },
  '.cm-content': {
    padding: '12px 12px 80px 0',
    caretColor: 'var(--acc)',
  },
  '.cm-gutters': {
    backgroundColor: 'var(--bar)',
    color: 'var(--muted)',
    borderRight: '1px solid var(--line)',
    fontFamily: 'var(--mono)',
    fontSize: '11.5px',
  },
  '.cm-activeLine': {
    backgroundColor: 'rgba(231, 107, 107, 0.06)',
  },
  '.cm-activeLineGutter': {
    backgroundColor: 'rgba(231, 107, 107, 0.12)',
    color: 'var(--text)',
  },
  // Crisp multi-line selection highlight in both Saloon Dark & Parchment Light
  '.cm-selectionLayer .cm-selectionBackground': {
    backgroundColor: 'rgba(231, 107, 107, 0.28) !important',
  },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
    backgroundColor: 'rgba(231, 107, 107, 0.34) !important',
  },
  '.cm-selectionMatch': {
    backgroundColor: 'rgba(224, 164, 74, 0.22)',
    borderRadius: '2px',
  },
  '.cm-cursor, .cm-dropCursor': {
    borderLeftColor: 'var(--acc)',
    borderLeftWidth: '2px',
  },
  // Styled Find & Replace panel (Ctrl+F / Ctrl+H)
  '.cm-panels': {
    backgroundColor: 'var(--bar)',
    color: 'var(--text)',
    borderBottom: '1px solid var(--line)',
  },
  '.cm-search': {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '6px',
    padding: '8px 12px',
    fontSize: '12px',
    fontFamily: 'var(--sans)',
  },
  '.cm-textfield': {
    backgroundColor: 'var(--code)',
    color: 'var(--text)',
    border: '1px solid var(--line2)',
    borderRadius: '6px',
    padding: '4px 8px',
    fontFamily: 'var(--mono)',
    fontSize: '12px',
    outline: 'none',
  },
  '.cm-button': {
    backgroundImage: 'none',
    backgroundColor: 'var(--subtle)',
    color: 'var(--text)',
    border: '1px solid var(--line2)',
    borderRadius: '6px',
    padding: '4px 9px',
    cursor: 'pointer',
    fontSize: '11.5px',
  },
  '.cm-button:hover': {
    borderColor: 'var(--acc-border)',
  },
  '.cm-tooltip': {
    backgroundColor: 'var(--surface)',
    border: '1px solid var(--line2)',
    borderRadius: '8px',
    color: 'var(--text)',
    boxShadow: 'var(--shadow)',
  },
  '.cm-tooltip-autocomplete > ul > li[aria-selected]': {
    backgroundColor: 'var(--acc-soft)',
    color: 'var(--acc)',
  },
  '.cm-scout-ghost': {
    color: 'var(--faint)',
    fontStyle: 'italic',
    opacity: '0.78',
    pointerEvents: 'none',
  },
  '.cm-diagnostic-error': { backgroundColor: 'var(--err-bg)', padding: '6px 8px' },
  '.cm-diagnostic-warning': { backgroundColor: 'var(--warn-bg)', padding: '6px 8px' },
  '.cm-diagnostic-info': { backgroundColor: 'var(--info-bg)', padding: '6px 8px' },
  // Full-width IDE error & warning line highlights + crisp wavy underlines
  '.cm-error-line': {
    backgroundColor: 'rgba(240, 138, 138, 0.14) !important',
    boxShadow: 'inset 3px 0 0 var(--err)',
  },
  '.cm-warning-line': {
    backgroundColor: 'rgba(240, 188, 104, 0.11) !important',
    boxShadow: 'inset 3px 0 0 var(--warn)',
  },
  '.cm-lintRange-error': {
    backgroundImage: 'none !important',
    textDecoration: 'underline wavy var(--err)',
    textUnderlineOffset: '3px',
  },
  '.cm-lintRange-warning': {
    backgroundImage: 'none !important',
    textDecoration: 'underline wavy var(--warn)',
    textUnderlineOffset: '3px',
  },
  '.cm-lintRange-info': {
    backgroundImage: 'none !important',
    textDecoration: 'underline dotted var(--info)',
    textUnderlineOffset: '3px',
  },
});

const luaLang = StreamLanguage.define({
  ...lua,
  languageData: {
    commentTokens: { line: '--' },
    closeBrackets: { brackets: ['(', '[', '{', "'", '"', '`'] },
  },
});

function languageForPath(filePath: string) {
  const lower = filePath.toLowerCase();
  if (lower.endsWith('.lua')) return luaLang;
  if (lower.endsWith('.ts') || lower.endsWith('.tsx')) return javascript({ typescript: true });
  if (lower.endsWith('.js') || lower.endsWith('.mjs') || lower.endsWith('.cjs')) return javascript();
  if (lower.endsWith('.html') || lower.endsWith('.vue')) return html();
  if (lower.endsWith('.css') || lower.endsWith('.scss')) return css();
  if (lower.endsWith('.json')) return json();
  if (lower.endsWith('.sql')) return sql();
  return luaLang;
}

let cachedSymbolMap = new Map<string, RedLookupEntry | null>();

const symbolDecorationsField = StateField.define<DecorationSet>({
  create() {
    return Decoration.none;
  },
  update(decos, tr) {
    for (const eff of tr.effects) {
      if (eff.is(setSymbolMapEffect)) {
        cachedSymbolMap = eff.value;
        return buildInlineDecorations(tr.state.doc.toString(), cachedSymbolMap, (entry) => {
          emit('select-symbol', entry);
        });
      }
    }
    if (tr.docChanged) {
      return buildInlineDecorations(tr.state.doc.toString(), cachedSymbolMap, (entry) => {
        emit('select-symbol', entry);
      });
    }
    return decos;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const ghostDecorationField = StateField.define<DecorationSet>({
  create() {
    return Decoration.none;
  },
  update(decos, tr) {
    for (const eff of tr.effects) {
      if (eff.is(setGhostEffect)) {
        if (!eff.value) return Decoration.none;
        const pos = tr.state.selection.main.head;
        return Decoration.set([
          Decoration.widget({ widget: new GhostTextWidget(eff.value), side: 1 }).range(pos),
        ]);
      }
    }
    if (tr.docChanged || tr.selection) {
      return Decoration.none;
    }
    return decos;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const diagLineDecorationsField = StateField.define<DecorationSet>({
  create() {
    return Decoration.none;
  },
  update(decos, tr) {
    for (const eff of tr.effects) {
      if (eff.is(setDiagLinesEffect)) {
        const builder = new RangeSetBuilder<Decoration>();
        const seen = new Map<number, 'error' | 'warning'>();
        for (const item of eff.value) {
          if (item.severity === 'error') seen.set(item.line, 'error');
          else if (item.severity === 'warning' && !seen.has(item.line)) seen.set(item.line, 'warning');
        }
        const sortedLines = Array.from(seen.keys()).sort((a, b) => a - b);
        for (const ln of sortedLines) {
          if (ln >= 1 && ln <= tr.state.doc.lines) {
            const lineInfo = tr.state.doc.line(ln);
            const cls = seen.get(ln) === 'error' ? 'cm-error-line' : 'cm-warning-line';
            builder.add(lineInfo.from, lineInfo.from, Decoration.line({ class: cls }));
          }
        }
        return builder.finish();
      }
    }
    return decos.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});

const redmHoverTooltip = hoverTooltip(
  (edView, pos, side): Tooltip | null => {
    if (cachedSymbolMap.size === 0) return null;
    const { from, to, text } = edView.state.doc.lineAt(pos);
    let start = pos;
    let end = pos;
    while (start > from && /[0-9A-Za-z_xX]/.test(text[start - from - 1])) start--;
    while (end < to && /[0-9A-Za-z_xX]/.test(text[end - from])) end++;
    if ((start === pos && side < 0) || (end === pos && side > 0) || start === end) return null;

    const word = text.slice(start - from, end - from);
    if (!cachedSymbolMap.has(word)) return null;
    const entry = cachedSymbolMap.get(word) ?? null;

    return {
      pos: start,
      end,
      above: true,
      create() {
        const dom = document.createElement('div');
        dom.className = 'cm-redm-hover';

        if (!entry) {
          dom.innerHTML = `
            <div class="rh-top">
              <span class="rh-kind rh-err">UNVERIFIED HASH</span>
              <code class="rh-hash">${word}</code>
            </div>
            <p class="rh-desc">Not found in the local RedLookup RDR3/Cfx.re database. Press <strong>Ctrl+K</strong> to find a verified native hash.</p>
          `;
          return { dom };
        }

        const title =
          entry.kind === 'native' && prefs.nativeCase === 'pascal' && entry.camel_name
            ? entry.camel_name
            : entry.name;

        let sig = '';
        if (entry.kind === 'native') {
          try {
            const params: Array<{ name: string; type: string }> = entry.params_json
              ? JSON.parse(entry.params_json)
              : [];
            const pList = params.map((p) => `${p.type} ${p.name}`).join(', ');
            sig = `${title}(${pList})${entry.return_type ? ' -> ' + entry.return_type : ''}`;
          } catch {
            sig = `${title}()`;
          }
        }

        const top = document.createElement('div');
        top.className = 'rh-top';

        const kindSpan = document.createElement('span');
        kindSpan.className = `rh-kind rh-${entry.kind}`;
        kindSpan.textContent = entry.kind.toUpperCase();
        top.appendChild(kindSpan);

        if (entry.namespace) {
          const nsSpan = document.createElement('span');
          nsSpan.className = 'rh-meta';
          nsSpan.textContent = entry.namespace;
          top.appendChild(nsSpan);
        }
        if (entry.apiset) {
          const apiSpan = document.createElement('span');
          apiSpan.className = 'rh-meta';
          apiSpan.textContent = entry.apiset;
          top.appendChild(apiSpan);
        }
        if (entry.key_hint) {
          const keySpan = document.createElement('span');
          keySpan.className = 'rh-key';
          keySpan.textContent = `[${entry.key_hint}]`;
          top.appendChild(keySpan);
        }
        dom.appendChild(top);

        const nameEl = document.createElement('div');
        nameEl.className = 'rh-title';
        nameEl.textContent = title;
        dom.appendChild(nameEl);

        const hashRow = document.createElement('div');
        hashRow.className = 'rh-hash-row';
        hashRow.textContent = entry.hash_hex;
        dom.appendChild(hashRow);

        if (sig) {
          const sigEl = document.createElement('pre');
          sigEl.className = 'rh-sig';
          sigEl.textContent = sig;
          dom.appendChild(sigEl);
        }

        if (entry.description) {
          const descEl = document.createElement('p');
          descEl.className = 'rh-desc';
          descEl.textContent =
            entry.description.length > 180
              ? entry.description.slice(0, 180) + '…'
              : entry.description;
          dom.appendChild(descEl);
        }

        const actions = document.createElement('div');
        actions.className = 'rh-actions';

        const inspectBtn = document.createElement('button');
        inspectBtn.className = 'rh-btn rh-btn-acc';
        inspectBtn.textContent = 'Inspect in RedLookup';
        inspectBtn.addEventListener('mousedown', (ev) => {
          ev.preventDefault();
          emit('select-symbol', entry);
        });
        actions.appendChild(inspectBtn);

        const copyBtn = document.createElement('button');
        copyBtn.className = 'rh-btn';
        copyBtn.textContent = 'Copy Hash';
        copyBtn.addEventListener('mousedown', (ev) => {
          ev.preventDefault();
          navigator.clipboard?.writeText(entry.hash_hex);
          copyBtn.textContent = 'Copied ✓';
          window.setTimeout(() => (copyBtn.textContent = 'Copy Hash'), 1200);
        });
        actions.appendChild(copyBtn);

        dom.appendChild(actions);
        return { dom };
      },
    };
  },
  { hoverTime: 180 }
);

function pushDiagnostics() {
  if (!view) return;
  const doc = view.state.doc;
  const mapped: CmDiagnostic[] = [];
  const lineItems: Array<{ line: number; severity: 'error' | 'warning' | 'info' }> = [];
  for (const d of props.diagnostics) {
    const lineNo = Math.min(Math.max(1, d.line), doc.lines);
    const lineInfo = doc.line(lineNo);
    const from = Math.min(lineInfo.from + Math.max(0, d.col - 1), lineInfo.to);
    const to = Math.min(
      Math.max(from + 1, lineInfo.from + Math.max(1, d.end_col - 1)),
      lineInfo.to
    );
    mapped.push({
      from,
      to: Math.max(from, to),
      severity: d.severity,
      source: `Scout · ${d.code}`,
      message: d.suggestion ? `${d.message}\nFix: ${d.suggestion}` : d.message,
    });
    lineItems.push({ line: lineNo, severity: d.severity });
  }
  view.dispatch(setDiagnostics(view.state, mapped), {
    effects: setDiagLinesEffect.of(lineItems),
  });
}

function pushSymbols() {
  if (!view) return;
  const map = new Map<string, RedLookupEntry | null>();
  for (const s of props.symbols) {
    map.set(s.token, s.entry ?? null);
  }
  view.dispatch({ effects: setSymbolMapEffect.of(map) });
}

function handleContextMenu(ev: MouseEvent) {
  ev.preventDefault();
  let selectedText = '';
  if (view) {
    const sel = view.state.selection.main;
    selectedText = view.state.sliceDoc(sel.from, sel.to);
  }
  emit('context-menu', { x: ev.clientX, y: ev.clientY, selectedText });
}

onMounted(() => {
  if (!hostEl.value) return;
  const startState = EditorState.create({
    doc: props.modelValue,
    extensions: [
      EditorState.allowMultipleSelections.of(true),
      lineNumbers(),
      lintGutter(),
      highlightSpecialChars(),
      highlightActiveLineGutter(),
      history(),
      foldGutter(),
      drawSelection({ drawRangeCursor: true }),
      dropCursor(),
      rectangularSelection(),
      crosshairCursor(),
      indentOnInput(),
      bracketMatching(),
      closeBrackets(),
      autocompletion({ override: [redmCompletionSource] }),
      highlightActiveLine(),
      highlightSelectionMatches(),
      syntaxCompartment.of(syntaxExtForTheme(prefs.theme)),
      wrapCompartment.of(props.wordWrap ? EditorView.lineWrapping : []),
      scoutEditorTheme,
      langCompartment.of(languageForPath(props.filePath)),
      symbolDecorationsField,
      diagLineDecorationsField,
      ghostDecorationField,
      redmHoverTooltip,
      keymap.of([
        {
          key: 'Shift-Alt-f',
          run: () => {
            emit('format');
            return true;
          },
        },
        {
          key: 'Shift-Alt-F',
          run: () => {
            emit('format');
            return true;
          },
        },
        {
          key: 'Alt-\\',
          run: () => {
            emit('trigger-fim');
            return true;
          },
        },
        {
          key: 'Escape',
          run: (v) => {
            if (props.ghostText) {
              v.dispatch({ effects: setGhostEffect.of(null) });
              emit('accept-ghost');
              return true;
            }
            return false;
          },
        },
        {
          key: 'Tab',
          run: (v) => {
            if (props.ghostText) {
              const sel = v.state.selection.main;
              v.dispatch({
                changes: { from: sel.from, to: sel.to, insert: props.ghostText },
                selection: { anchor: sel.from + props.ghostText.length },
                effects: setGhostEffect.of(null),
              });
              emit('accept-ghost');
              return true;
            }
            return false;
          },
        },
        {
          key: 'F12',
          run: () => {
            const tok = getTokenAtCursor();
            if (tok) emit('goto-definition', tok);
            return true;
          },
        },
        {
          key: 'Mod-s',
          run: () => {
            emit('save');
            return true;
          },
        },
        { key: 'Mod-/', run: toggleComment },
        { key: 'Mod-d', run: selectNextOccurrence, preventDefault: true },
        { key: 'Alt-ArrowUp', run: moveLineUp },
        { key: 'Alt-ArrowDown', run: moveLineDown },
        { key: 'Shift-Alt-ArrowDown', run: copyLineDown },
        indentWithTab,
        ...closeBracketsKeymap,
        ...completionKeymap,
        ...defaultKeymap,
        ...searchKeymap,
        ...historyKeymap,
        ...foldKeymap,
      ]),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) {
          emit('update:modelValue', update.state.doc.toString());
        }
        if (update.selectionSet) {
          const sel = update.state.selection.main;
          const headLine = update.state.doc.lineAt(sel.head);
          const fromLine = update.state.doc.lineAt(sel.from);
          const toLine = update.state.doc.lineAt(sel.to);
          const selectedChars = Math.abs(sel.to - sel.from);
          const selectedLines = selectedChars > 0 ? toLine.number - fromLine.number + 1 : 0;
          const selectedText = selectedChars > 0 ? update.state.sliceDoc(sel.from, sel.to) : '';
          emit('cursor-change', {
            line: headLine.number,
            col: sel.head - headLine.from + 1,
            selectedLines,
            selectedChars,
            selectedText,
          });
        }
      }),
    ],
  });

  view = new EditorView({
    state: startState,
    parent: hostEl.value,
  });

  pushSymbols();
  pushDiagnostics();
});

watch(
  () => props.modelValue,
  (next) => {
    if (!view) return;
    const current = view.state.doc.toString();
    if (next !== current) {
      view.dispatch({
        changes: { from: 0, to: current.length, insert: next },
      });
    }
  }
);

watch(
  () => props.filePath,
  (nextPath) => {
    if (!view) return;
    view.dispatch({
      effects: langCompartment.reconfigure(languageForPath(nextPath)),
    });
  }
);

watch(
  () => prefs.theme,
  (nextTheme) => {
    if (!view) return;
    view.dispatch({
      effects: syntaxCompartment.reconfigure(syntaxExtForTheme(nextTheme)),
    });
  }
);

watch(
  () => props.wordWrap,
  (wrap) => {
    if (!view) return;
    view.dispatch({
      effects: wrapCompartment.reconfigure(wrap ? EditorView.lineWrapping : []),
    });
  }
);

watch(
  () => props.ghostText,
  (ghost) => {
    if (!view) return;
    view.dispatch({ effects: setGhostEffect.of(ghost ?? null) });
  }
);

watch(() => props.diagnostics, pushDiagnostics, { deep: true });
watch(() => props.symbols, pushSymbols, { deep: true });
watch(() => prefs.nativeCase, pushSymbols);

function insertAtCursor(snippet: string) {
  if (!view) return;
  const sel = view.state.selection.main;
  view.dispatch({
    changes: { from: sel.from, to: sel.to, insert: snippet },
    selection: { anchor: sel.from + snippet.length },
  });
  view.focus();
}

function jumpToLine(lineNo: number) {
  if (!view) return;
  const clamped = Math.min(Math.max(1, lineNo), view.state.doc.lines);
  const line = view.state.doc.line(clamped);
  view.dispatch({
    selection: { anchor: line.from },
    effects: EditorView.scrollIntoView(line.from, { y: 'center' }),
  });
  view.focus();
}

function runCommand(cmd: 'comment' | 'find' | 'selectAll' | 'duplicate' | 'moveUp' | 'moveDown' | 'copy' | 'cut' | 'paste') {
  if (!view) return;
  const sel = view.state.selection.main;
  if (cmd === 'comment') toggleComment(view);
  else if (cmd === 'find') openSearchPanel(view);
  else if (cmd === 'selectAll') selectAll(view);
  else if (cmd === 'duplicate') copyLineDown(view);
  else if (cmd === 'moveUp') moveLineUp(view);
  else if (cmd === 'moveDown') moveLineDown(view);
  else if (cmd === 'copy') {
    const txt = view.state.sliceDoc(sel.from, sel.to);
    if (txt) navigator.clipboard.writeText(txt);
  } else if (cmd === 'cut') {
    const txt = view.state.sliceDoc(sel.from, sel.to);
    if (txt) {
      navigator.clipboard.writeText(txt);
      view.dispatch({ changes: { from: sel.from, to: sel.to, insert: '' } });
    }
  } else if (cmd === 'paste') {
    navigator.clipboard.readText().then((txt) => {
      if (txt) insertAtCursor(txt);
    });
  }
  view.focus();
}

function getCursorContext(): { prefix: string; suffix: string } | null {
  if (!view) return null;
  const pos = view.state.selection.main.head;
  const full = view.state.doc.toString();
  return {
    prefix: full.slice(0, pos),
    suffix: full.slice(pos),
  };
}

function getTokenAtCursor(): { token: string; lineText: string } | null {
  if (!view) return null;
  const pos = view.state.selection.main.head;
  const line = view.state.doc.lineAt(pos);
  const col = pos - line.from;
  const text = line.text;
  // First check if cursor is inside a quoted RedM event/export string like 'scout:valentine:checkIn' or "bcc-utils"
  const quoteRe = /['"]([^'"]{2,120})['"]/g;
  let qm: RegExpExecArray | null;
  while ((qm = quoteRe.exec(text)) !== null) {
    if (col >= qm.index && col <= qm.index + qm[0].length) {
      return { token: qm[1], lineText: text };
    }
  }
  // Otherwise grab the Lua identifier under cursor
  let s = col;
  let e = col;
  while (s > 0 && /[A-Za-z0-9_:]/.test(text[s - 1])) s--;
  while (e < text.length && /[A-Za-z0-9_:]/.test(text[e])) e++;
  const ident = text.slice(s, e).trim();
  if (!ident) return null;
  return { token: ident, lineText: text };
}

defineExpose({ insertAtCursor, jumpToLine, runCommand, getCursorContext, getTokenAtCursor });

onBeforeUnmount(() => {
  view?.destroy();
  view = null;
});
</script>

<template>
  <div ref="hostEl" class="cm-host" @contextmenu="handleContextMenu"></div>
</template>

<style scoped>
.cm-host {
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: var(--code);
}
</style>
