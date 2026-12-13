<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { moveBreakpoints } from '@/core/editor/breakpoints';
import { createDocument, mountDocument, rememberDocument } from '@/core/editor/documents';
import { Annotation, EditorState, StateEffect, StateField, Compartment, RangeSetBuilder } from '@codemirror/state';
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
  redo,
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
import { setDiagnostics, lintGutter, type Diagnostic as CmDiagnostic } from '@codemirror/lint';
import { tags as t } from '@lezer/highlight';
import type { Diagnostic, RedLookupEntry, SymbolResolution } from '@/composables/useBackend';
import { prefs } from '@/composables/usePreferences';
import { getShortcutKeys } from '@/composables/useKeybindings';

const props = withDefaults(
  defineProps<{
    modelValue: string;
    filePath: string;
    diagnostics: Diagnostic[];
    symbols: SymbolResolution[];
    wordWrap?: boolean;
    ghostText?: string | null;
    breakpoints?: number[];
    liveLine?: number;
  }>(),
  {
    wordWrap: true,
    ghostText: null,
    breakpoints: undefined,
    liveLine: undefined,
  }
);

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void;
  (e: 'save'): void;
  (e: 'breakpoint', line: number): void;
  (e: 'breakpoints-moved', path: string, lines: number[]): void;
  (e: 'format'): void;
  (e: 'select-symbol', entry: RedLookupEntry): void;
  (
    e: 'cursor-change',
    pos: {
      line: number;
      col: number;
      selectedLines: number;
      selectedChars: number;
      selectedText: string;
      /** Start and end of the main selection, as character offsets into the editor text. */
      selectionFrom: number;
      selectionTo: number;
    }
  ): void;
  (e: 'context-menu', payload: { x: number; y: number; selectedText: string }): void;
  (e: 'accept-ghost'): void;
  /** The suggestion on screen went away because the text or the cursor changed. The parent should clear `ghostText`. */
  (e: 'dismiss-ghost'): void;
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
/** Marks the one transaction that inserts an accepted suggestion, so it is not reported as a dismissal. */
const ghostAccepted = Annotation.define<boolean>();

const SVG_NS = 'http://www.w3.org/2000/svg';
const ICON_CHECK = ['M20 6 9 17l-5-5'];
const ICON_ALERT = [
  'm21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3',
  'M12 9v4',
  'M12 17h.01',
];

/** A small line icon made from fixed path data (no HTML strings). */
function lineIcon(paths: string[], size = 10): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', String(size));
  svg.setAttribute('height', String(size));
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '2.6');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');
  svg.style.flexShrink = '0';
  for (const d of paths) {
    const path = document.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', d);
    svg.appendChild(path);
  }
  return svg;
}

// Inline suggestion shown in faint text after the cursor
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
    /** Part of equality, so the pill is redrawn when the name style preference changes. */
    readonly nativeCase: string,
    readonly onSelect: (entry: RedLookupEntry) => void
  ) {
    super();
  }

  eq(other: ScoutSymbolWidget) {
    return (
      this.token === other.token &&
      this.entry?.id === other.entry?.id &&
      this.nativeCase === other.nativeCase
    );
  }

  toDOM(edView: EditorView) {
    const span = document.createElement('span');
    if (!this.entry) {
      span.className = 'cm-scout-pill cm-scout-pill--unknown';
      span.append(lineIcon(ICON_ALERT), 'Hash not found');
      span.title = 'This hash is not in RedLookup. Check for a typo.';
      return span;
    }

    const e = this.entry;
    let shownName = e.name;
    if (e.kind === 'native') {
      span.className = 'cm-scout-pill cm-scout-pill--native';
      shownName = this.nativeCase === 'pascal' && e.camel_name ? e.camel_name : e.name;
      span.append(lineIcon(ICON_CHECK), shownName);
      span.title = `${e.namespace ?? 'RDR3'} · ${e.apiset ?? 'client'} · ${e.hash_hex}. Click for details.`;
    } else if (e.kind === 'control') {
      span.className = 'cm-scout-pill cm-scout-pill--control';
      span.textContent = `[${e.key_hint ?? '?'}] ${e.name}`;
      span.title = `${e.name} (${e.hash_hex}). Click for details.`;
    } else {
      span.className = 'cm-scout-pill cm-scout-pill--asset';
      span.textContent = `${e.kind}: ${e.hash_hex}`;
      span.title = `${e.kind} · ${e.name} · ${e.hash_hex}. Click for details.`;
    }

    // The pill acts as a button: reachable with Tab, opened with Enter or Space.
    span.setAttribute('role', 'button');
    span.tabIndex = 0;
    span.setAttribute('aria-label', `Show details for ${shownName}`);
    span.addEventListener('mousedown', (ev) => {
      ev.preventDefault();
      this.onSelect(e);
    });
    span.addEventListener('keydown', (ev) => {
      if (ev.key === 'Enter' || ev.key === ' ') {
        ev.preventDefault();
        ev.stopPropagation();
        this.onSelect(e);
      } else if (ev.key === 'Escape') {
        ev.preventDefault();
        ev.stopPropagation();
        edView.focus();
      }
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
        widget: new ScoutSymbolWidget(item.token, item.entry, prefs.nativeCase, onSelect),
        side: 1,
      })
    );
  }
  return builder.finish();
}

