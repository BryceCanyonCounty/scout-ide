import { reactive, ref } from 'vue';

export type RedmFrameworkTarget = 'feather' | 'vorp' | 'bcc' | 'rsg';
export type RedmDbDriver = 'oxmysql' | 'feathersql';

export type FlowNodeCategory = 'trigger' | 'framework' | 'database' | 'action';
export type FlowNodeKind =
  | 'trigger_nui'
  | 'trigger_prompt'
  | 'trigger_command'
  | 'trigger_netevent'
  | 'fw_session'
  | 'fw_money'
  | 'fw_item'
  | 'db_select'
  | 'db_insert'
  | 'db_update'
  | 'act_nui'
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
}

export interface SqlTableDef {
  id: string;
  name: string;
  description: string;
  columns: SqlColumn[];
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
  defaultConfig: Record<string, string>;
}

export const FLOW_NODE_CATALOG: NodeCatalogEntry[] = [
  {
    kind: 'trigger_nui',
    category: 'trigger',
    side: 'client',
    title: 'NUI Callback',
    subtitle: 'When a Visual NUI button is clicked',
    defaultConfig: { callbackName: 'selectItem', serverEvent: 'scout:flow:selectItem' },
  },
  {
    kind: 'trigger_prompt',
    category: 'trigger',
    side: 'client',
    title: 'Hold Prompt [G]',
    subtitle: 'Player holds RDR3 prompt near coords',
    defaultConfig: { label: 'Open Outfitter', controlHash: '0x760A9C6F', coords: '-365.4, 791.2, 116.1', distance: '2.5', serverEvent: 'scout:flow:interact' },
  },
  {
    kind: 'trigger_command',
    category: 'trigger',
    side: 'client',
    title: 'Chat Command',
    subtitle: 'When player runs /command',
    defaultConfig: { command: 'outfitter', serverEvent: 'scout:flow:command' },
  },
  {
    kind: 'trigger_netevent',
    category: 'trigger',
    side: 'server',
    title: 'Server NetEvent',
    subtitle: 'Receive event from client script',
    defaultConfig: { eventName: 'scout:flow:action' },
  },
  {
    kind: 'fw_session',
    category: 'framework',
    side: 'server',
    title: 'Get Character',
    subtitle: 'Verify player session & character ID',
    defaultConfig: { requireJob: '' },
  },
  {
    kind: 'fw_money',
    category: 'framework',
    side: 'server',
    title: 'Modify Money / Gold',
    subtitle: 'Charge or reward currency safely',
    defaultConfig: { mode: 'remove', currency: 'cash', amount: '25' },
  },
  {
    kind: 'fw_item',
    category: 'framework',
    side: 'server',
    title: 'Give / Take Item',
    subtitle: 'Update player satchel inventory',
    defaultConfig: { mode: 'add', item: 'saddlebag', count: '1' },
  },
  {
    kind: 'db_select',
    category: 'database',
    side: 'server',
    title: 'SQL Select',
    subtitle: 'Fetch rows via oxmysql / FeatherSQL',
    defaultConfig: { table: 'scout_outfitter_orders', whereCol: 'char_id', limit: '20' },
  },
  {
    kind: 'db_insert',
    category: 'database',
    side: 'server',
    title: 'SQL Insert',
    subtitle: 'Save new record (parameterized ?)',
    defaultConfig: { table: 'scout_outfitter_orders', columns: 'char_id, item_name, price' },
  },
  {
    kind: 'db_update',
    category: 'database',
    side: 'server',
    title: 'SQL Update',
    subtitle: 'Update row safely by ID / char_id',
    defaultConfig: { table: 'scout_outfitter_orders', setCol: 'status', setVal: 'completed', whereCol: 'char_id' },
  },
  {
    kind: 'act_nui',
    category: 'action',
    side: 'client',
    title: 'Update Visual NUI',
    subtitle: 'Push SendNUIMessage to screen',
    defaultConfig: { action: 'open', message: 'Purchase complete!' },
  },
  {
    kind: 'act_notify',
    category: 'action',
    side: 'client',
    title: 'Notify Player',
    subtitle: 'Show RedM frontier toast / tip',
    defaultConfig: { title: 'Scout Outfitter', message: 'Item added to your satchel!' },
  },
  {
    kind: 'act_blip',
    category: 'action',
    side: 'client',
    title: 'Place RDR3 Blip',
    subtitle: 'Create map blip + HMR cleanup',
    defaultConfig: { label: 'Bounty Target', sprite: 'blip_bounty_poster', coords: '-365.4, 791.2, 116.1' },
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
    label: 'Outfitter Shop (NUI → SQL → Item)',
    desc: 'Connect Visual NUI button to server currency check, SQL receipt log & player notification',
    build: () => {
      const n1 = { ...createFlowNode('trigger_nui', 36, 130), id: 'f_nui' };
      const n2 = { ...createFlowNode('fw_session', 260, 130), id: 'f_sess' };
      const n3 = { ...createFlowNode('fw_money', 484, 54), id: 'f_money' };
      const n4 = { ...createFlowNode('db_insert', 484, 210), id: 'f_sql' };
      const n5 = { ...createFlowNode('fw_item', 708, 54), id: 'f_item' };
      const n6 = { ...createFlowNode('act_notify', 708, 210), id: 'f_noti' };
      return {
        nodes: [n1, n2, n3, n4, n5, n6],
        edges: [
          { id: 'e1', from: n1.id, to: n2.id },
          { id: 'e2', from: n2.id, to: n3.id },
          { id: 'e3', from: n2.id, to: n4.id },
          { id: 'e4', from: n3.id, to: n5.id },
          { id: 'e5', from: n4.id, to: n6.id },
        ],
      };
    },
  },
  {
    id: 'saloon-stash',
    label: 'Saloon Stash (Prompt → SQL → NUI)',
    desc: 'Hold [G] prompt in Valentine → load stash rows from DB → open Visual NUI screen',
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
    label: 'Bounty Board (NUI → SQL → Blip)',
    desc: 'Accept bounty in NUI → save active contract in DB → drop RDR3 map blip & notify',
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
    description: 'Stores player shop purchases & receipts (oxmysql / FeatherSQL ready)',
    columns: [
      { id: 'c1', name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true },
      { id: 'c2', name: 'char_id', type: 'VARCHAR(64)', notNull: true },
      { id: 'c3', name: 'item_name', type: 'VARCHAR(64)', notNull: true },
      { id: 'c4', name: 'price', type: 'DECIMAL(10,2)', notNull: true, defaultVal: '0.00' },
      { id: 'c5', name: 'created_at', type: 'TIMESTAMP', defaultVal: 'CURRENT_TIMESTAMP' },
    ],
  },
  {
    id: 'tbl_bounties',
    name: 'scout_bounties',
    description: 'Tracks active & completed frontier bounty contracts',
    columns: [
      { id: 'b1', name: 'id', type: 'INT', primary: true, autoInc: true, notNull: true },
      { id: 'b2', name: 'char_id', type: 'VARCHAR(64)', notNull: true },
      { id: 'b3', name: 'bounty_id', type: 'VARCHAR(64)', notNull: true },
      { id: 'b4', name: 'status', type: 'VARCHAR(64)', notNull: true, defaultVal: "'active'" },
      { id: 'b5', name: 'reward', type: 'DECIMAL(10,2)', defaultVal: '125.00' },
    ],
  },
];

