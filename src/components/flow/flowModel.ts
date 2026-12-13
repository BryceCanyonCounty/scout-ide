import { drivers, sqlCall, type DbDriver } from '@/core/studio/drivers'
import {installSql} from '@/core/studio/database'
import type { Framework } from './frameworks';
import { planGraph, triggerBindings, type Chain } from './graph';
import { approvalEvent, accountStart, checkEligibility, accountFinish } from './flowAccounts'
import { reactive, ref } from 'vue';
import { blipSpriteName, escapeLuaString } from '@/components/map/mapStudioModel';

/** Text typed into a step, made safe to sit inside a quoted Lua string. */
const lstr = (v: unknown, fallback = ''): string => escapeLuaString(String(v ?? '').trim() || fallback);
/** A table, column, command or sprite name: letters, digits and underscores only. */
const ident = (v: unknown, fallback: string): string => String(v ?? '').trim().replace(/[^A-Za-z0-9_]/g, '') || fallback;
/** An event or callback name: also allows `:`, `-` and `.`. */
const eventName = (v: unknown, fallback: string): string => String(v ?? '').trim().replace(/[^A-Za-z0-9_:.-]/g, '') || fallback;
/** "x, y, z" coordinates: numbers only, exactly three of them. */
const coords3 = (v: unknown, fallback: string): string => {
  const parts = String(v ?? '').split(',').map((p) => Number(p.trim()));
  return parts.length === 3 && parts.every((n) => Number.isFinite(n)) ? parts.join(', ') : fallback;
};
/** A number typed into a step, or the fallback when it is not one. */
const num = (v: unknown, fallback: number): number => {
  const n = Number(v);
  return Number.isFinite(n) ? n : fallback;
};
/** A feather-jobs job key: lowercase letter first, then lowercase letters, digits and underscores, at most 48. */
const featherJobKey = (v: unknown): string => {
  const k = String(v ?? '').trim().toLowerCase().replace(/[^a-z0-9_]/g, '_').replace(/^[^a-z]+/, '').slice(0, 48);
  return k;
};
/** A control hash such as 0x760A9C6F. */
const hexHash = (v: unknown, fallback: string): string => (/^0x[0-9A-Fa-f]{1,16}$/.test(String(v ?? '').trim()) ? String(v).trim() : fallback);

export type RedmFrameworkTarget = Framework;
export type RedmDbDriver = DbDriver;

export type FlowNodeCategory = 'trigger' | 'framework' | 'database' | 'action';
export type FlowNodeKind =
  | 'trigger_nui'
  | 'trigger_prompt'
  | 'trigger_command'
  | 'trigger_local'
  | 'trigger_netevent'
  | 'if_rows'
  | 'repeat_action'
  | 'fw_session'
  | 'fw_money'
  | 'fw_item'
  | 'db_select'
  | 'db_insert'
  | 'db_update'
  | 'act_nui'
  | 'act_event'
  | 'act_notify'
  | 'act_blip';

export interface FlowNode {
  id: string;
  category: FlowNodeCategory;
  kind: FlowNodeKind;
  side: 'client' | 'server';
  title: string;
  subtitle: string;
  x: number;
  y: number;
  config: Record<string, string>;
}

export interface FlowEdge {
  branch?:'rows'|'empty';
  id: string;
  from: string;
  to: string;
}

export interface SqlColumn {
  id: string;
  name: string;
  type: 'INT' | 'VARCHAR(64)' | 'VARCHAR(128)' | 'DECIMAL(10,2)' | 'BOOLEAN' | 'TEXT' | 'JSON' | 'TIMESTAMP';
  primary?: boolean;
  autoInc?: boolean;
  notNull?: boolean;
  defaultVal?: string;
  index?: 'normal'|'unique'|'';
  references?: {table:string;column:string};
}

export interface SqlTableDef {
  id: string;
  name: string;
  description: string;
  columns: SqlColumn[];
  /** Read from the resource's own .sql/.lua, so it already exists there and is not generated again. */
  fromSource?: boolean;
}

export interface FlowTemplate {
  id: string;
  label: string;
  desc: string;
  build: () => { nodes: FlowNode[]; edges: FlowEdge[] };
}

let nodeSeq = 100;
export function nextNodeId(prefix = 'n'): string {
  nodeSeq += 1;
  return `${prefix}_${nodeSeq}_${Math.random().toString(36).slice(2, 5)}`;
}

export interface NodeCatalogEntry {
  kind: FlowNodeKind;
  category: FlowNodeCategory;
  side: 'client' | 'server';
  title: string;
  subtitle: string;
  /** Extra words the step search matches (the RedM names a scripter might type). Never shown. */
  keywords?: string;
  defaultConfig: Record<string, string>;
}

