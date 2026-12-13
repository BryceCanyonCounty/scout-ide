import type { ResourcePartId } from '@/composables/useResourceProject'
import type { Framework, Interaction, Product } from './interaction'
import type { PlayResult } from './play'

export type ActivitySide = 'client' | 'server'
type Area = 'Player' | 'Interface' | 'Server' | 'Inventory' | 'Storage' | 'Feather' | 'Client'
type RouteStep = {
  stage: string
  side: Area
  label: string
  link: ResourcePartId
}

export const anchors: Record<string, string> = {
  menu: 'local function openMenu()',
  submit: 'submit=function(id)',
  receive: "trace(id,'receive'",
  validate: "trace(id,'validate'",
  journal: "trace(id,'journal'",
  charge: 'local charge=',
  reward: 'local charge=',
  grant: "trace(id,'grant'",
  refund: 'local refund=',
  receipt: 'local function commitReceipt',
  response: 'local function respond(result)',
  reply: 'local function reply(result)',
  replay: "trace(id,'replay'",
  quote: "local r=call('shops.quote.v1'",
  match: 'if q.itemName~=',
  checkout: "local result=call('shops.purchase.v1'",
  pickup: "trace(id,'pickup'",
  lease: "trace(id,'lease'",
  enter: "trace('enter'",
  notice: "trace('notice'",
  materials: 'local used=itemDelta',
  restore: 'local restored=itemDelta',
  answer: "trace('answer'",
  recovery: "trace(order.id,'recovery'",
}

export function stageSource(stage: string, compiled: { clientLua: string; serverLua: string }, side?: string) {
  const anchor = anchors[stage]
  if (!anchor) return
  for (const target of ['client', 'server'] as const) {
    if (side && target !== side) continue
    const line =
      (target === 'client' ? compiled.clientLua : compiled.serverLua)
        .split('\n')
        .findIndex((s) => s.includes(anchor)) + 1
    if (line > 0) return { line, side: target }
  }
}

/** Used by the Overview and the local Scout explanation. Describes intent only. */
export function activityNarrative(d: Interaction, framework: Framework, p?: Product, destination?: string) {
  if (d.recipe === 'zone')
    return 'When a player enters the area, show a message once. Leave and return to see the message again.'
  if (!p) return 'Add a choice to finish this activity.'
  if (framework === 'feather' && d.recipe === 'shop')
    return `When a player chooses ${p.label}, check the offer matches $${p.price} for ${p.quantity} × ${p.item}. Feather Shops handles the payment and receipt.`
  return {
    shop: `When a player chooses ${p.label}, check their bag and cash, take $${p.price}, give ${p.quantity} × ${p.item} and keep a receipt.`,
    rental: `Rent ${p.label} for $${p.price} for ${d.minutes} minutes. Remove it when time runs out.`,
    delivery: `Collect a parcel here. Take it to ${destination || 'the drop-off'} to earn $${p.price}.`,
    dialogue: `When a player asks “${p.label}” show “${p.answer}”.`,
    craft: `Use ${d.units} × ${d.ingredient} and $${p.price} to make ${p.quantity} × ${p.item}.`,
  }[d.recipe]
}

export function activityPath(d: Interaction, fw: Framework, p?: Product) {
  const steps: RouteStep[] = []
  function step(stage: string, side: Area, label: string, link: ResourcePartId = 'logic') {
    steps.push({ stage, side, label, link })
  }
  if (d.recipe === 'zone') {
    step('enter', 'Player', 'Cross the boundary', 'map')
    step('notice', 'Client', 'Show the welcome message', 'overview')
    return { steps, failure: 'No message outside the area. Leave and return to see the message again.' }
  }
  if (d.recipe !== 'delivery') step('menu', 'Player', 'Open the menu', 'prompts')
  if (d.recipe === 'dialogue') {
    step('answer', 'Interface', 'Answer “' + (p?.label || 'the question') + '”', 'interface')
    return {
      steps,
      failure: 'The dialogue uses local answers. Closing the menu returns control to the player.',
    }
  }
  if (d.recipe === 'delivery') {
    step('submit', 'Player', 'Use the pickup or delivery prompt', 'prompts')
    step('pickup', 'Storage', 'Keep a record of the parcel', 'database')
  } else step('submit', 'Interface', 'Choose ' + (p?.label || 'an item'), 'interface')
  if (fw === 'feather') {
    step('quote', 'Feather', 'Request the configured offer', 'overview')
    step('match', 'Client', 'Compare the shop, item, quantity and price', 'interface')
    step('checkout', 'Feather', 'Submit the same quote and request ID', 'database')
    step('reply', 'Client', 'Receive the checkout response')
    return {
      steps,
      failure:
        'Missing or changed offers stop before payment. If the response is unclear, check the order in Feather Shops before trying again.',
    }
  }
  step('receive', 'Server', 'Receive the request')
  step('validate', 'Server', 'Check the location, access and availability', 'overview')
  step('journal', 'Storage', 'Record the order before changing the account', 'database')
  if (d.recipe === 'craft') step('materials', 'Inventory', 'Use the required ingredients', 'overview')
  if (d.recipe === 'delivery') step('reward', 'Server', 'Pay for a completed delivery')
  else step('charge', 'Server', p?.price ? 'Check funds and take payment' : 'Check the wallet without a fee')
  if (d.recipe === 'rental') step('lease', 'Storage', 'Save the rental expiry', 'database')
  if (d.recipe === 'shop' || d.recipe === 'craft') step('grant', 'Inventory', 'Give the selected item')
  step('receipt', 'Storage', 'Keep a receipt', 'database')
  step('response', 'Server', 'Return the decision')
  if (d.recipe === 'shop') step('reply', 'Client', 'Receive the result', 'interface')
  const failure = {
    shop: 'Low funds, a full bag or no stock stop the payment. A rejected grant triggers a refund. An uncertain result blocks another payment until reviewed.',
    delivery:
      'The server checks the drop-off and saved parcel before paying. Repeating the same request returns the previous decision.',
    rental:
      'An active rental returns its remaining time. A player cannot start a second rental until the first expires.',
    craft:
      'Missing materials stop crafting. If the finished item is rejected, the script tries to refund the fee and return the ingredients. Check any uncertain account change.',
  }[d.recipe]
  return { steps, failure }
}

export function stageResults(result: PlayResult | undefined, resource: string, revision: string) {
  const codes = new Map<string, string[]>()
  for (const event of result?.result.evidence?.observations ?? []) {
    if (event.kind !== 'local' || event.name !== resource + ':scout:trace') continue
    const row = event.args[0] as
      | { resource?: string; stage?: string; code?: string; revision?: string }
      | undefined
    if (row?.resource !== resource || row.revision !== revision || !row.stage || typeof row.code !== 'string')
      continue
    const list = codes.get(row.stage) ?? []
    if (!list.includes(row.code)) list.push(row.code)
    codes.set(row.stage, list)
  }
  return codes
}