// ---------- SQL & Full-Stack RedM Lua Compilers ----------

export function compileSqlSchema(tables: SqlTableDef[]): string {
  if (tables.length === 0) return '-- Add a table in the SQL Schema Designer to generate SQL migrations.\n';
  return (
    `-- Auto-generated by Scout IDE Visual SQL Designer (oxmysql / FeatherSQL compatible)\n\n` +
    tables
      .map((tbl) => {
        const cols = tbl.columns.map((c) => {
          const parts = [`    \`${c.name}\` ${c.type}`];
          if (c.notNull) parts.push('NOT NULL');
          if (c.autoInc) parts.push('AUTO_INCREMENT');
          if (c.defaultVal) parts.push(`DEFAULT ${c.defaultVal}`);
          return parts.join(' ');
        });
        const pks = tbl.columns.filter((c) => c.primary).map((c) => `\`${c.name}\``);
        if (pks.length) cols.push(`    PRIMARY KEY (${pks.join(', ')})`);
        return `CREATE TABLE IF NOT EXISTS \`${tbl.name}\` (\n${cols.join(',\n')}\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n`;
      })
      .join('\n')
  );
}

export function compileServerDbLua(tables: SqlTableDef[], driver: RedmDbDriver): string {
  const header =
    driver === 'feathersql'
      ? `-- Auto-generated by Scout IDE Visual SQL Designer (FeatherSQL Driver)\nlocal FeatherSQL = exports['feather-sql']\n\nlocal DB = {}\n`
      : `-- Auto-generated by Scout IDE Visual SQL Designer (oxmysql Driver)\n-- Ensure '@oxmysql/lib/MySQL.lua' is listed in server_scripts in fxmanifest.lua\n\nlocal DB = {}\n`;

  const queryCall = (method: 'query' | 'insert' | 'update' | 'single', sql: string, params: string) =>
    driver === 'feathersql'
      ? `FeatherSQL:${method}([[${sql}]], ${params})`
      : `MySQL.${method === 'query' ? 'prepare' : method}.await([[${sql}]], ${params})`;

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
    return ${queryCall('query', `SELECT * FROM \`${tbl.name}\` WHERE \`${filterCol}\` = ?`, `{ ${filterCol} }`)}
end

--- Insert a new row into ${tbl.name} (100% parameterized — SQLi-safe)
function DB.Insert${pascal}(${paramNames})
    return ${queryCall('insert', `INSERT INTO \`${tbl.name}\` (${colNames}) VALUES (${placeholders})`, `{ ${paramNames} }`)}
end`;
  });

  return `${header}\n${blocks.join('\n\n')}\n\nreturn DB\n`;
}

export function compileFlowToLua(
  nodes: FlowNode[],
  framework: RedmFrameworkTarget,
  driver: RedmDbDriver,
  resourceName: string
): { clientLua: string; serverLua: string } {
  const safeRes = resourceName.replace(/[^a-zA-Z0-9_-]/g, '') || 'scout_flow';
  const trigger = nodes.find((n) => n.category === 'trigger');
  const serverEvent = trigger?.config.serverEvent || `${safeRes}:flow:run`;

  // --- Client Lua ---
  const clientLines: string[] = [
    `-- Auto-generated Client Flow by Scout IDE Visual Flow Builder (${safeRes})`,
    `local activeBlips = {}`,
    ``,
  ];

  if (trigger?.kind === 'trigger_nui') {
    const cb = trigger.config.callbackName || 'selectItem';
    clientLines.push(
      `RegisterNUICallback('${cb}', function(data, cb)`,
      `    TriggerServerEvent('${serverEvent}', data)`,
      `    cb({ ok = true })`,
      `end)`,
      ``
    );
  } else if (trigger?.kind === 'trigger_prompt') {
    const hash = trigger.config.controlHash || '0x760A9C6F';
    const coords = trigger.config.coords || '-365.4, 791.2, 116.1';
    const dist = trigger.config.distance || '2.5';
    const lbl = trigger.config.label || 'Interact';
    clientLines.push(
      `local PROMPT_COORDS = vector3(${coords})`,
      `local BccUtils = exports['bcc-utils'].initiate()`,
      `local promptGroup = BccUtils.Prompt:SetupPromptGroup()`,
      `local actionPrompt = promptGroup:RegisterPrompt('${lbl}', ${hash}, 1, 1, true, 'hold', { timedeventhash = 'MEDIUM_TIMED_EVENT' })`,
      ``,
      `CreateThread(function()`,
      `    while true do`,
      `        local sleep = 1000`,
      `        local dist = #(GetEntityCoords(PlayerPedId()) - PROMPT_COORDS)`,
      `        if dist < ${dist} then`,
      `            sleep = 0`,
      `            promptGroup:ShowGroup('${lbl}')`,
      `            if actionPrompt:HasCompleted() then`,
      `                TriggerServerEvent('${serverEvent}', {})`,
      `                Wait(500)`,
      `            end`,
      `        end`,
      `        Wait(sleep)`,
      `    end`,
      `end)`,
      ``
    );
  } else if (trigger?.kind === 'trigger_command') {
    const cmd = trigger.config.command || 'outfitter';
    clientLines.push(
      `RegisterCommand('${cmd}', function()`,
      `    TriggerServerEvent('${serverEvent}', {})`,
      `end, false)`,
      ``
    );
  }

  // Client response listener for output actions (NUI, Notify, Blip)
  const clientActions = nodes.filter((n) => n.category === 'action');
  clientLines.push(`RegisterNetEvent('${serverEvent}:response', function(payload)`);
  clientLines.push(`    payload = payload or {}`);
  for (const act of clientActions) {
    if (act.kind === 'act_nui') {
      clientLines.push(
        `    SetNuiFocus(true, true)`,
        `    SendNUIMessage({ action = '${act.config.action || 'open'}', message = payload.message or '${act.config.message || 'Done!'}', rows = payload.rows })`
      );
    } else if (act.kind === 'act_notify') {
      const msg = act.config.message || 'Action completed!';
      if (framework === 'vorp') {
        clientLines.push(`    TriggerEvent('vorp:TipRight', payload.message or '${msg}', 4000)`);
      } else {
        clientLines.push(`    print('[${act.config.title || safeRes}] ' .. (payload.message or '${msg}'))`);
      }
    } else if (act.kind === 'act_blip') {
      const sprite = act.config.sprite || 'blip_bounty_poster';
      const coords = act.config.coords || '-365.4, 791.2, 116.1';
      clientLines.push(
        `    local blip = BlipAddForCoords(1664425300, ${coords})`,
        `    SetBlipSprite(blip, \`${sprite}\`, true)`,
        `    activeBlips[#activeBlips + 1] = blip`
      );
    }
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
    `-- Auto-generated Server Flow by Scout IDE Visual Flow Builder (${safeRes})`,
    `-- Framework: ${framework.toUpperCase()} | Database Driver: ${driver === 'feathersql' ? 'FeatherSQL' : 'oxmysql'}`,
  ];

  if (driver === 'feathersql') {
    serverLines.push(`local FeatherSQL = exports['feather-sql']`);
  }
  if (framework === 'vorp') {
    serverLines.push(`local VORPcore = exports.vorp_core:GetCore()`);
  } else if (framework === 'rsg') {
    serverLines.push(`local RSGCore = exports['rsg-core']:GetCoreObject()`);
  }

  serverLines.push(``, `RegisterNetEvent('${serverEvent}', function(data)`);
  serverLines.push(`    local src = source`);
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

  serverLines.push(`    local response = { ok = true }`);

  const sqlFn = (method: 'query' | 'insert' | 'update', sql: string, params: string) =>
    driver === 'feathersql'
      ? `FeatherSQL:${method}([[${sql}]], ${params})`
      : `MySQL.${method === 'query' ? 'prepare' : method}.await([[${sql}]], ${params})`;

  for (const n of nodes) {
    if (n.kind === 'fw_money') {
      const amt = Number(n.config.amount) || 25;
      const mode = n.config.mode || 'remove';
      const curIdx = n.config.currency === 'gold' ? 1 : 0;
      if (framework === 'vorp') {
        if (mode === 'remove') {
          serverLines.push(
            `    if character.money < ${amt} then return end`,
            `    character.removeCurrency(${curIdx}, ${amt})`
          );
        } else {
          serverLines.push(`    character.addCurrency(${curIdx}, ${amt})`);
        }
      } else {
        serverLines.push(`    -- ${mode === 'remove' ? 'Deduct' : 'Add'} ${amt} ${n.config.currency || 'cash'} for charId`);
      }
    } else if (n.kind === 'fw_item') {
      const item = n.config.item || 'saddlebag';
      const count = Number(n.config.count) || 1;
      const mode = n.config.mode || 'add';
      if (framework === 'vorp') {
        serverLines.push(
          `    exports.vorp_inventory:${mode === 'remove' ? 'subItem' : 'addItem'}(src, '${item}', ${count})`
        );
      } else {
        serverLines.push(`    -- Inventory ${mode}: ${item} x${count}`);
      }
    } else if (n.kind === 'db_select') {
      const tbl = n.config.table || 'scout_outfitter_orders';
      const whereCol = n.config.whereCol || 'char_id';
      const lim = Number(n.config.limit) || 20;
      serverLines.push(
        `    response.rows = ${sqlFn('query', `SELECT * FROM \`${tbl}\` WHERE \`${whereCol}\` = ? LIMIT ${lim}`, '{ charId }')}`
      );
    } else if (n.kind === 'db_insert') {
      const tbl = n.config.table || 'scout_outfitter_orders';
      const cols = (n.config.columns || 'char_id, item_name, price')
        .split(',')
        .map((c) => c.trim())
        .filter(Boolean);
      const qMarks = cols.map(() => '?').join(', ');
      const vals = cols.map((c) => (c.includes('char') ? 'charId' : `data.${c} or '${c}'`)).join(', ');
      serverLines.push(
        `    response.insertId = ${sqlFn('insert', `INSERT INTO \`${tbl}\` (${cols.map((c) => `\`${c}\``).join(', ')}) VALUES (${qMarks})`, `{ ${vals} }`)}`
      );
    } else if (n.kind === 'db_update') {
      const tbl = n.config.table || 'scout_outfitter_orders';
      const setCol = n.config.setCol || 'status';
      const setVal = n.config.setVal || 'completed';
      const whereCol = n.config.whereCol || 'char_id';
      serverLines.push(
        `    ${sqlFn('update', `UPDATE \`${tbl}\` SET \`${setCol}\` = ? WHERE \`${whereCol}\` = ?`, `{ '${setVal}', charId }`)}`
      );
    }
  }

  serverLines.push(`    TriggerClientEvent('${serverEvent}:response', src, response)`);
  serverLines.push(`end)`, ``);

  return {
    clientLua: clientLines.join('\n'),
    serverLua: serverLines.join('\n'),
  };
}

// Persistent reactive Flow & SQL Studio state across tab switches
const initialTpl = FLOW_TEMPLATES[0].build();

export const flowStudioState = reactive({
  activeView: 'flow' as 'flow' | 'sql',
  framework: 'feather' as RedmFrameworkTarget,
  dbDriver: 'oxmysql' as RedmDbDriver,
});

export const flowNodes = ref<FlowNode[]>(initialTpl.nodes);
export const flowEdges = ref<FlowEdge[]>(initialTpl.edges);
export const sqlTables = ref<SqlTableDef[]>(JSON.parse(JSON.stringify(DEFAULT_SQL_TABLES)));