export const FLOW_NODE_CATALOG: NodeCatalogEntry[] = [
  {
    kind: 'trigger_nui',
    category: 'trigger',
    side: 'client',
    title: 'Interface Button',
    subtitle: 'When a button in your interface is clicked',
    keywords: 'nui callback RegisterNUICallback ui menu click',
    defaultConfig: { callbackName: 'selectItem', serverEvent: 'scout:flow:selectItem' },
  },
  {
    kind: 'trigger_prompt',
    category: 'trigger',
    side: 'client',
    title: 'Hold Prompt',
    subtitle: 'When a player holds a key at a place',
    keywords: 'prompt key hold interact coords location uiprompt',
    defaultConfig: { label: 'Open Outfitter', holdMs:'1000', controlHash: '0x760A9C6F', coords: '-365.4, 791.2, 116.1', distance: '2.5', serverEvent: 'scout:flow:interact' },
  },
  {
    kind: 'trigger_command',
    category: 'trigger',
    side: 'client',
    title: 'Chat Command',
    subtitle: 'When a player types a /command',
    keywords: 'command RegisterCommand chat slash',
    defaultConfig: { command: 'outfitter', serverEvent: 'scout:flow:command' },
  },
  {
    kind:'trigger_local',category:'trigger',side:'client',title:'Location or local event',
    subtitle:'When a zone or prompt triggers a client action',keywords:'zone enter exit place local prompt',
    defaultConfig:{localEvent:'market:enter',serverEvent:'market:visit'}
  },
  {
    kind: 'trigger_netevent',
    category: 'trigger',
    side: 'server',
    title: 'Event from a Client Script',
    subtitle: 'When the server receives an event you name',
    keywords: 'netevent RegisterNetEvent TriggerServerEvent server event',
    defaultConfig: { eventName: 'scout:flow:action' },
  },
  {
    kind: 'if_rows', category: 'database', side: 'server', title: 'If rows found',
    subtitle: 'First wire for results, second wire for empty', keywords: 'branch condition if else database', defaultConfig: {},
  },
  {
    kind: 'repeat_action', category: 'framework', side: 'server', title: 'Repeat action',
    subtitle: 'Repeat the next client action up to 20 times', keywords: 'loop repeat count', defaultConfig: { count: '2' },
  },
  {
    kind: 'fw_session',
    category: 'framework',
    side: 'server',
    title: 'Get Character',
    subtitle: 'Check the player is logged in and find their character',
    keywords: 'session character charid job player',
    defaultConfig: { requireJob: '' },
  },
  {
    kind: 'fw_money',
    category: 'framework',
    side: 'server',
    title: 'Change Money or Gold',
    subtitle: 'Charge the player or pay them',
    keywords: 'money gold cash currency charge reward pay',
    defaultConfig: { mode: 'remove', currency: 'cash', amount: '25' },
  },
  {
    kind: 'fw_item',
    category: 'framework',
    side: 'server',
    title: 'Give or Take Item',
    subtitle: 'Add an item to the satchel or remove one',
    keywords: 'item inventory satchel give take add remove',
    defaultConfig: { mode: 'add', item: 'saddlebag', count: '1' },
  },
  {
    kind: 'db_select',
    category: 'database',
    side: 'server',
    title: 'Load from Database',
    subtitle: 'Read rows from a table',
    keywords: 'sql select query fetch read oxmysql feathersql',
    defaultConfig: { table: 'scout_outfitter_orders', whereCol: 'char_id', limit: '20' },
  },
  {
    kind: 'db_insert',
    category: 'database',
    side: 'server',
    title: 'Save to Database',
    subtitle: 'Add a new row to a table',
    keywords: 'sql insert save record row oxmysql feathersql',
    defaultConfig: { table: 'scout_outfitter_orders', columns: 'char_id, item_name, price' },
  },
  {
    kind: 'db_update',
    category: 'database',
    side: 'server',
    title: 'Update Database',
    subtitle: 'Change a value in the rows that match',
    keywords: 'sql update set where row oxmysql feathersql',
    defaultConfig: { table: 'scout_outfitter_orders', setCol: 'status', setVal: 'completed', whereCol: 'char_id' },
  },
  {
    kind: 'act_nui',
    category: 'action',
    side: 'client',
    title: 'Update Interface',
    subtitle: 'Send new values to your interface',
    keywords: 'nui SendNUIMessage ui screen open show',
    defaultConfig: { action: 'open', message: 'Purchase complete!' },
  },
  {
    kind:'act_event',category:'action',side:'client',title:'Send a local event',
    subtitle:'Ask another client resource to handle the response',keywords:'client notify event plugin',defaultConfig:{event:'market:bell'}
  },
  {
    kind: 'act_notify',
    category: 'action',
    side: 'client',
    title: 'Notify Player',
    subtitle: 'Show a short message on screen',
    keywords: 'notify notification tip toast message',
    defaultConfig: { title: 'Scout Outfitter', message: 'Item added to your satchel!' },
  },
  {
    kind: 'act_blip',
    category: 'action',
    side: 'client',
    title: 'Add Map Blip',
    subtitle: 'Put a marker on the map. It is removed when the resource stops.',
    keywords: 'blip map marker icon sprite',
    defaultConfig: { label: 'Bounty Target', sprite: 'blip_proc_bounty_poster', coords: '-365.4, 791.2, 116.1' },
  },
];

export function createFlowNode(kind: FlowNodeKind, x = 80, y = 120): FlowNode {
  const def = FLOW_NODE_CATALOG.find((c) => c.kind === kind) ?? FLOW_NODE_CATALOG[0];
  return {
    id: nextNodeId(def.category.slice(0, 2)),
    category: def.category,
    kind: def.kind,
    side: def.side,
    title: def.title,
    subtitle: def.subtitle,
    x,
    y,
    config: { ...def.defaultConfig },
  };
}

