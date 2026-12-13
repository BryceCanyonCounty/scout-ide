/**
 * Reads a resource's real Lua and SQL files and turns them into Logic steps and Database tables,
 * so the visual Logic / Database parts show what the script actually does (not a demo template).
 *
 * Every step remembers the file and line it came from, plus "anchors": the exact pieces of source
 * text each setting was read from. Editing a setting in the visual editor rewrites that piece of
 * the original file (see `patchLogicSources`), so Visual and Code are two views of the same script.
 */
import {
  createFlowNode,
  nextNodeId,
  type FlowEdge,
  type FlowNode,
  type FlowNodeKind,
  type SqlColumn,
  type SqlTableDef,
} from './flowModel';

import { applyLiterals, indexLiterals, revision, type SourceChange } from '@/core/studio/literals';

export interface SourceAnchor {
  filePath?: string;
  reference?: string;
  revision?: string;
  line?: number;
  /** Exact source text the value sits in, e.g. `RegisterCommand('saloon'`. */
  raw: string;
  /** The value as it appears inside `raw`. */
  value: string;
  /** Where `raw` started in the file when it was read. */
  offset: number;
}

export interface FlowSource {
  baseline?: Record<string, string>;
  amountReference?: string;
  revision?: string;
  filePath: string;
  fileName: string;
  line: number;
  anchors?: Record<string, SourceAnchor>;
}

export type SourcedFlowNode = FlowNode & { source?: FlowSource };

function lineAt(src: string, offset: number): number {
  let n = 1;
  for (let i = 0; i < offset && i < src.length; i++) if (src.charCodeAt(i) === 10) n++;
  return n;
}

function sideFromPath(filePath: string, src: string): 'client' | 'server' {
  const p = filePath.replace(/\\/g, '/').toLowerCase();
  // The marker nearest the file decides, so C:/server/resources/shop/client/main.lua is client code.
  const lastAt = (re: RegExp) => Math.max(-1, ...Array.from(p.matchAll(re), (m) => m.index ?? -1));
  const server = lastAt(/(?:^|\/)(?:server(?:\/|_|\.)|sv_)|server\.lua$/g);
  const client = lastAt(/(?:^|\/)(?:client(?:\/|_|\.)|cl_)|client\.lua$/g);
  if (server !== client) return server > client ? 'server' : 'client';
  return /MySQL\.|exports\.oxmysql|RegisterServerEvent|GetPlayerName\(/.test(src) ? 'server' : 'client';
}

/** Start and text of the function that begins right after `from`, up to its matching `end`. */
function functionBody(src: string, from: number): { start: number; text: string } {
  const start = src.indexOf('function', from);
  if (start === -1 || start - from > 160) return { start: -1, text: '' };
  const re = /\b(function|if|for|while|do|repeat|end|until)\b/g;
  re.lastIndex = start;
  let depth = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(src)) !== null) {
    const w = m[1];
    if (w === 'function' || w === 'if' || w === 'for' || w === 'while' || w === 'repeat') {
      depth++;
    } else if (w === 'do') {
      const before = src.slice(Math.max(0, m.index - 200), m.index);
      if (!/\b(for|while)\b[^\n]*$/.test(before)) depth++;
    } else if (w === 'end' || w === 'until') {
      depth--;
      if (depth === 0) return { start, text: src.slice(start, m.index + w.length) };
    }
  }
  return { start, text: src.slice(start) };
}

/** An anchor for group `g` of a regex match whose match text starts at absolute `base`. */
function anchorOf(matchText: string, value: string, base: number): SourceAnchor {
  return { raw: matchText, value, offset: base };
}

interface Found {
  kind: FlowNodeKind;
  side: 'client' | 'server';
  title: string;
  config: Record<string, string>;
  anchors: Record<string, SourceAnchor>;
  offset: number;
  body: { start: number; text: string };
}

