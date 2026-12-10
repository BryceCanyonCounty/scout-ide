import { describe, expect, it } from 'vitest';
import { DEFAULT_SQL_TABLES, compileSqlSchema } from './flowModel';
import { buildFlowFromResource, parseFlowFromLua, parseSqlTables, patchLogicSources, type SourcedFlowNode } from './luaFlowImport';

const CLIENT_PATH = 'C:/server/resources/saloon/client/main.lua';
const SERVER_PATH = 'C:/server/resources/saloon/server/main.lua';

const CLIENT_LUA = `-- client
local function openShop()
    SendNUIMessage({ action = 'open' })
    SetNuiFocus(true, true)
end

RegisterCommand('saloon', function()
    openShop()
    TriggerServerEvent('saloon:buy', { item = 'bread' })
end, false)
`;

const SERVER_LUA = `RegisterNetEvent('saloon:buy', function(data)
    local src = source
    local Character = VORPcore.getUser(src).getUsedCharacter
    if Character.money < 25 then return end
    Character.removeCurrency(0, 25)
    exports.vorp_inventory:addItem(src, 'bread', 1)
    MySQL.insert.await('INSERT INTO saloon_orders (char_id, item) VALUES (?, ?)', { Character.charIdentifier, 'bread' })
    TriggerClientEvent('vorp:TipRight', src, 'You bought some bread', 4000)
end)

AddEventHandler('playerDropped', function()
end)
`;

function resource() {
  return buildFlowFromResource([
    { path: CLIENT_PATH, name: 'main.lua', content: CLIENT_LUA },
    { path: SERVER_PATH, name: 'main.lua', content: SERVER_LUA },
  ]);
}

describe('parseFlowFromLua', () => {
  it('reads a chat command, follows a local function and finds the event it sends', () => {
    const { nodes, edges, rows, emits } = parseFlowFromLua(CLIENT_LUA, CLIENT_PATH, 'main.lua');
    expect(rows).toBe(1);
    expect(nodes.map((n) => n.kind)).toEqual(['trigger_command', 'act_nui', 'act_notify']);

    const [head, nui, send] = nodes;
    expect(head.side).toBe('client');
    expect(head.title).toBe('Chat command');
    expect(head.config.command).toBe('saloon');
    expect(head.subtitle).toBe('main.lua · line 7');
    expect(head.source?.anchors?.command).toEqual({ raw: "RegisterCommand('saloon'", value: 'saloon', offset: CLIENT_LUA.indexOf('RegisterCommand') });

    expect(nui.title).toBe('Interface: open');
    expect(nui.subtitle).toBe('via openShop() · line 8');

    expect(send.title).toBe('Send to Server');
    expect(send.config.sendEvent).toBe('saloon:buy');
    expect(send.config.title).toBeUndefined();
    expect(emits).toEqual([{ nodeId: send.id, event: 'saloon:buy' }]);

    expect(edges.map((e) => [e.from, e.to])).toEqual([
      [head.id, nui.id],
      [nui.id, send.id],
    ]);
  });

  it('reads money, item, database and notify steps of a server handler in order', () => {
    const { nodes } = parseFlowFromLua(SERVER_LUA, SERVER_PATH, 'main.lua');
    expect(nodes.map((n) => n.kind)).toEqual(['trigger_netevent', 'fw_money', 'fw_item', 'db_insert', 'act_notify']);
    const [head, money, item, insert, notify] = nodes;
    expect(head.side).toBe('server');
    expect(head.config.eventName).toBe('saloon:buy');
    expect(money.config).toMatchObject({ mode: 'remove', amount: '25' });
    expect(item.config).toMatchObject({ mode: 'add', item: 'bread' });
    expect(insert.config).toMatchObject({ table: 'saloon_orders', columns: 'char_id, item' });
    expect(notify.config).toMatchObject({ title: 'vorp:TipRight', message: 'You bought some bread' });
  });

  it('skips resource lifecycle events', () => {
    const { nodes } = parseFlowFromLua(SERVER_LUA, SERVER_PATH, 'main.lua');
    expect(nodes.some((n) => n.config.eventName === 'playerDropped')).toBe(false);
  });

  it('reads a handler written as RegisterServerEvent + AddEventHandler once, with its query', () => {
    const src = `RegisterServerEvent('stash:load')
AddEventHandler('stash:load', function()
    local rows = MySQL.query.await('SELECT * FROM stashes WHERE char_id = ? LIMIT 50', { id })
end)
`;
    const { nodes } = parseFlowFromLua(src, SERVER_PATH, 'main.lua');
    expect(nodes.filter((n) => n.kind === 'trigger_netevent')).toHaveLength(1);
    expect(nodes.map((n) => n.kind)).toEqual(['trigger_netevent', 'db_select']);
    expect(nodes[1].config).toMatchObject({ table: 'stashes', whereCol: 'char_id', limit: '50' });
  });

  it('decides client or server from the path, then from the code', () => {
    const cmd = "RegisterCommand('x', function() end)";
    expect(parseFlowFromLua(cmd, 'res/sv_main.lua', 'sv_main.lua').nodes[0].side).toBe('server');
    expect(parseFlowFromLua(cmd, 'res/cl_main.lua', 'cl_main.lua').nodes[0].side).toBe('client');
    expect(parseFlowFromLua(cmd, 'res/server.lua', 'server.lua').nodes[0].side).toBe('server');
    // The folder nearest the file wins over a "server" folder higher up.
    expect(parseFlowFromLua(cmd, 'C:\\RedM\\server\\resources\\shop\\client\\main.lua', 'main.lua').nodes[0].side).toBe('client');
    expect(parseFlowFromLua(cmd, '/srv/client_data/resources/shop/server/main.lua', 'main.lua').nodes[0].side).toBe('server');
    expect(parseFlowFromLua(cmd, 'res\\server\\shop.lua', 'shop.lua').nodes[0].side).toBe('server');
    expect(parseFlowFromLua(`${cmd}\nMySQL.query('SELECT 1')`, 'res/shared.lua', 'shared.lua').nodes[0].side).toBe('server');
  });

  it('reads a native hold prompt', () => {
    const src = `local coords = vector3(-310.1, 806.4, 118.9)
CreateThread(function()
    local p = UiPromptRegisterBegin()
    UiPromptSetControlAction(p, 0x760A9C6F) -- INPUT_INTERACT_OPTION1
    local str = VarString(10, 'LITERAL_STRING', 'Open Stash')
    while true do
        if dist < 3.0 then
            if UiPromptHasHoldModeCompleted(p) then
                TriggerServerEvent('stash:open')
            end
        end
    end
end)
`;
    const { nodes } = parseFlowFromLua(src, CLIENT_PATH, 'main.lua');
    expect(nodes[0].kind).toBe('trigger_prompt');
    expect(nodes[0].config).toMatchObject({ label: 'Open Stash', coords: '-310.1, 806.4, 118.9', distance: '3.0', controlHash: '0x760A9C6F' });
    expect(nodes[1].config.sendEvent).toBe('stash:open');
  });
});

