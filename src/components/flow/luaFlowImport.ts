/**
 * Reads a resource's real Lua and SQL files and turns them into Logic steps and Database tables,
 * so the visual Logic / Database parts show what the script actually does (not a demo template).
 * Every step remembers the file and line it came from so it can be opened in code.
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

export interface FlowSource {
  filePath: string;
  fileName: string;
  line: number;
}

export type SourcedFlowNode = FlowNode & { source?: FlowSource };

function lineAt(src: string, offset: number): number {
  let n = 1;
  for (let i = 0; i < offset && i < src.length; i++) if (src.charCodeAt(i) === 10) n++;
  return n;
}

function sideFromPath(filePath: string, src: string): 'client' | 'server' {
  const p = filePath.replace(/\\/g, '/').toLowerCase();
  if (/(^|\/)server(\/|_|\.)/.test(p) || p.includes('/sv_') || p.endsWith('server.lua')) return 'server';
  if (/(^|\/)client(\/|_|\.)/.test(p) || p.includes('/cl_') || p.endsWith('client.lua')) return 'client';
  return /MySQL\.|exports\.oxmysql|RegisterServerEvent|GetPlayerName\(/.test(src) ? 'server' : 'client';
}

/** Finds the body of the function that starts at `from` (first `function(` after it) up to its matching `end`. */
function functionBody(src: string, from: number): string {
  const start = src.indexOf('function', from);
  if (start === -1 || start - from > 160) return '';
  const re = /\b(function|if|for|while|do|repeat|end|until)\b/g;
  re.lastIndex = start;
  let depth = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(src)) !== null) {
    const w = m[1];
    if (w === 'function' || w === 'if' || w === 'for' || w === 'while' || w === 'repeat') {
      // `for ... do` / `while ... do` open one block, so skip the paired `do`.
      depth++;
    } else if (w === 'do') {
      const before = src.slice(Math.max(0, m.index - 200), m.index);
      if (!/\b(for|while)\b[^\n]*$/.test(before)) depth++;
    } else if (w === 'end' || w === 'until') {
      depth--;
      if (depth === 0) return src.slice(start, m.index + w.length);
    }
  }
  return src.slice(start);
}

