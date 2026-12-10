import { describe, expect, it } from 'vitest';
import {
  DEFAULT_SQL_TABLES,
  FLOW_NODE_CATALOG,
  FLOW_TEMPLATES,
  compileFlowToLua,
  compileServerDbLua,
  compileSqlSchema,
  createFlowNode,
  type FlowNode,
  type FlowNodeKind,
} from './flowModel';

/** A step of `kind` with some settings changed. */
function step(kind: FlowNodeKind, config: Record<string, string> = {}): FlowNode {
  const n = createFlowNode(kind);
  n.config = { ...n.config, ...config };
  return n;
}

describe('createFlowNode', () => {
  it('copies the catalog defaults instead of sharing them', () => {
    const a = createFlowNode('fw_money');
    a.config.amount = '999';
    const def = FLOW_NODE_CATALOG.find((c) => c.kind === 'fw_money')!;
    expect(def.defaultConfig.amount).toBe('25');
    expect(createFlowNode('fw_money').config.amount).toBe('25');
  });

  it('gives every step its own id', () => {
    const ids = new Set(Array.from({ length: 50 }, () => createFlowNode('act_notify').id));
    expect(ids.size).toBe(50);
  });
});

describe('compileSqlSchema', () => {
  it('says there is nothing to create when there are no tables', () => {
    expect(compileSqlSchema([])).toMatch(/^-- No tables yet/);
  });

  it('writes columns, defaults and the primary key', () => {
    const sql = compileSqlSchema(DEFAULT_SQL_TABLES);
    expect(sql).toContain('CREATE TABLE IF NOT EXISTS `scout_outfitter_orders` (');
    expect(sql).toContain('    `id` INT NOT NULL AUTO_INCREMENT');
    expect(sql).toContain('    `price` DECIMAL(10,2) NOT NULL DEFAULT 0.00');
    expect(sql).toContain('    `created_at` TIMESTAMP DEFAULT CURRENT_TIMESTAMP');
    expect(sql).toContain('    PRIMARY KEY (`id`)');
    expect(sql).toContain("`status` VARCHAR(64) NOT NULL DEFAULT 'active'");
    expect(sql.match(/CREATE TABLE/g)).toHaveLength(2);
    expect(sql.match(/ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;/g)).toHaveLength(2);
  });
});

describe('compileServerDbLua', () => {
  it('uses MySQL.prepare / MySQL.insert with placeholders for oxmysql', () => {
    const lua = compileServerDbLua(DEFAULT_SQL_TABLES, 'oxmysql');
    expect(lua).toContain("-- Make sure '@oxmysql/lib/MySQL.lua' is listed");
    expect(lua).toContain('function DB.GetScoutOutfitterOrders(char_id)');
    expect(lua).toContain('MySQL.prepare.await([[SELECT * FROM `scout_outfitter_orders` WHERE `char_id` = ?]], { char_id })');
    // Auto-increment and timestamp columns are filled in by the database, not passed in.
    expect(lua).toContain('function DB.InsertScoutOutfitterOrders(char_id, item_name, price)');
    expect(lua).toContain(
      'MySQL.insert.await([[INSERT INTO `scout_outfitter_orders` (`char_id`, `item_name`, `price`) VALUES (?, ?, ?)]], { char_id, item_name, price })'
    );
    expect(lua).not.toContain('FeatherSQL');
    expect(lua.endsWith('return DB\n')).toBe(true);
  });

  it('uses FeatherSQL calls for feathersql', () => {
    const lua = compileServerDbLua(DEFAULT_SQL_TABLES, 'feathersql');
    expect(lua).toContain("local FeatherSQL = exports['feather-sql']");
    expect(lua).toContain('FeatherSQL:query([[SELECT * FROM `scout_bounties` WHERE `char_id` = ?]], { char_id })');
    expect(lua).toContain('FeatherSQL:insert([[INSERT INTO `scout_bounties`');
    expect(lua).not.toContain('MySQL.');
  });
});