function scanTriggers(src: string, side: 'client' | 'server'): Found[] {
  const out: Found[] = [];
  let m: RegExpExecArray | null;

  const cmd = /RegisterCommand\s*\(\s*['"]([^'"]+)['"]/g;
  while ((m = cmd.exec(src))) {
    out.push({
      kind: 'trigger_command',
      side,
      title: `/${m[1]}`,
      config: { command: m[1], serverEvent: '' },
      anchors: { command: anchorOf(m[0], m[1], m.index) },
      offset: m.index,
      body: functionBody(src, m.index),
    });
  }

  const nui = /RegisterNUICallback\s*\(\s*['"]([^'"]+)['"]/g;
  while ((m = nui.exec(src))) {
    out.push({
      kind: 'trigger_nui',
      side: 'client',
      title: `Interface: ${m[1]}`,
      config: { callbackName: m[1], serverEvent: '' },
      anchors: { callbackName: anchorOf(m[0], m[1], m.index) },
      offset: m.index,
      body: functionBody(src, m.index),
    });
  }

  const ev = /(?:RegisterNetEvent|RegisterServerEvent|AddEventHandler)\s*\(\s*['"]([^'"]+)['"]/g;
  while ((m = ev.exec(src))) {
    const name = m[1];
    if (/^(onResourceStop|onResourceStart|onClientResourceStart|onClientResourceStop|playerDropped)$/.test(name)) continue;
    // RegisterNetEvent('x') with no handler: the function after it belongs to the next call.
    if (/^\s*\)/.test(src.slice(m.index + m[0].length))) continue;
    const body = functionBody(src, m.index);
    if (!body.text) continue; // a bare RegisterNetEvent('x') without a handler
    out.push({
      kind: 'trigger_netevent',
      side,
      title: `Event: ${name}`,
      config: { eventName: name },
      anchors: { eventName: anchorOf(m[0], name, m.index) },
      offset: m.index,
      body,
    });
  }

  const prompt = /(?:UiPromptRegisterBegin|PromptRegisterBegin|0x04F97DE45A519419)/g;
  if ((m = prompt.exec(src))) {
    const anchors: Record<string, SourceAnchor> = {};
    const config: Record<string, string> = { label: 'Interact', controlHash: '0x760A9C6F', coords: '', distance: '2.5', serverEvent: '' };
    const coordRe = /vector3\s*\(([^)]*)\)/.exec(src);
    if (coordRe) {
      config.coords = coordRe[1].trim();
      anchors.coords = anchorOf(coordRe[0], coordRe[1].trim(), coordRe.index);
    }
    const labelRe = /(?:VarString|CreateVarString)\s*\([^,]+,\s*['"]LITERAL_STRING['"]\s*,\s*['"]([^'"]+)['"]/.exec(src);
    if (labelRe) {
      config.label = labelRe[1];
      anchors.label = anchorOf(labelRe[0], labelRe[1], labelRe.index);
    }
    const distRe = /dist\s*<\s*([\d.]+)/.exec(src);
    if (distRe) {
      config.distance = distRe[1];
      anchors.distance = anchorOf(distRe[0], distRe[1], distRe.index);
    }
    const keyRe = /(0x[0-9A-Fa-f]{8})\b(?=[^\n]*--\s*INPUT_)/.exec(src);
    if (keyRe) {
      config.controlHash = keyRe[1];
      anchors.controlHash = anchorOf(keyRe[0], keyRe[1], keyRe.index);
    }
    out.push({
      kind: 'trigger_prompt',
      side: 'client',
      title: `Prompt: ${config.label}`,
      config,
      anchors,
      offset: m.index,
      body: { start: -1, text: '' },
    });
  }
  return out.sort((a, b) => a.offset - b.offset);
}

interface Action {
  amountReference?: string;
  kind: FlowNodeKind;
  title: string;
  config: Record<string, string>;
  anchors: Record<string, SourceAnchor>;
  at: number; // absolute offset in the file
  emits?: string;
  /** Name of the local function this step was found in, when it came from a call. */
  via?: string;
}

/** Steps a handler performs, in the order they appear in its body. Calls to the file's own local
 *  functions are followed one level, so `setSaloonUi(true)` shows what setSaloonUi actually does. */
function scanActions(
  src: string,
  body: { start: number; text: string },
  localFns?: Map<string, { start: number; text: string }>,
  depth = 0
): Action[] {
  const acts: Action[] = [];
  if (body.start < 0 || !body.text) return acts;
  const text = body.text;
  const base = body.start;
  let m: RegExpExecArray | null;

  if (localFns && depth === 0) {
    const callRe = /\b([A-Za-z_][A-Za-z0-9_]*)\s*\(/g;
    const seen = new Set<string>();
    while ((m = callRe.exec(text))) {
      const fn = localFns.get(m[1]);
      if (!fn || seen.has(m[1]) || fn.start === base) continue;
      seen.add(m[1]);
      for (const a of scanActions(src, fn, localFns, depth + 1)) {
        acts.push({ ...a, at: base + m.index, via: m[1] });
      }
    }
  }

  const sqlCall = /(?:MySQL\.[\w.]+|exports\.oxmysql:\w+|exports\[['"]oxmysql['"]\]:\w+|FeatherCore\.DB\.\w+)\s*\(\s*(['"`])([^'"`]+)\1/g;
  while ((m = sqlCall.exec(text))) {
    const q = m[2];
    const qStart = base + m.index + m[0].indexOf(q);
    const sub = (re: RegExp) => {
      const r = re.exec(q);
      return r ? { value: r[1], anchor: anchorOf(r[0], r[1], qStart + r.index) } : null;
    };
    const table = sub(/\b(?:FROM|INTO|UPDATE)\s+`?(\w+)`?/i);
    const where = sub(/WHERE\s+`?(\w+)`?/i);
    const anchors: Record<string, SourceAnchor> = {};
    if (table) anchors.table = table.anchor;
    if (where) anchors.whereCol = where.anchor;
    const tName = table?.value ?? 'table';
    if (/^\s*SELECT/i.test(q)) {
      const lim = sub(/LIMIT\s+(\d+)/i);
      if (lim) anchors.limit = lim.anchor;
      acts.push({ kind: 'db_select', title: `Load ${tName}`, config: { table: tName, whereCol: where?.value ?? '', limit: lim?.value ?? '' }, anchors, at: base + m.index });
    } else if (/^\s*INSERT/i.test(q)) {
      const cols = sub(/\(\s*([^)]+?)\s*\)/);
      if (cols) anchors.columns = cols.anchor;
      acts.push({ kind: 'db_insert', title: `Save to ${tName}`, config: { table: tName, columns: cols?.value ?? '' }, anchors, at: base + m.index });
    } else if (/^\s*UPDATE/i.test(q)) {
      const set = sub(/SET\s+`?(\w+)`?/i);
      if (set) anchors.setCol = set.anchor;
      acts.push({ kind: 'db_update', title: `Update ${tName}`, config: { table: tName, setCol: set?.value ?? '', setVal: '', whereCol: where?.value ?? '' }, anchors, at: base + m.index });
    }
  }

  const money = /(?:addCurrency|removeCurrency|addMoney|removeMoney|AddMoney|RemoveMoney)\s*\(([^)]*)\)/g;
  while ((m = money.exec(text))) {
    const remove = /remove/i.test(m[0]);
    const arg=m[1].split(',').at(-1)?.trim() ?? '';
    const amount = /^\d+(?:\.\d+)?$/.test(arg) ? arg : '';
    const amountReference=/^[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)+$/.test(arg) ? arg : undefined;
    const anchors: Record<string, SourceAnchor> = {};
    if (amount) anchors.amount = anchorOf(m[0], amount, base + m.index);
    acts.push({ kind: 'fw_money', title: remove ? 'Take Money' : 'Give Money', config: { mode: remove ? 'remove' : 'add', currency: 'cash', amount }, anchors, amountReference, at: base + m.index });
  }

  const item = /(?:addItem|subItem|removeItem|AddItem|RemoveItem)\s*\([^)]*?(['"])([\w-]+)\1/g;
  while ((m = item.exec(text))) {
    const remove = /sub|remove/i.test(m[0]);
    acts.push({ kind: 'fw_item', title: `${remove ? 'Take' : 'Give'} ${m[2]}`, config: { mode: remove ? 'remove' : 'add', item: m[2], count: '1' }, anchors: { item: anchorOf(m[0], m[2], base + m.index) }, at: base + m.index });
  }

  const nuiMsg = /SendNUIMessage\s*\(/g;
  while ((m = nuiMsg.exec(text))) {
    const seg = text.slice(m.index, m.index + 240);
    const field = /(?:type|action)\s*=\s*([^,\n}]+)/.exec(seg);
    const lit = field ? /^\s*(['"])([\w-]+)\1\s*$/.exec(field[1]) : null;
    const anchors: Record<string, SourceAnchor> = {};
    if (field && lit) anchors.action = anchorOf(field[0], lit[2], base + m.index + field.index);
    // A value worked out while the game runs (e.g. `open and 'open' or 'close'`) has no single fixed name.
    const action = lit ? lit[2] : '';
    acts.push({ kind: 'act_nui', title: lit ? `Interface: ${action}` : 'Update Interface', config: { action, message: '' }, anchors, at: base + m.index });
  }

  const notify = /(?:TriggerClientEvent|TriggerEvent)\s*\(\s*['"]([^'"]*(?:notify|chat:addMessage|Notify|tip|Tip)[^'"]*)['"]/g;
  while ((m = notify.exec(text))) {
    const seg = text.slice(m.index, m.index + 300);
    const anchors: Record<string, SourceAnchor> = {};
    let message = '';
    // chat:addMessage puts the text last in `args = { author, text }`; elsewhere it is the first long string.
    const args = /args\s*=\s*\{([^}]*)\}/.exec(seg);
    if (args) {
      const parts = args[1].split(',').map((p) => p.trim());
      const last = parts[parts.length - 1] ?? '';
      const lit = /^(['"])([^'"\n]*)\1$/.exec(last);
      if (lit) {
        message = lit[2];
        const at = seg.indexOf(last, args.index);
        anchors.message = anchorOf(last, lit[2], base + m.index + at);
      }
    } else {
      const msgRe = /(['"])([^'"\n]{6,160})\1\s*(?=\)|,\s*\w|}|:format)/g;
      let mm: RegExpExecArray | null;
      while ((mm = msgRe.exec(seg))) {
        if (mm.index > m[0].length) {
          message = mm[2];
          anchors.message = anchorOf(mm[0], mm[2], base + m.index + mm.index);
          break;
        }
      }
    }
    acts.push({ kind: 'act_notify', title: 'Notify Player', config: { title: m[1], message }, anchors, at: base + m.index });
  }

  const blip = /(?:BlipAddForCoords|0x554D9D53F696D002|AddBlipForCoord)/g;
  while ((m = blip.exec(text))) {
    acts.push({ kind: 'act_blip', title: 'Add Map Blip', config: { label: '', sprite: '', coords: '' }, anchors: {}, at: base + m.index });
  }

  const toServer = /TriggerServerEvent\s*\(\s*['"]([^'"]+)['"]/g;
  while ((m = toServer.exec(text))) {
    acts.push({ kind: 'act_notify', title: 'Send to Server', config: { sendEvent: m[1] }, anchors: { sendEvent: anchorOf(m[0], m[1], base + m.index) }, at: base + m.index, emits: m[1] });
  }

  void src;
  return acts.sort((a, b) => a.at - b.at);
}

/** Local functions defined in the file, so handlers that call them can show what they do. */
function localFunctions(src: string): Map<string, { start: number; text: string }> {
  const map = new Map<string, { start: number; text: string }>();
  const re = /(?:local\s+function\s+([A-Za-z_]\w*)\s*\(|(?:^|\n)\s*function\s+([A-Za-z_]\w*)\s*\(|local\s+([A-Za-z_]\w*)\s*=\s*function\s*\()/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(src))) {
    const name = m[1] ?? m[2] ?? m[3];
    const fnAt = src.indexOf('function', m.index);
    const body = functionBody(src, fnAt);
    if (name && body.text) map.set(name, body);
  }
  return map;
}

/** The code that runs when a hold prompt is completed: the `then ... end` block after the check. */
function promptActionBlock(src: string): { start: number; text: string } {
  const check = /(?:HasHoldModeCompleted|HasStandardModeCompleted|0xC92AC953F0A982AE|0xE0F65F0640EF0617)[^\n]*\bthen\b/.exec(src);
  if (!check) return { start: -1, text: '' };
  const start = check.index + check[0].length;
  const rest = src.slice(start);
  const end = /\n\s*(?:end|else|elseif)\b/.exec(rest);
  return { start, text: rest.slice(0, end ? end.index : 300) };
}

const TRIGGER_TITLES: Partial<Record<FlowNodeKind, string>> = {
  trigger_command: 'Chat command',
  trigger_prompt: 'Hold prompt',
  trigger_nui: 'Button clicked',
  trigger_netevent: 'Message received',
};

/** Builds Logic steps + wires from one Lua file. Positions are laid out one row per handler. */
export function parseFlowFromLua(
  src: string,
  filePath: string,
  fileName: string,
  rowStart = 0
): { nodes: SourcedFlowNode[]; edges: FlowEdge[]; rows: number; emits: Array<{ nodeId: string; event: string }> } {
  const side = sideFromPath(filePath, src);
  const digest=revision(src);
  const nodes: SourcedFlowNode[] = [];
  const edges: FlowEdge[] = [];
  const emits: Array<{ nodeId: string; event: string }> = [];
  const fns = localFunctions(src);
  let row = rowStart;

  for (const t of scanTriggers(src, side)) {
    const y = 60 + row * 150;
    const head = createFlowNode(t.kind, 60, y) as SourcedFlowNode;
    head.side = t.side;
    head.title = TRIGGER_TITLES[t.kind] ?? t.title;
    const ln = lineAt(src, t.offset);
    head.subtitle = `${fileName} · line ${ln}`;
    head.config = { ...head.config, ...t.config };
    head.source = { filePath, fileName, line: ln, anchors: t.anchors, revision:digest, baseline:{...head.config} };
    nodes.push(head);

    let prev = head;
    let x = 60;
    // A prompt does its work where the script checks the key was held, usually `if <completed> then ... end`.
    const body = t.kind === 'trigger_prompt' ? promptActionBlock(src) : t.body;
    for (const a of scanActions(src, body, fns).slice(0, 6)) {
      x += 270;
      const n = createFlowNode(a.kind, x, y) as SourcedFlowNode;
      n.side = t.side;
      n.title = a.title;
      n.config = { ...n.config, ...a.config };
      if (a.emits) delete n.config.title;
      const aln = lineAt(src, a.at);
      n.subtitle = a.via ? `via ${a.via}() · line ${aln}` : `${fileName} · line ${aln}`;
      n.source = { filePath, fileName, line: aln, anchors: a.anchors, amountReference:a.amountReference, revision:digest, baseline:{...n.config} };
      nodes.push(n);
      edges.push({ id: nextNodeId('e'), from: prev.id, to: n.id });
      if (a.emits) emits.push({ nodeId: n.id, event: a.emits });
      prev = n;
    }
    row++;
  }
  return { nodes, edges, rows: row - rowStart, emits };
}

/** Parses all Lua files of a resource and links client `TriggerServerEvent` steps to server handlers. */
export function buildFlowFromResource(files: Array<{ path: string; name: string; content: string }>): {
  nodes: SourcedFlowNode[];
  edges: FlowEdge[];
} {
  const nodes: SourcedFlowNode[] = [];
  const edges: FlowEdge[] = [];
  const emits: Array<{ nodeId: string; event: string }> = [];
  let row = 0;
  for (const f of files) {
    const res = parseFlowFromLua(f.content, f.path, f.name, row);
    nodes.push(...res.nodes);
    edges.push(...res.edges);
    emits.push(...res.emits);
    row += res.rows;
  }
  // Follow a plain settings reference only when exactly one global assignment supplies its value.
  const links=nodes.filter(n=>n.source?.amountReference);
  if(links.length){
    const indexed=files.map(f=>({f, fields:indexLiterals(f.content).fields}));
    for(const node of links){
      const s=node.source!;
      const ref=s.amountReference!;
      const matches=indexed.filter(row=>row.fields.has(ref));
      if(matches.length!==1) continue;
      const {f,fields}=matches[0];
      const span=fields.get(ref);
      if(!span || !/^\d+(?:\.\d+)?$/.test(span.raw)) continue;
      s.anchors!.amount={...span,value:span.raw,filePath:f.path,reference:ref,revision:revision(f.content),line:lineAt(f.content,span.offset)};
      node.config.amount=span.raw;
      s.baseline!.amount=span.raw;
    }
  }
  for (const e of emits) {
    const target = nodes.find((n) => n.kind === 'trigger_netevent' && n.config.eventName === e.event && n.id !== e.nodeId);
    if (target) edges.push({ id: nextNodeId('e'), from: e.nodeId, to: target.id });
  }
  return { nodes, edges };
}

// ---------- Writing visual edits back into the original files ----------

const NAME_KEYS = new Set(['command', 'callbackName', 'eventName', 'action', 'item', 'table', 'whereCol', 'setCol', 'title', 'sendEvent']);
const NUMBER_KEYS = new Set(['distance', 'amount', 'limit']);

/** The new value made safe for where it goes in Lua, or null when it cannot be written safely. */
function safeValue(key: string, value: string): string | null {
  const v = String(value ?? '').trim();
  if (!v) return null;
  if (NAME_KEYS.has(key)) return /^[A-Za-z0-9_:.-]+$/.test(v) ? v : null;
  if (NUMBER_KEYS.has(key)) return /^-?\d+(\.\d+)?$/.test(v) ? v : null;
  if (key === 'controlHash') return /^0x[0-9A-Fa-f]{1,16}$/.test(v) ? v : null;
  if (key === 'coords') {
    const parts = v.split(',').map((p) => p.trim());
    return parts.length === 3 && parts.every((p) => /^-?\d+(\.\d+)?$/.test(p)) ? parts.join(', ') : null;
  }
  if (key === 'columns') return /^[A-Za-z0-9_,\s`]+$/.test(v) ? v : null;
  // Free text inside a quoted Lua string: no quotes, backslashes or line breaks that could end it.
  return v.replace(/[\\'"\r\n]/g, '').slice(0, 200) || null;
}

/** A shifted anchor is safe only when there is exactly one match. */
function locate(content: string, raw: string, near: number): number {
  if (!raw) return -1;
  if (content.startsWith(raw,near)) return near;
  const index=content.indexOf(raw);
  return index>=0 && content.indexOf(raw,index+1)<0 ? index : -1;
}

export function canEditStep(n: SourcedFlowNode,key:string){
  return !n.source || !!n.source.anchors?.[key];
}

export interface LogicPatchResult {
  files: Map<string, string>;
  changed: number;
  skipped: string[];
}

/**
 * Applies every changed setting of every source-backed step to its original file. `read` returns
 * the current file text. Renaming a server event also renames the client steps that send it.
 */
export async function patchLogicSources(
  nodes: SourcedFlowNode[],
  read: (path: string) => Promise<string>
): Promise<LogicPatchResult> {
  const files = new Map<string, string>();
  const skipped: string[] = [];
  let changed = 0;

  // Keep senders in step with a renamed handler.
  for (const n of nodes) {
    const a = n.source?.anchors?.eventName;
    if (n.kind === 'trigger_netevent' && a && n.config.eventName !== a.value) {
      for (const s of nodes) {
        const sa = s.source?.anchors?.sendEvent;
        if (sa && sa.value === a.value && s.config.sendEvent === a.value) s.config.sendEvent = n.config.eventName;
      }
    }
  }

  const pending = new Map<string,SourceChange[]>();
  const updates:Array<()=>void>=[];
  for (const n of nodes) {
    const src = n.source;
    if (!src) continue;
    if(src.baseline){
      for(const [key,v] of Object.entries(n.config)){
        if(String(v)!==String(src.baseline[key]) && !src.anchors?.[key]) skipped.push(`${n.title}: ${key} (view only)`);
      }
    }
    if (!src.anchors) continue;
    for (const [key, anchor] of Object.entries(src.anchors)) {
      const next = n.config[key];
      if (next === undefined || next === anchor.value) continue;
      const safe = safeValue(key, next);
      if (safe === null) {
        skipped.push(`${n.title}: ${key}`);
        continue;
      }
      const path=anchor.filePath??src.filePath;
      if(!files.has(path))files.set(path,await read(path));
      const content=files.get(path)!;
      const at=locate(content,anchor.raw,anchor.offset);
      const expected=anchor.revision??src.revision;
      if(at<0 || (expected && revision(content)!==expected) || (anchor.filePath && src.revision && revision(await read(src.filePath))!==src.revision)){
        skipped.push(`${n.title}: ${key} (code changed on disk)`);
        continue;
      }
      const rel=anchor.raw.lastIndexOf(anchor.value);
      if (rel<0 || !anchor.value || (key==='amount' && Number(safe)<0)) {
        skipped.push(`${n.title}: ${key}`);
        continue;
      }
      const list=pending.get(path)??[];
      list.push({field:{offset:at+rel,raw:anchor.value,value:anchor.value},next:safe});
      pending.set(path,list);
      updates.push(()=>{
        const raw=anchor.raw.slice(0,rel)+safe+anchor.raw.slice(rel+anchor.value.length);
        Object.assign(anchor,{raw,value:safe,offset:at});
        n.config[key]=safe;
        if(src.baseline)src.baseline[key]=safe;
      });
      changed++;
    }
  }
  for(const [path,edits] of pending) files.set(path,applyLiterals(files.get(path)!,edits));
  if(!skipped.length){
    updates.forEach(fn=>fn());
    for(const n of nodes){
      const src=n.source;
      if(!src)continue;
      if(files.has(src.filePath))src.revision=revision(files.get(src.filePath)!);
      for (const [key,anchor] of Object.entries(src.anchors??{})){
        const path=anchor.filePath??src.filePath;
        const edits=pending.get(path);
        if(!edits)continue;
        const delta=edits.filter((e,i)=>e.field.offset<anchor.offset && edits.findIndex(c=>c.field.offset===e.field.offset)===i)
          .reduce((n,e)=>n+e.next.length-e.field.raw.length,0);
        anchor.offset+=delta;
        if(anchor.filePath){
          anchor.revision=revision(files.get(path)!);
          const value=edits.find(e=>e.field.offset===anchor.offset-delta);
          if(value) {
            anchor.value=anchor.raw=n.config[key]=value.next;
            if(src.baseline)src.baseline[key]=anchor.value;
          }
        }
      }
    }
  }
  return { files, changed, skipped };
}

// ---------- Database ----------

function mapSqlType(raw: string): SqlColumn['type'] {
  const t = raw.toUpperCase();
  if (/BOOL|TINYINT\s*\(\s*1\s*\)/.test(t)) return 'BOOLEAN';
  if (/INT/.test(t)) return 'INT';
  if (/DECIMAL|FLOAT|DOUBLE|NUMERIC/.test(t)) return 'DECIMAL(10,2)';
  if (/JSON/.test(t)) return 'JSON';
  if (/TIME|DATE/.test(t)) return 'TIMESTAMP';
  if (/TEXT|LONGTEXT/.test(t)) return 'TEXT';
  const len = Number(t.match(/\((\d+)\)/)?.[1] ?? 0);
  if (/CHAR/.test(t)) return len > 64 ? 'VARCHAR(128)' : 'VARCHAR(64)';
  return 'TEXT';
}

/** Reads `CREATE TABLE` statements from .sql files or Lua strings into Database tables. */
export function parseSqlTables(src: string): SqlTableDef[] {
  const out: SqlTableDef[] = [];
  // The table ends at the `)` before its options. A column's own `DECIMAL(10,2) DEFAULT 0` is not that `)`.
  const re = /CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?`?(\w+)`?\s*\(([\s\S]*?)\)\s*(?:ENGINE|DEFAULT\s+(?:CHARSET|CHARACTER\s+SET|COLLATE)|;|\]\]|$)/gi;
  let m: RegExpExecArray | null;
  while ((m = re.exec(src))) {
    const name = m[1];
    if (out.some((t) => t.name === name)) continue;
    const body = m[2];
    const pk = body.match(/PRIMARY\s+KEY\s*\(\s*`?(\w+)`?/i)?.[1];
    const cols: SqlColumn[] = [];
    for (const rawLine of body.split(/,(?![^(]*\))/)) {
      const line = rawLine.trim();
      if (!line || /^(PRIMARY|KEY|UNIQUE|INDEX|CONSTRAINT|FOREIGN)\b/i.test(line)) continue;
      const cm = line.match(/^`?(\w+)`?\s+([A-Za-z]+(?:\s*\([^)]*\))?)/);
      if (!cm) continue;
      cols.push({
        id: nextNodeId('c'),
        name: cm[1],
        type: mapSqlType(cm[2]),
        primary: pk === cm[1] || /PRIMARY\s+KEY/i.test(line),
        autoInc: /AUTO_INCREMENT/i.test(line),
        notNull: /NOT\s+NULL/i.test(line),
        defaultVal: line.match(/DEFAULT\s+('?[^'\s,]*'?)/i)?.[1]?.replace(/'/g, ''),
      });
    }
    if (cols.length) out.push({ id: nextNodeId('t'), name, description: 'From your SQL', columns: cols, fromSource: true });
  }
  return out;
}