interface Found {
  kind: FlowNodeKind;
  side: 'client' | 'server';
  title: string;
  config: Record<string, string>;
  offset: number;
  body: string;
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
      offset: m.index,
      body: functionBody(src, m.index),
    });
  }

  const ev = /(?:RegisterNetEvent|RegisterServerEvent|AddEventHandler)\s*\(\s*['"]([^'"]+)['"]/g;
  while ((m = ev.exec(src))) {
    const name = m[1];
    if (/^(onResourceStop|onResourceStart|onClientResourceStart|onClientResourceStop|playerDropped)$/.test(name)) continue;
    const body = functionBody(src, m.index);
    if (!body) continue; // a bare RegisterNetEvent('x') without a handler
    out.push({
      kind: 'trigger_netevent',
      side,
      title: `Event: ${name}`,
      config: { eventName: name },
      offset: m.index,
      body,
    });
  }

  const prompt = /(?:UiPromptRegisterBegin|PromptRegisterBegin|0x04F97DE45A519419)/g;
  if ((m = prompt.exec(src))) {
    const coords = src.match(/vector3\s*\(\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*,\s*(-?[\d.]+)\s*\)/);
    const label = src.match(/(?:VarString|CreateVarString)\s*\([^,]+,\s*['"]LITERAL_STRING['"]\s*,\s*['"]([^'"]+)['"]/);
    out.push({
      kind: 'trigger_prompt',
      side: 'client',
      title: label ? `Prompt: ${label[1]}` : 'Hold Prompt',
      config: {
        label: label?.[1] ?? 'Interact',
        controlHash: src.match(/0x[0-9A-Fa-f]{8}\b(?=[^\n]*--\s*INPUT_)/)?.[0] ?? '0x760A9C6F',
        coords: coords ? `${coords[1]}, ${coords[2]}, ${coords[3]}` : '',
        distance: src.match(/dist\s*<\s*([\d.]+)/)?.[1] ?? '2.5',
        serverEvent: '',
      },
      offset: m.index,
      body: '',
    });
  }
  return out.sort((a, b) => a.offset - b.offset);
}

/** Steps a handler performs, in the order they appear in its body. */
function scanActions(body: string, side: 'client' | 'server'): Array<{ kind: FlowNodeKind; title: string; config: Record<string, string>; at: number }> {
  const acts: Array<{ kind: FlowNodeKind; title: string; config: Record<string, string>; at: number }> = [];
  let m: RegExpExecArray | null;

  const sqlCall = /(?:MySQL\.[\w.]+|exports\.oxmysql:\w+|exports\[['"]oxmysql['"]\]:\w+|FeatherCore\.DB\.\w+)\s*\(\s*['"`]([^'"`]+)['"`]/g;
  while ((m = sqlCall.exec(body))) {
    const q = m[1].trim();
    const table = q.match(/\b(?:FROM|INTO|UPDATE)\s+`?(\w+)`?/i)?.[1] ?? 'table';
    if (/^\s*SELECT/i.test(q)) {
      acts.push({ kind: 'db_select', title: `Load ${table}`, config: { table, whereCol: q.match(/WHERE\s+`?(\w+)`?/i)?.[1] ?? '', limit: q.match(/LIMIT\s+(\d+)/i)?.[1] ?? '' }, at: m.index });
    } else if (/^\s*INSERT/i.test(q)) {
      acts.push({ kind: 'db_insert', title: `Save to ${table}`, config: { table, columns: q.match(/\(([^)]+)\)/)?.[1]?.replace(/`/g, '') ?? '' }, at: m.index });
    } else if (/^\s*UPDATE/i.test(q)) {
      acts.push({ kind: 'db_update', title: `Update ${table}`, config: { table, setCol: q.match(/SET\s+`?(\w+)`?/i)?.[1] ?? '', setVal: '', whereCol: q.match(/WHERE\s+`?(\w+)`?/i)?.[1] ?? '' }, at: m.index });
    }
  }

  const money = /(?:addCurrency|removeCurrency|addMoney|removeMoney|AddMoney|RemoveMoney)\s*\(/g;
  while ((m = money.exec(body))) {
    const remove = /remove/i.test(m[0]);
    acts.push({ kind: 'fw_money', title: remove ? 'Take Money' : 'Give Money', config: { mode: remove ? 'remove' : 'add', currency: 'cash', amount: '' }, at: m.index });
  }

  const item = /(?:addItem|subItem|removeItem|AddItem|RemoveItem)\s*\([^)]*?['"]([\w-]+)['"]/g;
  while ((m = item.exec(body))) {
    const remove = /sub|remove/i.test(m[0]);
    acts.push({ kind: 'fw_item', title: `${remove ? 'Take' : 'Give'} ${m[1]}`, config: { mode: remove ? 'remove' : 'add', item: m[1], count: '1' }, at: m.index });
  }

  const nuiMsg = /SendNUIMessage\s*\(/g;
  while ((m = nuiMsg.exec(body))) {
    const action = body.slice(m.index, m.index + 200).match(/(?:type|action)\s*=\s*['"]?([\w-]+)['"]?/)?.[1] ?? 'open';
    acts.push({ kind: 'act_nui', title: `Interface: ${action}`, config: { action, message: '' }, at: m.index });
  }

  const notify = /(?:TriggerClientEvent|TriggerEvent)\s*\(\s*['"]([^'"]*(?:notify|chat:addMessage|Notify|tip)[^'"]*)['"]/g;
  while ((m = notify.exec(body))) {
    const msg = body.slice(m.index, m.index + 260).match(/['"]([^'"]{6,120})['"]\s*(?:\)|,|}|:format)/g);
    const text = msg?.[1]?.replace(/^['"]|['"].*$/g, '') ?? '';
    acts.push({ kind: 'act_notify', title: 'Notify Player', config: { title: m[1], message: text }, at: m.index });
  }

  const blip = /(?:BlipAddForCoords|0x554D9D53F696D002|AddBlipForCoord)/g;
  while ((m = blip.exec(body))) {
    acts.push({ kind: 'act_blip', title: 'Add Map Blip', config: { label: '', sprite: '', coords: '' }, at: m.index });
  }

  const toServer = /TriggerServerEvent\s*\(\s*['"]([^'"]+)['"]/g;
  while ((m = toServer.exec(body))) {
    acts.push({ kind: 'trigger_netevent', title: `Send ${m[1]}`, config: { eventName: m[1], __emits: '1' }, at: m.index });
  }

  void side;
  return acts.sort((a, b) => a.at - b.at);
}

/** Builds Logic steps + wires from one Lua file. Positions are laid out one row per handler. */
export function parseFlowFromLua(
  src: string,
  filePath: string,
  fileName: string,
  rowStart = 0
): { nodes: SourcedFlowNode[]; edges: FlowEdge[]; rows: number; emits: Array<{ nodeId: string; event: string }> } {
  const side = sideFromPath(filePath, src);
  const nodes: SourcedFlowNode[] = [];
  const edges: FlowEdge[] = [];
  const emits: Array<{ nodeId: string; event: string }> = [];
  const triggers = scanTriggers(src, side);
  let row = rowStart;

  for (const t of triggers) {
    const y = 60 + row * 150;
    const head = createFlowNode(t.kind, 60, y) as SourcedFlowNode;
    head.side = t.side;
    head.title = t.title;
    head.subtitle = `${fileName} · line ${lineAt(src, t.offset)}`;
    head.config = { ...head.config, ...t.config };
    head.source = { filePath, fileName, line: lineAt(src, t.offset) };
    nodes.push(head);

    let prev = head;
    let x = 60;
    const bodyStart = src.indexOf(t.body);
    for (const a of scanActions(t.body, t.side).slice(0, 6)) {
      x += 270;
      if (a.kind === 'trigger_netevent' && a.config.__emits) {
        // Sending an event is shown as a step, then connected to whichever handler receives it.
        const send = createFlowNode('act_notify', x, y) as SourcedFlowNode;
        send.title = a.title;
        send.subtitle = 'Sends to the server';
        send.config = { title: a.config.eventName, message: '' };
        send.side = t.side;
        send.source = { filePath, fileName, line: lineAt(src, (bodyStart >= 0 ? bodyStart : 0) + a.at) };
        nodes.push(send);
        edges.push({ id: nextNodeId('e'), from: prev.id, to: send.id });
        emits.push({ nodeId: send.id, event: a.config.eventName });
        prev = send;
        continue;
      }
      const n = createFlowNode(a.kind, x, y) as SourcedFlowNode;
      n.side = t.side;
      n.title = a.title;
      n.config = { ...n.config, ...a.config };
      const ln = lineAt(src, (bodyStart >= 0 ? bodyStart : 0) + a.at);
      n.subtitle = `${fileName} · line ${ln}`;
      n.source = { filePath, fileName, line: ln };
      nodes.push(n);
      edges.push({ id: nextNodeId('e'), from: prev.id, to: n.id });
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
  for (const e of emits) {
    const target = nodes.find((n) => n.kind === 'trigger_netevent' && n.config.eventName === e.event && n.id !== e.nodeId);
    if (target) edges.push({ id: nextNodeId('e'), from: e.nodeId, to: target.id });
  }
  return { nodes, edges };
}

const SQL_TYPES: SqlColumn['type'][] = ['INT', 'VARCHAR(64)', 'VARCHAR(128)', 'DECIMAL(10,2)', 'BOOLEAN', 'TEXT', 'JSON', 'TIMESTAMP'];

function mapSqlType(raw: string): SqlColumn['type'] {
  const t = raw.toUpperCase();
  if (/INT/.test(t)) return 'INT';
  if (/DECIMAL|FLOAT|DOUBLE|NUMERIC/.test(t)) return 'DECIMAL(10,2)';
  if (/BOOL|TINYINT\(1\)/.test(t)) return 'BOOLEAN';
  if (/JSON/.test(t)) return 'JSON';
  if (/TIME|DATE/.test(t)) return 'TIMESTAMP';
  if (/TEXT|LONGTEXT/.test(t)) return 'TEXT';
  const len = Number(t.match(/\((\d+)\)/)?.[1] ?? 0);
  if (/CHAR/.test(t)) return len > 64 ? 'VARCHAR(128)' : 'VARCHAR(64)';
  return SQL_TYPES[5];
}

/** Reads `CREATE TABLE` statements from .sql files or Lua strings into Database tables. */
export function parseSqlTables(src: string): SqlTableDef[] {
  const out: SqlTableDef[] = [];
  const re = /CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?`?(\w+)`?\s*\(([\s\S]*?)\)\s*(?:ENGINE|DEFAULT|;|\]\]|$)/gi;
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
    if (cols.length) out.push({ id: nextNodeId('t'), name, description: 'From your SQL', columns: cols });
  }
  return out;
}