describe('compileFlowToLua', () => {
  it('cleans the resource name and falls back when nothing is left', () => {
    const named = compileFlowToLua([step('trigger_command', { serverEvent: '' })], 'feather', 'oxmysql', 'my shop!');
    expect(named.clientLua).toContain('-- Client logic for myshop.');
    expect(named.serverLua).toContain("RegisterNetEvent('myshop:flow:run', function(data)");

    const empty = compileFlowToLua([], 'feather', 'oxmysql', '!!!');
    expect(empty.serverLua).toContain("RegisterNetEvent('scout_flow:flow:run'");
  });

  it('wires an interface button to the server event and back', () => {
    const { clientLua, serverLua } = compileFlowToLua([step('trigger_nui'), step('act_nui')], 'feather', 'oxmysql', 'shop');
    expect(clientLua).toContain("RegisterNUICallback('selectItem', function(data, cb)");
    expect(clientLua).toContain("    TriggerServerEvent('scout:flow:selectItem', data)");
    expect(clientLua).toContain("RegisterNetEvent('scout:flow:selectItem:response', function(payload)");
    expect(clientLua).toContain("SendNUIMessage({ action = 'open', message = payload.message or 'Purchase complete!', rows = payload.rows })");
    expect(serverLua).toContain("RegisterNetEvent('scout:flow:selectItem', function(data)");
    expect(serverLua).toContain("    TriggerClientEvent('scout:flow:selectItem:response', src, response)");
  });

  it('registers the server handler under the event name a "client event" trigger names', () => {
    const { serverLua, clientLua } = compileFlowToLua(
      [step('trigger_netevent', { eventName: 'shop:buy' }), step('act_notify')],
      'feather',
      'oxmysql',
      'shop'
    );
    expect(serverLua).toContain("RegisterNetEvent('shop:buy', function(data)");
    expect(serverLua).toContain("TriggerClientEvent('shop:buy:response', src, response)");
    expect(clientLua).toContain("RegisterNetEvent('shop:buy:response'");
  });

  it('keeps typed names from breaking out of Lua strings', () => {
    const { clientLua, serverLua } = compileFlowToLua(
      [
        step('trigger_nui', { callbackName: "x'); os.exit() --", serverEvent: "evil'event" }),
        step('fw_item', { item: "bread'); os.exit() --" }),
        step('act_notify', { message: "It's done\nnow" }),
      ],
      'vorp',
      'oxmysql',
      'shop'
    );
    expect(clientLua).toContain("RegisterNUICallback('xos.exit--', function(data, cb)");
    expect(clientLua).toContain("TriggerServerEvent('evilevent', data)");
    expect(clientLua).toContain("payload.message or 'It\\'s done\\nnow'");
    expect(serverLua).toContain("exports.vorp_inventory:addItem(src, 'bread\\'); os.exit() --', 1)");
  });

  it('writes a hold prompt with safe fallbacks for bad settings', () => {
    const good = compileFlowToLua(
      [step('trigger_prompt', { coords: '1, 2.5, -3', distance: '4', controlHash: '0xCEFD9220', label: 'Open' })],
      'feather',
      'oxmysql',
      'shop'
    ).clientLua;
    expect(good).toContain('local PROMPT_COORDS = vector3(1, 2.5, -3)');
    expect(good).toContain('        if dist < 4 then');
    expect(good).toContain("RegisterPrompt('Open', 0xCEFD9220, 1, 1, true, 'hold'");

    const bad = compileFlowToLua(
      [step('trigger_prompt', { coords: 'a, b', distance: 'far', controlHash: 'G); os.exit(', label: '' })],
      'feather',
      'oxmysql',
      'shop'
    ).clientLua;
    expect(bad).toContain('local PROMPT_COORDS = vector3(-365.4, 791.2, 116.1)');
    expect(bad).toContain('        if dist < 2.5 then');
    expect(bad).toContain("RegisterPrompt('Interact', 0x760A9C6F,");
  });

  it('cleans a chat command name', () => {
    const { clientLua } = compileFlowToLua([step('trigger_command', { command: 'my cmd!' })], 'feather', 'oxmysql', 'shop');
    expect(clientLua).toContain("RegisterCommand('mycmd', function()");
  });

  it('writes VORP calls for session, money, items, job and notify', () => {
    const { clientLua, serverLua } = compileFlowToLua(
      [
        step('trigger_command'),
        step('fw_session', { requireJob: 'sheriff' }),
        step('fw_money', { mode: 'remove', currency: 'cash', amount: '-25' }),
        step('fw_money', { mode: 'add', currency: 'gold', amount: '10' }),
        step('fw_item', { mode: 'remove', item: 'bread', count: '2.7' }),
        step('act_notify'),
      ],
      'vorp',
      'oxmysql',
      'shop'
    );
    expect(serverLua).toContain('local VORPcore = exports.vorp_core:GetCore()');
    expect(serverLua).toContain('    local charId = tostring(character.charIdentifier)');
    expect(serverLua).toContain("    if character.job ~= 'sheriff' then return end");
    // A negative amount is still a charge of 25, never a payment.
    expect(serverLua).toContain('    if character.money < 25 then return end');
    expect(serverLua).toContain('    character.removeCurrency(0, 25)');
    expect(serverLua).toContain('    character.addCurrency(1, 10)');
    expect(serverLua).toContain("    exports.vorp_inventory:subItem(src, 'bread', 2)");
    expect(clientLua).toContain("TriggerEvent('vorp:TipRight', payload.message or 'Item added to your satchel!', 4000)");
  });

  it('writes RSG calls that stop when the player cannot pay', () => {
    const { serverLua } = compileFlowToLua(
      [step('trigger_command'), step('fw_session', { requireJob: 'doctor' }), step('fw_money'), step('fw_item', { mode: 'remove' })],
      'rsg',
      'oxmysql',
      'shop'
    );
    expect(serverLua).toContain("local RSGCore = exports['rsg-core']:GetCoreObject()");
    expect(serverLua).toContain("    if player.PlayerData.job.name ~= 'doctor' then return end");
    expect(serverLua).toContain("    if not player.Functions.RemoveMoney('cash', 25, 'shop') then return end");
    expect(serverLua).toContain("    if not exports['rsg-inventory']:RemoveItem(src, 'saddlebag', 1, nil, 'shop') then return end");
  });

  it('writes Feather economy calls in cents with the setup the server needs', () => {
    const { serverLua } = compileFlowToLua(
      [
        step('trigger_command'),
        step('fw_session', { requireJob: 'Sheriff Dept' }),
        step('fw_money', { mode: 'remove', amount: '25' }),
        step('fw_money', { mode: 'add', currency: 'gold', amount: '1.5' }),
        step('fw_item'),
      ],
      'feather',
      'oxmysql',
      'My_Shop'
    );
    expect(serverLua).toContain("    local session = exports['feather-core']:RequireSession(src)");
    expect(serverLua).toContain("Config.Access.trustedTransactors['My_Shop'] = true");
    expect(serverLua).toContain("Config.IssueReasons['My_Shop'] = { ['my_shop.reward'] = true }");
    expect(serverLua).toContain("--   feather-jobs, config.lua: Config.Access.trustedReaders['My_Shop'] = true");
    expect(serverLua).toContain("jobKey = 'sheriff_dept'");
    expect(serverLua).toContain("currency = 'dollars', amount = 2500,");
    expect(serverLua).toContain("reasonCode = 'my_shop.fee'");
    expect(serverLua).toContain("currency = 'gold', amount = 150,");
    expect(serverLua).toContain("exports['feather-economy']:Issue({");
    expect(serverLua).toContain("local FeatherInventory = exports['feather-inventory'].initiate()");
    expect(serverLua).toContain("    if not succeeded(FeatherInventory.Items.GrantItem('saddlebag', 1, src)) then return end");
    // Local names must be unique per money step, or the second step would overwrite the first.
    expect(serverLua).toContain('local cashTakenWallet');
    expect(serverLua).toContain('local goldGivenWallet');
  });

  it('leaves the Feather helpers out when nothing needs them', () => {
    const { serverLua } = compileFlowToLua([step('trigger_command'), step('db_select')], 'feather', 'oxmysql', 'shop');
    expect(serverLua).not.toContain('local function succeeded');
    expect(serverLua).not.toContain('Before this works');
  });

  it('writes TODOs instead of guessing for a framework it has no calls for', () => {
    const { serverLua } = compileFlowToLua(
      [step('trigger_command'), step('fw_session', { requireJob: 'law' }), step('fw_money'), step('fw_item')],
      'bcc',
      'oxmysql',
      'shop'
    );
    expect(serverLua).toContain("    local charId = GetPlayerIdentifierByType(src, 'license') or tostring(src)");
    expect(serverLua).toContain("    -- TODO: only let players with the job 'law' continue.");
    expect(serverLua).toContain('    -- TODO: take 25 cash from the character (charId).');
    expect(serverLua).toContain("    -- TODO: give 1 x 'saddlebag' to the player.");
  });

  it('writes database steps with cleaned names and parameters', () => {
    const { serverLua } = compileFlowToLua(
      [
        step('trigger_command'),
        step('db_select', { table: 'orders; DROP TABLE users', whereCol: 'char_id', limit: 'abc' }),
        step('db_insert', { table: 'orders', columns: 'char_id, item name!, price' }),
        step('db_update', { table: 'orders', setCol: 'status', setVal: "it's done", whereCol: 'char_id' }),
      ],
      'feather',
      'oxmysql',
      'shop'
    );
    expect(serverLua).toContain(
      '    response.rows = MySQL.prepare.await([[SELECT * FROM `ordersDROPTABLEusers` WHERE `char_id` = ? LIMIT 20]], { charId })'
    );
    expect(serverLua).toContain(
      "    response.insertId = MySQL.insert.await([[INSERT INTO `orders` (`char_id`, `itemname`, `price`) VALUES (?, ?, ?)]], { charId, data.itemname or 'itemname', data.price or 'price' })"
    );
    expect(serverLua).toContain("    MySQL.update.await([[UPDATE `orders` SET `status` = ? WHERE `char_id` = ?]], { 'it\\'s done', charId })");
  });

  it('uses FeatherSQL for database steps when chosen', () => {
    const { serverLua } = compileFlowToLua([step('trigger_command'), step('db_select', { limit: '0' })], 'vorp', 'feathersql', 'shop');
    expect(serverLua).toContain("local FeatherSQL = exports['feather-sql']");
    expect(serverLua).toContain('FeatherSQL:query([[SELECT * FROM `scout_outfitter_orders` WHERE `char_id` = ? LIMIT 1]], { charId })');
    expect(serverLua).toContain('Database library: FeatherSQL');
  });

  it('writes a blip with a corrected icon name and removes it when the resource stops', () => {
    const withLabel = compileFlowToLua([step('act_blip', { sprite: 'blip_bank', label: "Doc's" })], 'feather', 'oxmysql', 'shop').clientLua;
    expect(withLabel).toContain('    SetBlipSprite(blip, `blip_proc_bank`, true)');
    expect(withLabel).toContain("    Citizen.InvokeNative(0x9CB1A1623062F402, blip, 'Doc\\'s')");
    expect(withLabel).toContain('    activeBlips[#activeBlips + 1] = blip');
    expect(withLabel).toContain('if DoesBlipExist(b) then RemoveBlip(b) end');

    const noLabel = compileFlowToLua([step('act_blip', { label: '  ', sprite: '' })], 'feather', 'oxmysql', 'shop').clientLua;
    expect(noLabel).not.toContain('0x9CB1A1623062F402');
    expect(noLabel).toContain('SetBlipSprite(blip, `blip_proc_bounty_poster`, true)');
  });

  it.each(FLOW_TEMPLATES.map((t) => [t.id, t] as const))('compiles the %s template for every framework', (_id, tpl) => {
    const { nodes } = tpl.build();
    for (const fw of ['feather', 'vorp', 'rsg', 'bcc'] as const) {
      const { clientLua, serverLua } = compileFlowToLua(nodes, fw, 'oxmysql', 'shop');
      expect(serverLua.match(/^RegisterNetEvent\(/gm)).toHaveLength(1);
      expect(clientLua.match(/^RegisterNetEvent\(/gm)).toHaveLength(1);
      expect(serverLua).not.toMatch(/undefined|NaN|\[object Object\]/);
      expect(clientLua).not.toMatch(/undefined|NaN|\[object Object\]/);
    }
  });
});