export const FLOW_TEMPLATES: FlowTemplate[] = [
  {
    id: 'shop-purchase',
    label: 'Shop Purchase',
    desc: 'Connect a real catalog, checkout, receipt and failure paths in Studio.',
    build: () => {
      const n1 = { ...createFlowNode('trigger_nui', 36, 130), id: 'f_nui' };
      const n2 = { ...createFlowNode('fw_session', 260, 130), id: 'f_sess' };
      const n3 = { ...createFlowNode('fw_money', 484, 54), id: 'f_money' };
      const n4 = { ...createFlowNode('db_insert', 708, 54), id: 'f_sql' };
      const n5 = { ...createFlowNode('fw_item', 932, 54), id: 'f_item' };
      const n6 = { ...createFlowNode('act_notify', 1156, 54), id: 'f_noti' };
      return {
        nodes: [n1, n2, n3, n4, n5, n6],
        edges: [
          { id: 'e1', from: n1.id, to: n2.id },
          { id: 'e2', from: n2.id, to: n3.id },
          { id: 'e3', from: n3.id, to: n4.id },
          { id: 'e4', from: n4.id, to: n5.id },
          { id: 'e5', from: n5.id, to: n6.id },
        ],
      };
    },
  },
  {
    id: 'saloon-stash',
    label: 'Personal Stash',
    desc: 'Holding a key at a place loads the stash from the database and shows it in your interface.',
    build: () => {
      const n1 = { ...createFlowNode('trigger_prompt', 40, 130), id: 's_prompt' };
      const n2 = { ...createFlowNode('fw_session', 270, 130), id: 's_sess' };
      const n3 = {
        ...createFlowNode('db_select', 500, 130),
        id: 's_sql',
        config: { table: 'scout_stashes', whereCol: 'char_id', limit: '50' },
      };
      const n4 = {
        ...createFlowNode('act_nui', 730, 130),
        id: 's_nui',
        config: { action: 'open', message: 'Loaded personal stash!' },
      };
      return {
        nodes: [n1, n2, n3, n4],
        edges: [
          { id: 'se1', from: n1.id, to: n2.id },
          { id: 'se2', from: n2.id, to: n3.id },
          { id: 'se3', from: n3.id, to: n4.id },
        ],
      };
    },
  },
  {
    id: 'bounty-contract',
    label: 'Bounty Board',
    desc: 'Accepting a bounty in your interface saves it, marks the target on the map and tells the player.',
    build: () => {
      const n1 = {
        ...createFlowNode('trigger_nui', 40, 130),
        id: 'b_nui',
        config: { callbackName: 'acceptBounty', serverEvent: 'scout:bounty:accept' },
      };
      const n2 = { ...createFlowNode('fw_session', 268, 130), id: 'b_sess' };
      const n3 = {
        ...createFlowNode('db_insert', 496, 130),
        id: 'b_sql',
        config: { table: 'scout_bounties', columns: 'char_id, bounty_id, status' },
      };
      const n4 = { ...createFlowNode('act_blip', 724, 60), id: 'b_blip' };
      const n5 = {
        ...createFlowNode('act_notify', 724, 210),
        id: 'b_noti',
        config: { title: 'Bounty Board', message: 'Target marked on your map!' },
      };
      return {
        nodes: [n1, n2, n3, n4, n5],
        edges: [
          { id: 'be1', from: n1.id, to: n2.id },
          { id: 'be2', from: n2.id, to: n3.id },
          { id: 'be3', from: n3.id, to: n4.id },
          { id: 'be4', from: n3.id, to: n5.id },
        ],
      };
    },
  },
];

export const DEFAULT_SQL_TABLES: SqlTableDef[] = [
  {
    id: 'tbl_orders',
    name: 'scout_outfitter_orders',
    description: 'Shop purchases and receipts',
    columns: [
      { id: 'c1', name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true },
      { id: 'c2', name: 'char_id', type: 'VARCHAR(64)', notNull: true },
      { id: 'c3', name: 'item_name', type: 'VARCHAR(64)', notNull: true },
      { id: 'c4', name: 'price', type: 'DECIMAL(10,2)', notNull: true, defaultVal: '0.00' },
      { id: 'c5', name: 'created_at', type: 'TIMESTAMP', defaultVal: 'CURRENT_TIMESTAMP' },
    ],
  },
  {
    id: 'tbl_stashes',
    name: 'scout_stashes',
    description: 'Personal stash contents by character',
    columns: [
      { id: 's1', name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true },
      { id: 's2', name: 'char_id', type: 'VARCHAR(64)', notNull: true },
      { id: 's3', name: 'item_name', type: 'VARCHAR(64)', notNull: true },
      { id: 's4', name: 'quantity', type: 'INT', notNull: true, defaultVal: '1' },
    ],
  },
  {
    id: 'tbl_bounties',
    name: 'scout_bounties',
    description: 'Bounties that players have taken or finished',
    columns: [
      { id: 'b1', name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true },
      { id: 'b2', name: 'char_id', type: 'VARCHAR(64)', notNull: true },
      { id: 'b3', name: 'bounty_id', type: 'VARCHAR(64)', notNull: true },
      { id: 'b4', name: 'status', type: 'VARCHAR(64)', notNull: true, defaultVal: "'active'" },
      { id: 'b5', name: 'reward', type: 'DECIMAL(10,2)', defaultVal: '125.00' },
    ],
  },
];

/** Populate an empty project without replacing an existing or imported table. */
export function missingTemplateTables(nodes: FlowNode[], existing: SqlTableDef[]): SqlTableDef[] {
  const used = new Set(nodes.filter(n => n.kind.startsWith('db_')).map(n => n.config.table));
  return DEFAULT_SQL_TABLES
    .filter(t => used.has(t.name) && !existing.some(e => e.name.toLowerCase() === t.name))
    .map(t => ({
      ...t,
      id: existing.some(e => e.id === t.id) ? nextNodeId('tbl') : t.id,
      columns: t.columns.map(c => ({ ...c })),
    }));
}

// ---------- SQL and Lua generators ----------
// Text inside these functions ends up in the user's files. Comments are kept plain; the code itself must not change.

export function compileSqlSchema(tables: SqlTableDef[]): string {
  return installSql(tables)
}

