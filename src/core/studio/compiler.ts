import { drivers } from './drivers'
import recovery from './runtime/recovery.lua?raw'
import accounts from './runtime/accounts.lua?raw'
import purchase from './runtime/purchase.lua?raw'
import feather from './runtime/feather.lua?raw'
import activity from './runtime/activity.lua?raw'
import menu from './runtime/menu.html?raw'
import { revision } from './literals'
import { escapeLuaString } from '@/components/map/mapStudioModel'
import {
  resolveInteraction,
  validateInteraction,
  type InteractionInput,
  type Interaction,
  type Location,
} from './interaction'

export function luaData(value: unknown, level = 0): string {
  if (typeof value === 'number' && Number.isFinite(value)) return String(value)
  if (typeof value === 'string') return "'" + escapeLuaString(value) + "'"
  if (typeof value === 'boolean') return String(value)
  if (!value || typeof value !== 'object') return 'nil'
  const margin = '    '.repeat(level)
  const list = Object.entries(value)
    .filter(([, v]) => v !== null && v !== undefined)
    .map(([k, v]) => (Array.isArray(value) ? '' : "['" + escapeLuaString(k) + "'] = ") + luaData(v, level + 1))
  return list.length
    ? '{\n' + list.map((line) => margin + '    ' + line + ',').join('\n') + '\n' + margin + '}'
    : '{}'
}
export function menuPage(d: Interaction) {
  const { appearance, recipe, callback } = d
  const l = [1, 3, 5]
    .map((i) => parseInt(appearance.accent.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
  const ink = 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2] > 0.179 ? '#000' : '#fff'
  return menu.replace('/*SCOUT_MENU*/', () =>
    JSON.stringify({ appearance, recipe, callback, ink }).replace(/</g, '\\u003c')
  )
}
const deps = {
  vorp: ['vorp_core', 'vorp_inventory'],
  bcc: ['vorp_core', 'vorp_inventory', 'bcc-utils'],
  rsg: ['rsg-core', 'rsg-inventory'],
  feather: ['feather-core', 'feather-shops'],
  standalone: [],
}
export function receiptSchema(table: string) {
  return `-- Review on a copy before installation. Run once before enabling the resource.
CREATE TABLE IF NOT EXISTS ${table} (
  id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
  purchase_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  customer VARCHAR(128) NOT NULL,
  product VARCHAR(64) NOT NULL,
  item VARCHAR(64) NOT NULL,
  quantity INT UNSIGNED NOT NULL,
  amount INT UNSIGNED NOT NULL,
  balance DECIMAL(16,2) NOT NULL,
  state VARCHAR(24) NOT NULL,
  created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
  UNIQUE KEY one_purchase (customer, purchase_id),
  INDEX recovery_queue (state,created_at)
);
-- Rollback after disabling this resource. Keep payment evidence.
-- RENAME TABLE ${table} TO ${table}_archive;
`
}
const position = (p?: Location) =>
  p && { id: p.id, label: p.label, x: p.x, y: p.y, z: p.z, heading: p.heading, radius: p.radius ?? 2.5 }
export function compileInteraction(input: InteractionInput) {
  const { design: d, resource, driver, framework } = input
  const { location, destination, prompt } = resolveInteraction(input)
  const billable = ['shop', 'rental', 'delivery', 'craft'].includes(d.recipe)
  const sql = billable && framework !== 'feather' && d.receipt === 'sql'
  const tableName =
    'scout_' +
    resource.replace(/\W/g, '_').slice(0, 26) +
    '_' +
    d.id.replace(/\W/g, '').slice(0, 10) +
    '_orders'
  const errors = validateInteraction(input)
  const account =
    d.adapter && input.adapterResource && /^[\w-]{1,64}$/.test(input.adapterResource)
      ? input.adapterResource
      : undefined
  const config = {
    ...d,
    adapter: account,
    tests: undefined,
    appearance: undefined,
    framework,
    driver,
    resource,
    tableName,
    location: position(location),
    destination: position(destination),
    input: {
      label: prompt?.label,
      control: Number(prompt?.controlHash),
      hold: prompt?.mode === 'hold',
      ms: prompt?.holdMs,
    },
  }
  const rev = revision(
    JSON.stringify([config, d.appearance, activity, purchase, accounts, recovery, feather, menu])
  )
  const configLua =
    '-- Catalog, place and input shared by both sides.\nScoutActivity = ' +
    luaData({ ...config, revision: rev }) +
    '\nScoutActivity.byId = {}\nfor _, product in ipairs(ScoutActivity.products) do ScoutActivity.byId[product.id] = product end\n'
  const dependencies = [
    ...(billable ? (account ? [account] : deps[framework]) : []),
    ...(sql ? [drivers[driver].resource] : []),
  ]
  const clientLua = activity.replace('-- FEATHER_CHECKOUT', () => (framework === 'feather' ? feather : ''))
  const serverLua = !billable
    ? '-- This local interaction does not change player accounts.'
    : framework === 'feather'
      ? '-- Requires matching Feather Shops offers. The shops.purchase.v1 service owns the server transaction.'
      : purchase.replace('-- ACCOUNT_ADAPTER', () => accounts).replace('-- RECEIPT_RECOVERY', () => recovery)
  return {
    configLua,
    clientLua,
    serverLua,
    html: menuPage(d),
    sql: sql ? receiptSchema(tableName) : '',
    tableName,
    dependencies,
    errors,
    revision: rev,
  }
}