// Built-in RedM autocomplete. The note beside each entry says what it does, in plain words.
const REDM_COMPLETIONS = [
  { label: 'CreateThread', type: 'function', info: 'Starts a loop or task that runs alongside the rest of your script' },
  { label: 'Wait', type: 'function', info: 'Pauses this loop for a number of milliseconds' },
  { label: 'RegisterNetEvent', type: 'function', info: 'Lets an event be sent between the client and the server' },
  { label: 'AddEventHandler', type: 'function', info: 'Runs your function when an event happens' },
  { label: 'TriggerServerEvent', type: 'function', info: 'Sends an event from the client to the server' },
  { label: 'TriggerClientEvent', type: 'function', info: 'Sends an event from the server to a player' },
  { label: 'Citizen.InvokeNative', type: 'function', info: 'Calls a game native by its hash' },
  { label: 'GetCurrentResourceName', type: 'function', info: 'The name of the resource this script is in' },
  { label: 'PlayerPedId', type: 'function', info: "The local player's character" },
  { label: 'GetEntityCoords', type: 'function', info: 'Where something is in the world, as a vector3' },
  { label: 'UiPromptRegisterBegin', type: 'function', info: 'Starts setting up an on-screen prompt' },
  { label: 'UiPromptSetControlAction', type: 'function', info: 'Sets which key the prompt uses' },
  { label: 'UiPromptSetText', type: 'function', info: 'Sets the prompt text (pass a CreateVarString value)' },
  { label: 'UiPromptSetHoldMode', type: 'function', info: 'Makes the player hold the key to confirm' },
  { label: 'UiPromptRegisterEnd', type: 'function', info: 'Finishes setting up the prompt' },
  { label: 'UiPromptDelete', type: 'function', info: 'Removes the prompt. Call it when your resource stops' },
  { label: 'SendNUIMessage', type: 'function', info: "Sends data to your resource's interface page" },
  { label: 'RegisterNUICallback', type: 'function', info: 'Runs your function when the interface page sends something back' },
  { label: 'SetNuiFocus', type: 'function', info: 'Gives the mouse and keyboard to the interface, or takes them back' },
  { label: 'MySQL.prepare.await', type: 'function', info: 'Runs a database query with oxmysql and waits for the result' },
  { label: "exports['feather-core']:RequireSession(src)", type: 'keyword', info: "Feather Framework: the player's session" },
  { label: 'exports.vorp_core:GetCore()', type: 'keyword', info: 'VORP Core: the current way to get the core' },
  { label: "exports['bcc-utils'].initiate()", type: 'keyword', info: 'BCC Utils: helpers for prompts, blips and more' },
  { label: "exports['rsg-core']:GetCoreObject()", type: 'keyword', info: 'RSG Core: gets the core object' },
  { label: "exports['redem_roleplay']:RedEM()", type: 'keyword', info: 'RedEM:RP: gets the core' },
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
  },
  // Visible keyboard focus for the find panel and the clickable pills in the code
  '.cm-textfield:focus-visible, .cm-button:focus-visible, .cm-search input:focus-visible': {
    outline: '2px solid var(--acc)',
    outlineOffset: '1px',
  },
  '.cm-scout-pill:focus-visible': {
    outline: '2px solid var(--acc)',
    outlineOffset: '1px',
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

async function loadLanguage(path:string) {
  const ext=path.split('.').pop()?.toLowerCase()??'';
  if (['ts','tsx','js','mjs','cjs','jsx'].includes(ext)) {
    const {javascript}=await import('@codemirror/lang-javascript');
    return javascript({typescript:ext.startsWith('ts'),jsx:ext.endsWith('x')});
  }
  if (ext==='html' || ext==='vue') return (await import('@codemirror/lang-html')).html();
  if (ext==='css' || ext==='scss') return (await import('@codemirror/lang-css')).css();
  if (ext==='json') return (await import('@codemirror/lang-json')).json();
  if (ext==='sql') return (await import('@codemirror/lang-sql')).sql();
  return luaLang;
}
async function setLanguage(path:string) {
  const lang=await loadLanguage(path).catch(()=>[]);
  if (view && props.filePath===path) view.dispatch({effects:langCompartment.reconfigure(lang)});
}

const numberCompartment=new Compartment();
function numberGutter() {
  if (!props.breakpoints || !props.filePath.toLowerCase().endsWith('.lua')) return lineNumbers();
  const lines=new Set(props.breakpoints);
  return lineNumbers({
    formatNumber:line=>props.liveLine===line?`▶ ${line}`:lines.has(line)?`● ${line}`:String(line),
    domEventHandlers:{
      mousedown(editor,block,e) {
        if ((e as MouseEvent).button!==0) return false;
        emit('breakpoint',editor.state.doc.lineAt(block.from).number);
        return true;
      },
    },
  });
}
watch([()=>props.breakpoints,()=>props.liveLine],()=>{
  view?.dispatch({effects:numberCompartment.reconfigure(numberGutter())});
});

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

/** True while a suggestion is actually drawn in the editor (not just held by the parent). */
function ghostIsShown(state: EditorState): boolean {
  return state.field(ghostDecorationField, false)?.size ? true : false;
}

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
          // Built from nodes with textContent: nothing from the file is ever parsed as HTML.
          const top = document.createElement('div');
          top.className = 'rh-top';
          const kind = document.createElement('span');
          kind.className = 'rh-kind rh-err';
          kind.textContent = 'Hash not found';
          const hash = document.createElement('code');
          hash.className = 'rh-hash';
          hash.textContent = word;
          top.append(kind, hash);

          const desc = document.createElement('p');
          desc.className = 'rh-desc';
          const keys = document.createElement('strong');
          keys.textContent = getShortcutKeys('redlookup') || 'Ctrl+K';
          desc.append(
            'This hash is not in RedLookup. Check for a typo, or press ',
            keys,
            ' to search for the right one.'
          );
          dom.append(top, desc);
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

        // mousedown is cancelled so the editor keeps its cursor; click does the work, so the
        // buttons also answer to Enter and Space.
        const inspectBtn = document.createElement('button');
        inspectBtn.type = 'button';
        inspectBtn.className = 'rh-btn rh-btn-acc';
        inspectBtn.textContent = 'See Details';
        inspectBtn.addEventListener('mousedown', (ev) => ev.preventDefault());
        inspectBtn.addEventListener('click', () => emit('select-symbol', entry));
        actions.appendChild(inspectBtn);

        const copyBtn = document.createElement('button');
        copyBtn.type = 'button';
        copyBtn.className = 'rh-btn';
        copyBtn.textContent = 'Copy Hash';
        copyBtn.addEventListener('mousedown', (ev) => ev.preventDefault());
        copyBtn.addEventListener('click', async () => {
          try {
            await navigator.clipboard.writeText(entry.hash_hex);
            copyBtn.textContent = 'Copied';
          } catch {
            copyBtn.textContent = 'Could not copy';
          }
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
  const startState = createDocument(props.filePath, props.modelValue, {
    extensions: [
      EditorState.allowMultipleSelections.of(true),
      numberCompartment.of(numberGutter()),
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
      langCompartment.of(props.filePath.toLowerCase().endsWith('.lua')?luaLang:[]),
      symbolDecorationsField,
      diagLineDecorationsField,
      ghostDecorationField,
      redmHoverTooltip,
      keymap.of([
        // Save and Tidy code are handled here and must not also reach the window-level shortcut
        // handler, which would run them a second time. `stopPropagation` makes CodeMirror call
        // event.stopPropagation() once the command has run.
        {
          key: 'Shift-Alt-f',
          stopPropagation: true,
          run: () => {
            emit('format');
            return true;
          },
        },
        {
          key: 'Shift-Alt-F',
          stopPropagation: true,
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
          // Only swallow Escape while a suggestion is really on screen.
          key: 'Escape',
          run: (v) => {
            if (props.ghostText && ghostIsShown(v.state)) {
              v.dispatch({ effects: setGhostEffect.of(null) });
              emit('accept-ghost');
              return true;
            }
            return false;
          },
        },
        {
          // Tab accepts a suggestion only while it is really on screen; otherwise it indents.
          key: 'Tab',
          run: (v) => {
            const ghost = props.ghostText;
            if (ghost && ghostIsShown(v.state)) {
              const sel = v.state.selection.main;
              v.dispatch({
                changes: { from: sel.from, to: sel.to, insert: ghost },
                selection: { anchor: sel.from + ghost.length },
                effects: setGhostEffect.of(null),
                annotations: ghostAccepted.of(true),
                userEvent: 'input.complete',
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
          stopPropagation: true,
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
        // Ctrl+I belongs to Ask Scout. CodeMirror's own Ctrl+I ("select parent syntax") ran first
        // and widened the selection, so Ask Scout then edited more than the user had selected.
        ...defaultKeymap.filter((binding) => binding.key !== 'Mod-i'),
        ...searchKeymap,
        ...historyKeymap,
        // Settings lists Ctrl+Shift+Z as the second Redo key. CodeMirror binds it on Mac and Linux only.
        { key: 'Mod-Shift-z', run: redo, preventDefault: true },
        ...foldKeymap,
      ]),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) {
          if (props.breakpoints?.length) {
            const lines = moveBreakpoints(props.breakpoints, update.startState.doc, update.state.doc, update.changes);
            if (lines.join(',') !== props.breakpoints.join(',')) emit('breakpoints-moved', props.filePath, lines);
          }
          emit('update:modelValue', update.state.doc.toString());
        }
        // A suggestion disappears from the screen as soon as the text or the cursor changes.
        // Tell the parent, so a later Tab cannot insert a suggestion nobody can see. The
        // transaction that shows a suggestion changes neither; the one that accepts it is marked.
        if (
          props.ghostText &&
          update.transactions.some(
            (tr) => (tr.docChanged || tr.selection !== undefined) && !tr.annotation(ghostAccepted)
          )
        ) {
          emit('dismiss-ghost');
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
            selectionFrom: sel.from,
            selectionTo: sel.to,
          });
        }
      }),
    ],
  });

  view = new EditorView({
    state: startState,
    parent: hostEl.value,
  });

  mountDocument(props.filePath, view);
  if (!props.filePath.toLowerCase().endsWith('.lua')) void setLanguage(props.filePath);
  view.dispatch({selection:view.state.selection});
  pushSymbols();
  pushDiagnostics();

  // A suggestion made for another editor is not shown in this one, so it must not stay armed.
  if (props.ghostText) emit('dismiss-ghost');

  // The parent mounts a fresh editor for each tab. Take the keyboard when nothing else has it
  // (the previous editor was just removed, or a tab was clicked), but never pull it away from a
  // field the user is typing in, such as the chat box or a search field.
  const active = document.activeElement;
  if (!active || active === document.body) view.focus();
});

watch(
  () => props.modelValue,
  (incoming) => {
    if (!view) return;
    const current = view.state.doc.toString();
    // The editor keeps line breaks as "\n". Compare like with like, so a file with Windows line
    // endings is not seen as changed (and a lone "\r" is never inserted as an extra line).
    const next = incoming.replace(/\r\n?/g, '\n');
    if (next === current) return;
    // Replace only the part that differs (skip the shared start and end). The cursor and scroll
    // position then stay where they were when the change is somewhere else, for example after
    // Tidy code or an edit made by Scout, instead of jumping to the top of the file.
    const max = Math.min(current.length, next.length);
    let start = 0;
    while (start < max && current.charCodeAt(start) === next.charCodeAt(start)) start++;
    let endCurrent = current.length;
    let endNext = next.length;
    while (
      endCurrent > start &&
      endNext > start &&
      current.charCodeAt(endCurrent - 1) === next.charCodeAt(endNext - 1)
    ) {
      endCurrent--;
      endNext--;
    }
    view.dispatch({
      changes: { from: start, to: endCurrent, insert: next.slice(start, endNext) },
    });
  }
);

watch(()=>props.filePath,setLanguage);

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
    navigator.clipboard
      .readText()
      .then((txt) => {
        if (txt) insertAtCursor(txt);
      })
      .catch(() => {
        /* clipboard not readable: nothing to paste */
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

/** Start, end and text of the main selection, as character offsets into the editor text. */
function getSelectionRange(): { from: number; to: number; text: string } | null {
  if (!view) return null;
  const sel = view.state.selection.main;
  return { from: sel.from, to: sel.to, text: view.state.sliceDoc(sel.from, sel.to) };
}

defineExpose({ insertAtCursor, jumpToLine, runCommand, getCursorContext, getTokenAtCursor, getSelectionRange });

onBeforeUnmount(() => {
  if (view) rememberDocument(props.filePath, view);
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