describe('buildFlowFromResource', () => {
  it('links a client step that sends an event to the server handler for it', () => {
    const { nodes, edges } = resource();
    const send = nodes.find((n) => n.config.sendEvent === 'saloon:buy')!;
    const handler = nodes.find((n) => n.kind === 'trigger_netevent' && n.config.eventName === 'saloon:buy')!;
    expect(edges.some((e) => e.from === send.id && e.to === handler.id)).toBe(true);
    // Each file gets its own rows, so handlers never sit on top of each other.
    expect(handler.y).toBeGreaterThan(nodes[0].y);
  });
});

describe('patchLogicSources', () => {
  const reader = (files: Record<string, string>) => async (p: string) => {
    if (!(p in files)) throw new Error(`unexpected read of ${p}`);
    return files[p];
  };

  it('writes an edited setting back into the line it was read from', async () => {
    const { nodes } = parseFlowFromLua(CLIENT_LUA, CLIENT_PATH, 'main.lua');
    nodes[0].config.command = 'bar';
    const res = await patchLogicSources(nodes, reader({ [CLIENT_PATH]: CLIENT_LUA }));
    expect(res.changed).toBe(1);
    expect(res.skipped).toEqual([]);
    expect(res.files.get(CLIENT_PATH)).toBe(CLIENT_LUA.replace("RegisterCommand('saloon'", "RegisterCommand('bar'"));
    // The step points at the new text, so a second save changes nothing.
    const again = await patchLogicSources(nodes, reader({ [CLIENT_PATH]: res.files.get(CLIENT_PATH)! }));
    expect(again.changed).toBe(0);
  });

  it('refuses a value that cannot be written safely and does not touch the file', async () => {
    const { nodes } = parseFlowFromLua(CLIENT_LUA, CLIENT_PATH, 'main.lua');
    nodes[0].config.command = "bar'); os.exit() --";
    const res = await patchLogicSources(nodes, reader({}));
    expect(res.changed).toBe(0);
    expect(res.skipped).toEqual(['Chat command: command']);
    expect(res.files.size).toBe(0);
  });

  it('renames the client steps that send an event when its handler is renamed', async () => {
    const { nodes } = resource();
    const handler = nodes.find((n) => n.kind === 'trigger_netevent')!;
    handler.config.eventName = 'saloon:purchase';
    const res = await patchLogicSources(nodes, reader({ [CLIENT_PATH]: CLIENT_LUA, [SERVER_PATH]: SERVER_LUA }));
    expect(res.changed).toBe(2);
    expect(res.files.get(SERVER_PATH)).toContain("RegisterNetEvent('saloon:purchase', function(data)");
    expect(res.files.get(CLIENT_PATH)).toContain("TriggerServerEvent('saloon:purchase', { item = 'bread' })");
  });

  it('skips a setting whose code changed on disk since it was read', async () => {
    const { nodes } = parseFlowFromLua(CLIENT_LUA, CLIENT_PATH, 'main.lua');
    nodes[0].config.command = 'bar';
    const res = await patchLogicSources(nodes, reader({ [CLIENT_PATH]: "RegisterCommand('other', function() end)" }));
    expect(res.changed).toBe(0);
    expect(res.skipped).toEqual(['Chat command: command (code changed on disk)']);
  });

  it('strips quotes and line breaks from free text', async () => {
    const { nodes } = parseFlowFromLua(SERVER_LUA, SERVER_PATH, 'main.lua');
    const notify = nodes.find((n) => n.kind === 'act_notify') as SourcedFlowNode;
    notify.config.message = `Enjoy "the" bread\n'now'`;
    const res = await patchLogicSources(nodes, reader({ [SERVER_PATH]: SERVER_LUA }));
    expect(res.files.get(SERVER_PATH)).toContain("TriggerClientEvent('vorp:TipRight', src, 'Enjoy the breadnow', 4000)");
  });
});