export function compileServerDbLua(tables: SqlTableDef[], driver: RedmDbDriver): string {
  const library=drivers[driver]
  const header = [
    '-- Created by Scout IDE from the Database part ('+library.label+')',
    ...(library.include ? ["-- Make sure '"+library.include+"' is listed first in server_scripts in fxmanifest.lua"] : []),
    ...(driver==='feathersql'?["local FeatherSQL = exports['feather-sql']"]:driver==='feather-mysql'?['local FeatherDB = DB']:[]),
    '', 'local DB = {}', ''
  ].join('\n')
  const queryCall = (method: 'query' | 'insert',sql:string,values:string)=>sqlCall(driver,method,sql,values)

  const blocks = tables.map((tbl) => {
    const pascal = tbl.name
      .split('_')
      .map((s) => s.charAt(0).toUpperCase() + s.slice(1))
      .join('');
    const insertCols = tbl.columns.filter((c) => !c.autoInc && c.type !== 'TIMESTAMP');
    const colNames = insertCols.map((c) => `\`${c.name}\``).join(', ');
    const placeholders = insertCols.map(() => '?').join(', ');
    const paramNames = insertCols.map((c) => c.name).join(', ');
    const filterCol = tbl.columns.find((c) => c.name.includes('char'))?.name ?? tbl.columns[0]?.name ?? 'id';

    return `--- Fetch rows from ${tbl.name} by ${filterCol}
function DB.Get${pascal}(${filterCol})
    return ${queryCall('query', `SELECT * FROM \`${tbl.name}\` WHERE \`${filterCol}\` = ?`, filterCol)}
end

--- Insert a new row into ${tbl.name}. Values are passed as parameters, never pasted into the SQL.
function DB.Insert${pascal}(${paramNames})
    return ${queryCall('insert', `INSERT INTO \`${tbl.name}\` (${colNames}) VALUES (${placeholders})`, paramNames)}
end`;
  });

  return `${header}\n${blocks.join('\n\n')}\n\nreturn DB\n`;
}

export function compileFlowGraph(nodes: FlowNode[], edges: FlowEdge[], framework: RedmFrameworkTarget, driver: RedmDbDriver, resource: string) {
  const { issues, chains, warnings } = planGraph(nodes, edges, framework);
  const fragments = issues.length ? [] : chains.map(chain => compileFlowToLua(chain.nodes, framework, driver, resource, chain));
  const join = (side: 'clientLua' | 'serverLua') => issues.length
    ? issues.map(i => '-- ' + i.message.replace(/[\r\n]/g, ' ')).join('\n')
    : fragments.map(f => 'do\n' + f[side] + '\nend\n').join('\n');
  // Derive dependencies from the nodes themselves. Text in a label or
  // comment that resembles a Lua export never becomes a requirement.
  const dependencies = new Set<string>()
  const policies:string[]=[]
  for (const {nodes:steps} of chains) {
    const policy=approvalEvent(resource,steps)
    if(policy){
      policies.push(policy)
      // Imported server AddEventHandler callbacks are the intended consumer.
      // An imported network listener on the same event is never an approval.
      for(const n of nodes){
        if(!('source' in n)||!triggerBindings(n).some(b=>b.side==='server'&&b.name===policy))continue
        const raw=(n as import('./luaFlowImport').SourcedFlowNode).source?.anchors?.eventName?.raw
        if(!raw?.startsWith('AddEventHandler'))
          issues.push({id:n.id,message:'Use only a local server handler for '+policy+'. Remove its network registration.'})
      }
    }
    if(steps.some(n=>n.kind==='trigger_prompt'))dependencies.add('bcc-utils')
    if(steps.some(n=>n.kind.startsWith('db_')))dependencies.add(drivers[driver].resource)
    const items=steps.some(n=>n.kind==='fw_item')
    if(framework==='vorp'){
      dependencies.add('vorp_core')
      if(items)dependencies.add('vorp_inventory')
    }else if(framework==='rsg'){
      dependencies.add('rsg-core')
      if(items)dependencies.add('rsg-inventory')
    }else if(framework==='feather'){
      dependencies.add('feather-core')
      if(items)dependencies.add('feather-inventory')
      if(steps.some(n=>n.kind==='fw_money'))dependencies.add('feather-economy')
      if(steps.some(n=>n.kind==='fw_session'&&n.config.requireJob))dependencies.add('feather-jobs')
    }
  }
  return { issues, warnings, policies, dependencies:[...dependencies].sort(), clientLua: join('clientLua'), serverLua: join('serverLua') };
}

/** Low-level emitter for one ordered chain. Studio always goes through compileFlowGraph. */
export function compileFlowToLua(
  nodes: FlowNode[],
  framework: RedmFrameworkTarget,
  driver: RedmDbDriver,
  resourceName: string,
  chain?: Chain
): { clientLua: string; serverLua: string } {
  const safeRes = resourceName.replace(/[^a-zA-Z0-9_-]/g, '') || 'scout_flow';
  const trigger = nodes.find((n) => n.category === 'trigger');
  // A "client event" trigger names its event in `eventName`; the other triggers send `serverEvent`.
  const serverEvent = eventName(trigger?.config.serverEvent || trigger?.config.eventName, `${safeRes}:flow:run`);

  // --- Client Lua ---
  const clientLines: string[] = [
    `-- Client logic for ${safeRes}. Created by Scout IDE from the Logic part.`,
    `local activeBlips = {}`,
    ``,
  ];

  if (trigger?.kind === 'trigger_nui') {
    const cb = eventName(trigger.config.callbackName, 'selectItem');
    clientLines.push(
      `RegisterNUICallback('${cb}', function(data, cb)`,
      `    TriggerServerEvent('${serverEvent}', data)`,
      `    cb({ status = 'sent' })`,
      `end)`,
      ``
    );
  } else if (trigger?.kind === 'trigger_prompt') {
    const hash = hexHash(trigger.config.controlHash, '0x760A9C6F');
    const coords = coords3(trigger.config.coords, '-365.4, 791.2, 116.1');
    const dist = num(trigger.config.distance, 2.5);
    const lbl = lstr(trigger.config.label, 'Interact');
    clientLines.push(
      `local PROMPT_COORDS = vector3(${coords})`,
      `local BccUtils = exports['bcc-utils'].initiate()`,
      `local promptGroup = (BccUtils.Prompts or BccUtils.Prompt):SetupPromptGroup()`,
      `local actionPrompt = promptGroup:RegisterPrompt('${lbl}', ${hash}, 1, 1, true, 'customhold', { holdtime = ${Math.min(30000,Math.max(100,Math.round(num(trigger.config.holdMs,1000))))} })`,
      `local stopped, down = false, false`,
      `CreateThread(function()`,
      `    while not stopped do`,
      `        local sleep = 1000`,
      `        local dist = #(GetEntityCoords(PlayerPedId()) - PROMPT_COORDS)`,
      `        local completed = false`,
      `        if dist < ${dist} then`,
      `            sleep = 0`,
      `            promptGroup:ShowGroup('${lbl}')`,
      `            completed = UiPromptHasHoldModeCompleted(actionPrompt.Prompt)`,
      `            if completed and not down then TriggerServerEvent('${serverEvent}', {}) end`,
      `        end`,
      `        down = completed`,
      `        Wait(sleep)`,
      `    end`,
      `end)`,
      `AddEventHandler('onResourceStop', function(res)`,
      `    if res~=GetCurrentResourceName() or stopped then return end`,
      `    stopped=true`,
      `    actionPrompt:DeletePrompt()`,
      `end)`,
      ``
    );
  } else if(trigger?.kind==='trigger_local'){
    clientLines.push(
      `AddEventHandler('${eventName(trigger.config.localEvent,'market:enter')}',function(place)`,
      `    TriggerServerEvent('${serverEvent}',{place=type(place)=='string' and place or nil})`,
      'end)',''
    )
  } else if (trigger?.kind === 'trigger_command') {
    const cmd = ident(trigger.config.command, 'outfitter');
    clientLines.push(
      `RegisterCommand('${cmd}', function()`,
      `    TriggerServerEvent('${serverEvent}', {})`,
      `end, false)`,
      ``
    );
  }

  // Client listener for the result steps (interface, notify, blip)
  const clientActions = nodes.filter((n) => n.category === 'action');
  clientLines.push(`RegisterNetEvent('${serverEvent}:response', function(payload)`);
  clientLines.push(`    payload = payload or {}`);
  const usesStorage=nodes.some(n=>n.kind.startsWith('db_'))
  const policy=approvalEvent(safeRes,nodes)
  if(usesStorage||policy)clientLines.push(
    "    if payload.ok==false then",
    `        print('[${safeRes}] '..(payload.message or 'Request failed'))`,
    `        TriggerEvent('${safeRes}:scout:failed',payload.step,payload.code)`,
    ...(trigger?.kind==='trigger_nui'?["        SendNUIMessage({action='notice',message=payload.message})"]:[]),
    "        return",
    "    end"
  );
  for (const act of clientActions) {
    if (chain) {
      const parent = nodes.find(p => p.id === chain.edges.find(e => e.to === act.id)?.from);
      const times = parent?.kind === 'repeat_action' ? Number(parent.config.count) : 1;
      clientLines.push(`    -- Scout step ${act.id}`, `    if payload.steps and payload.steps['${act.id}'] then`, `    for _ = 1, ${times} do`);
    }
    if (act.kind === 'act_nui') {
      clientLines.push(
        `    SetNuiFocus(true, true)`,
        `    SendNUIMessage({ action = '${lstr(act.config.action, 'open')}', message = payload.message or '${lstr(act.config.message, 'Done')}', rows = payload.rows })`
      );
    }else if(act.kind==='act_event'){
      clientLines.push(`    TriggerEvent('${eventName(act.config.event,'market:bell')}', payload)`)
    } else if (act.kind === 'act_notify') {
      const msg = lstr(act.config.message, 'Done');
      if (framework === 'vorp') {
        clientLines.push(`    TriggerEvent('vorp:TipRight', payload.message or '${msg}', 4000)`);
      } else {
        clientLines.push(`    print('[${lstr(act.config.title, safeRes)}] ' .. (payload.message or '${msg}'))`);
      }
    } else if (act.kind === 'act_blip') {
      const sprite = blipSpriteName(act.config.sprite) || 'blip_proc_bounty_poster';
      const coords = coords3(act.config.coords, '-365.4, 791.2, 116.1');
      const label = lstr(act.config.label);
      clientLines.push(
        `    local blip = BlipAddForCoords(1664425300, ${coords})`,
        `    SetBlipSprite(blip, \`${sprite}\`, true)`,
        // _SET_BLIP_NAME: the text shown beside the blip on the map
        ...(label ? [`    Citizen.InvokeNative(0x9CB1A1623062F402, blip, '${label}')`] : []),
        `    activeBlips[#activeBlips + 1] = blip`
      );
    }
    if (chain) clientLines.push(`    TriggerEvent('${safeRes}:scout:step:${act.id}','${act.id}')`,'    end', '    end');
  }
  clientLines.push(`end)`, ``);
  clientLines.push(
    `AddEventHandler('onResourceStop', function(res)`,
    `    if res ~= GetCurrentResourceName() then return end`,
    `    SetNuiFocus(false, false)`,
    `    for _, b in ipairs(activeBlips) do if DoesBlipExist(b) then RemoveBlip(b) end end`,
    `end)`,
    ``
  );

  // --- Server Lua ---
  const serverLines: string[] = [
    `-- Server logic for ${safeRes}. Created by Scout IDE from the Logic part.`,
    `-- Framework: ${framework.toUpperCase()} | Database library: ${drivers[driver].label}`,
  ];

  if (usesStorage && driver === 'feathersql') {
    serverLines.push(`local FeatherSQL = exports['feather-sql']`);
  } else if (usesStorage && driver==='feather-mysql') {
    serverLines.push('local FeatherDB = DB');
  }
  if (framework === 'vorp') {
    serverLines.push(`local VORPcore = exports.vorp_core:GetCore()`);
  } else if (framework === 'rsg') {
    serverLines.push(`local RSGCore = exports['rsg-core']:GetCoreObject()`);
  }
  const usesItems = nodes.some((n) => n.kind === 'fw_item');
  const usesMoney = nodes.some((n) => n.kind === 'fw_money');
  const takesMoney = nodes.some((n) => n.kind === 'fw_money' && (n.config.mode || 'remove') === 'remove');
  const givesMoney = nodes.some((n) => n.kind === 'fw_money' && n.config.mode === 'add');
  const featherJob = featherJobKey(nodes.find((n) => n.kind === 'fw_session')?.config.requireJob);
  // Reason codes in feather-economy are "<resource>.<why>", at most 64 characters.
  const reasonBase = safeRes.toLowerCase().replace(/[^a-z0-9_-]/g, '').slice(0, 48) || 'scout_flow';
  if (framework === 'feather' && (usesItems || usesMoney || featherJob)) {
    const setup: string[] = [];
    if (usesMoney) {
      setup.push(
        `--   feather-economy, config.lua: Config.Access.trustedReaders['${safeRes}'] = true`
      );
      if (takesMoney) setup.push(`--   feather-economy, config.lua: Config.Access.trustedTransactors['${safeRes}'] = true`);
      if (givesMoney) {
        setup.push(
          `--   feather-economy, config.lua: Config.IssueReasons['${safeRes}'] = { ['${reasonBase}.reward'] = true }`,
          `--   feather-admin, configs/service_policy.lua: Config.servicePolicy['feather-economy']['${safeRes}'] = { ['economy.currency.issue'] = true }`
        );
      }
    }
    if (featherJob) setup.push(`--   feather-jobs, config.lua: Config.Access.trustedReaders['${safeRes}'] = true`);
    if (setup.length) {
      serverLines.push(
        `-- Before this works, let this resource use Feather's services. Add to your server:`,
        ...setup,
        `-- Without these, Feather answers "authorization_denied" and the action is skipped.`,
        ``
      );
    }
    if (usesItems) serverLines.push(`local FeatherInventory = exports['feather-inventory'].initiate()`);
    serverLines.push(
      ``,
      `-- Feather calls answer with a result table ({ ok = true, value = ... }).`,
      `local function succeeded(result)`,
      `    return result == true or (type(result) == 'table' and result.ok == true)`,
      `end`
    );
    if (usesMoney) {
      serverLines.push(
        ``,
        `-- The character's open wallet for 'dollars' or 'gold'.`,
        `local function featherWallet(characterId, currency)`,
        `    local found = exports['feather-economy']:FindAccountsByOwner({ ownerType = 'character', ownerId = characterId })`,
        `    if not succeeded(found) then return nil end`,
        `    for _, account in ipairs(found.value) do`,
        `        if account.accountType == 'wallet' and account.currency == currency and account.status == 'open' then`,
        `            return account.accountId`,
        `        end`,
        `    end`,
        `    return nil`,
        `end`,
        ``,
        `-- A key identifies this transfer attempt. A retry must obtain fresh server approval.`,
        `local function featherKey(characterId, why)`,
        `    return ('%s.%s.%s.%d.%d'):format('${reasonBase}', why, characterId, GetGameTimer(), math.random(1, 999999999))`,
        `end`
      );
    }
  }

  if(policy)serverLines.push('',...accountStart(policy,safeRes,serverEvent))
  else serverLines.push('',`RegisterNetEvent('${serverEvent}', function(data)`,'    local src = source')
  serverLines.push(`    data = type(data) == 'table' and data or {}`);

  // Session / Character extraction
  if (framework === 'feather') {
    serverLines.push(
      `    local session = exports['feather-core']:RequireSession(src)`,
      `    if not session or not session.ok then return end`,
      `    local charId = session.value.characterId`
    );
  } else if (framework === 'vorp') {
    serverLines.push(
      `    local user = VORPcore.getUser(src)`,
      `    if not user then return end`,
      `    local character = user.getUsedCharacter`,
      `    if not character or not character.charIdentifier then return end`,
      `    local charId = tostring(character.charIdentifier)`
    );
  } else if (framework === 'rsg') {
    serverLines.push(
      `    local player = RSGCore.Functions.GetPlayer(src)`,
      `    if not player then return end`,
      `    local charId = player.PlayerData.citizenid`
    );
  } else {
    serverLines.push(`    local charId = GetPlayerIdentifierByType(src, 'license') or tostring(src)`);
  }

  // "Get Character" can also require a job.
  const requiredJob = lstr(nodes.find((n) => n.kind === 'fw_session')?.config.requireJob);
  if (requiredJob) {
    if (framework === 'vorp') {
      serverLines.push(`    if character.job ~= '${requiredJob}' then return end`);
    } else if (framework === 'rsg') {
      serverLines.push(`    if player.PlayerData.job.name ~= '${requiredJob}' then return end`);
    } else if (framework === 'feather' && featherJobKey(requiredJob)) {
      serverLines.push(
        `    local job = exports['feather-jobs']:CheckAssignment({ characterId = charId, jobKey = '${featherJobKey(requiredJob)}' })`,
        `    if not (succeeded(job) and job.value.matched == true) then return end`
      );
    } else {
      throw Error('This framework does not support the requested operation.');
    }
  }

  if(policy)serverLines.push(...checkEligibility)
  serverLines.push(`    local response = { ok = true }`);

  if(usesStorage)serverLines.push(
    "    local function databaseStep(step,expected,work)",
    "        local ok,value=pcall(work)",
    "        if ok and type(value)==expected then return true end",
    `        print('[${safeRes}] Database step '..step..' did not finish. Check the driver and table setup.')`,
    `        TriggerEvent('${safeRes}:scout:failed',step,'database')`,
    `        TriggerClientEvent('${serverEvent}:response',src,{ok=false,code='database',step=step,message='The database step failed. Check the server before retrying.'})`,
    "        return false",
    "    end"
  )

  const sqlFn = (method: 'query' | 'insert' | 'update', sql: string, params: string) =>
    sqlCall(driver,method,sql,params)

  if (chain) serverLines.push('    response.steps = {}', '    local branches = {}', '    local results = {}');
  for (const n of nodes) {
    if (chain) {
      const inputs = chain.edges.filter(e => e.to === n.id);
      const clauses = inputs.map(e => {
        const source = nodes.find(p => p.id === e.from)!;
        const ran = `response.steps['${e.from}']`;
        if (source.kind !== 'if_rows') return ran;
        const yes = e.branch?e.branch==='rows':chain.edges.find(w => w.from === e.from) === e;
        return `(${ran} and branches['${e.from}'] == ${yes})`;
      });
      serverLines.push(`    -- Scout step ${n.id}`, `    if ${clauses.join(' or ') || 'true'} then`, `    response.steps['${n.id}'] = true`);
      if (n.kind === 'if_rows') serverLines.push(`    local rows = results['${inputs[0].from}']`, `    branches['${n.id}'] = type(rows) == 'table' and next(rows) ~= nil`);
    }
    if(policy&&n.category!=='action')serverLines.push(`    step = '${lstr(n.id)}'`)
    const storage=n.kind.startsWith('db_')
    if(storage)serverLines.push(`    if not databaseStep('${n.id}', '${n.kind==='db_select'?'table':'number'}', function()`)
    if (n.kind === 'fw_money') {
      const amt = Math.abs(num(n.config.amount, 25)) || 25;
      const mode = n.config.mode || 'remove';
      const gold = n.config.currency === 'gold';
      const curIdx = gold ? 1 : 0;
      if (framework === 'vorp') {
        const field=gold?'gold':'money'
        const remove=mode==='remove'
        serverLines.push(
          '    do',
          `    local before=tonumber(character.${field})`,
          ...(remove?[`    if before and before < ${amt} then return reject('funds','You do not have enough money.') end`]:[]),
          `    if not before or character.${remove?'remove':'add'}Currency(${curIdx}, ${amt})==false then return end`,
          '    character=VORPcore.getUser(src).getUsedCharacter',
          `    if tostring(character.charIdentifier)~=charId or math.abs(tonumber(character.${field})-(before ${remove?'-':'+'} ${amt}))>0.00001 then return end`,
          '    end'
        )
      } else if (framework === 'rsg') {
        const type = gold ? 'gold' : 'cash';
        serverLines.push(
          mode === 'remove'
            ? `    if not player.Functions.RemoveMoney('${type}', ${amt}, '${safeRes}') then return end`
            : `    if not player.Functions.AddMoney('${type}', ${amt}, '${safeRes}') then return end`
        );
      } else if (framework === 'feather') {
        // feather-economy counts in cents: 25 dollars is 2500.
        const cur = gold ? 'gold' : 'dollars';
        const units = Math.round(amt * 100);
        const v = `${gold ? 'gold' : 'cash'}${mode === 'remove' ? 'Taken' : 'Given'}`;
        serverLines.push(`    local ${v}Wallet = featherWallet(charId, '${cur}')`, `    if not ${v}Wallet then return end`);
        if (mode === 'remove') {
          serverLines.push(
            `    local ${v}Sink = exports['feather-economy']:GetSystemAccount({ currency = '${cur}', accountType = 'system_sink' })`,
            `    if not succeeded(${v}Sink) then return end`,
            `    local ${v}Key = featherKey(charId, 'fee')`,
            `    local ${v} = exports['feather-economy']:Transfer({`,
            `        fromAccountId = ${v}Wallet, toAccountId = ${v}Sink.value.accountId, currency = '${cur}', amount = ${units},`,
            `        reasonCode = '${reasonBase}.fee', idempotencyKey = ${v}Key,`,
            `    }, { actorCharacterId = charId, correlationId = ${v}Key })`,
            `    if not succeeded(${v}) then return end -- code 'insufficient_funds' when they cannot pay`
          );
        } else {
          serverLines.push(
            `    local ${v}Key = featherKey(charId, 'reward')`,
            `    local ${v} = exports['feather-economy']:Issue({`,
            `        accountId = ${v}Wallet, currency = '${cur}', amount = ${units},`,
            `        reasonCode = '${reasonBase}.reward', idempotencyKey = ${v}Key,`,
            `    }, { actorCharacterId = charId, correlationId = ${v}Key })`,
            `    if not succeeded(${v}) then return end`
          );
        }
      } else {
        throw Error('This framework does not support the requested operation.');
      }
    } else if (n.kind === 'fw_item') {
      const item = lstr(n.config.item, 'saddlebag');
      const count = Math.max(1, Math.floor(num(n.config.count, 1)));
      const mode = n.config.mode || 'add';
      if (framework === 'vorp') {
        const remove=mode==='remove'
        serverLines.push(
          '    do',
          `    local before=exports.vorp_inventory:getItemCount(src,false,'${item}')`,
          "    if type(before)~='number' then return end",
          remove?`    if before < ${count} then return reject('items','You do not have enough items.') end`:
            `    if exports.vorp_inventory:canCarryItem(src,'${item}',${count})~=true then return reject('capacity','There is no space for this item.') end`,
          `    if exports.vorp_inventory:${remove?'subItem':'addItem'}(src, '${item}', ${count})==false then return end`,
          `    if exports.vorp_inventory:getItemCount(src,false,'${item}')~=before ${remove?'-':'+'} ${count} then return end`,
          '    end'
        )
      } else if (framework === 'rsg') {
        serverLines.push(
          mode === 'remove'
            ? `    if not exports['rsg-inventory']:RemoveItem(src, '${item}', ${count}, nil, '${safeRes}') then return end`
            : `    if not exports['rsg-inventory']:AddItem(src, '${item}', ${count}, nil, nil, '${safeRes}') then return end`
        );
      } else if (framework === 'feather') {
        serverLines.push(
          mode === 'remove'
            ? `    if not succeeded(FeatherInventory.Items.RemoveItemByName('${item}', ${count}, src)) then return end`
            : `    if not succeeded(FeatherInventory.Items.GrantItem('${item}', ${count}, src)) then return end`
        );
      } else {
        throw Error('This framework does not support the requested operation.');
      }
    } else if (n.kind === 'db_select') {
      const tbl = ident(n.config.table, 'scout_outfitter_orders');
      const whereCol = ident(n.config.whereCol, 'char_id');
      const lim = Math.max(1, Math.floor(num(n.config.limit, 20)));
      serverLines.push(
        `    response.rows = ${sqlFn('query', `SELECT * FROM \`${tbl}\` WHERE \`${whereCol}\` = ? LIMIT ${lim}`, 'charId')}`
      );
    } else if (n.kind === 'db_insert') {
      const tbl = ident(n.config.table, 'scout_outfitter_orders');
      const cols = (n.config.columns || 'char_id, item_name, price')
        .split(',')
        .map((c) => ident(c, ''))
        .filter(Boolean);
      const qMarks = cols.map(() => '?').join(', ');
      // Built-in receipts use the server's configured price and item.
      const charge = nodes.find(step => step.kind === 'fw_money' && step.config.mode === 'remove');
      const reward = nodes.find(step => step.kind === 'fw_item' && step.config.mode === 'add');
      const vals = cols.map(c => {
        if (c.includes('char')) return 'charId';
        if (tbl === 'scout_outfitter_orders') {
          if (c === 'price') return String(Math.abs(num(charge?.config.amount ?? '0', 0)));
          if (c === 'item_name') return `'${lstr(reward?.config.item ?? '', 'saddlebag')}'`;
        }
        if (tbl === 'scout_bounties' && c === 'status') return "'active'";
        return `data.${c} or '${c}'`;
      }).join(', ');
      serverLines.push(
        `    response.insertId = ${sqlFn('insert', `INSERT INTO \`${tbl}\` (${cols.map((c) => `\`${c}\``).join(', ')}) VALUES (${qMarks})`, vals)}`
      );
    } else if (n.kind === 'db_update') {
      const tbl = ident(n.config.table, 'scout_outfitter_orders');
      const setCol = ident(n.config.setCol, 'status');
      const setVal = lstr(n.config.setVal, 'completed');
      const whereCol = ident(n.config.whereCol, 'char_id');
      serverLines.push(
        `        response.affectedRows = ${sqlFn('update', `UPDATE \`${tbl}\` SET \`${setCol}\` = ? WHERE \`${whereCol}\` = ?`, `'${setVal}', charId`)}`
      );
    }
    if(storage)serverLines.push(
      '        return response.'+(n.kind==='db_select'?'rows':n.kind==='db_insert'?'insertId':'affectedRows'),
      '    end) then return false end'
    )
    if (chain && n.kind==='db_select') serverLines.push(`    results['${n.id}'] = response.rows`);
    if (chain) serverLines.push(`    TriggerEvent('${safeRes}:scout:step:${n.id}','${n.id}')`,'    end');
  }

  serverLines.push(`    TriggerClientEvent('${serverEvent}:response', src, response)`);
  if(policy)serverLines.push(...accountFinish)
  serverLines.push(`end)`, ``);

  return {
    clientLua: clientLines.join('\n'),
    serverLua: serverLines.join('\n'),
  };
}

// Logic and Database state, kept while the user switches tabs
const initialTpl = FLOW_TEMPLATES[0].build();

export const flowStudioState = reactive({
  activeView: 'flow' as 'flow' | 'sql',
  framework: 'feather' as RedmFrameworkTarget,
  dbDriver: 'oxmysql' as RedmDbDriver,
});

export const flowNodes = ref<FlowNode[]>(initialTpl.nodes);
export const flowEdges = ref<FlowEdge[]>(initialTpl.edges);
export const sqlTables = ref<SqlTableDef[]>(JSON.parse(JSON.stringify(DEFAULT_SQL_TABLES)));