describe('parseSqlTables', () => {
  it('reads columns, types, defaults and the primary key', () => {
    const sql = `CREATE TABLE IF NOT EXISTS \`bank_accounts\` (
  \`id\` INT(11) NOT NULL AUTO_INCREMENT,
  \`char_id\` VARCHAR(64) NOT NULL,
  \`owner_name\` VARCHAR(100) DEFAULT NULL,
  \`balance\` DECIMAL(10,2) NOT NULL DEFAULT 0.00,
  \`frozen\` TINYINT(1) NOT NULL DEFAULT 0,
  \`meta\` LONGTEXT,
  \`opened_at\` DATETIME DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (\`id\`),
  KEY \`char_idx\` (\`char_id\`)
) ENGINE=InnoDB;`;
    const [t] = parseSqlTables(sql);
    expect(t.name).toBe('bank_accounts');
    expect(t.fromSource).toBe(true);
    expect(t.columns.map((c) => [c.name, c.type])).toEqual([
      ['id', 'INT'],
      ['char_id', 'VARCHAR(64)'],
      ['owner_name', 'VARCHAR(128)'],
      ['balance', 'DECIMAL(10,2)'],
      ['frozen', 'BOOLEAN'],
      ['meta', 'TEXT'],
      ['opened_at', 'TIMESTAMP'],
    ]);
    const id = t.columns[0];
    expect(id).toMatchObject({ primary: true, autoInc: true, notNull: true });
    expect(t.columns[3].defaultVal).toBe('0.00');
    expect(t.columns.filter((c) => c.primary).map((c) => c.name)).toEqual(['id']);
  });

  it('reads back every column of the SQL Scout itself writes', () => {
    const tables = parseSqlTables(compileSqlSchema(DEFAULT_SQL_TABLES));
    expect(tables.map((t) => t.name)).toEqual(DEFAULT_SQL_TABLES.map((t) => t.name));
    tables.forEach((t, i) => {
      expect(t.columns.map((c) => [c.name, c.type, Boolean(c.primary)])).toEqual(
        DEFAULT_SQL_TABLES[i].columns.map((c) => [c.name, c.type, Boolean(c.primary)])
      );
    });
  });

  it('reads a table from a Lua long string and lists each table once', () => {
    const lua = `MySQL.ready(function()
    MySQL.query([[CREATE TABLE IF NOT EXISTS stashes (id INT NOT NULL, items JSON)]])
    MySQL.query([[CREATE TABLE IF NOT EXISTS stashes (id INT NOT NULL, items JSON)]])
end)`;
    const tables = parseSqlTables(lua);
    expect(tables).toHaveLength(1);
    expect(tables[0].columns.map((c) => c.type)).toEqual(['INT', 'JSON']);
  });
});
