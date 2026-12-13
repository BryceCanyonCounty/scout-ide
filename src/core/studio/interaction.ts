import type { DbDriver } from './drivers'
import type { MapFeature, BlipItem } from '@/components/map/mapStudioModel'
import type { PromptItem } from '@/composables/useResourceProject'

export type Framework = 'standalone' | 'vorp' | 'bcc' | 'rsg' | 'feather'
export type Recipe = 'shop' | 'rental' | 'delivery' | 'zone' | 'craft' | 'dialogue'
export const recipes: { id: Recipe; label: string; description: string }[] = [
  { id: 'shop', label: 'Shop', description: 'Sell items, check funds and keep receipts.' },
  { id: 'rental', label: 'Stable rental', description: 'Rent a horse for a limited time.' },
  {
    id: 'delivery',
    label: 'Delivery job',
    description: 'Pick up a parcel and earn a reward at the destination.',
  },
  { id: 'zone', label: 'Welcome zone', description: 'Show a message when a player enters an area.' },
  { id: 'craft', label: 'Crafting bench', description: 'Trade materials for a finished item.' },
  { id: 'dialogue', label: 'Conversation', description: 'Let a player ask a character questions.' },
]
export interface Product {
  id: string
  label: string
  item: string
  price: number
  quantity: number
  stock: number | null
  offerId?: string
  answer?: string
}
export interface Interaction {
  version: 1
  id: string
  recipe: Recipe
  adapter?: string
  title: string
  locationId: string
  destinationId?: string
  promptId: string
  callback: string
  products: Product[]
  hours: { open: number; close: number }
  role: string
  receipt: 'local' | 'sql'
  startingCash: number
  shopId: string
  message: string
  minutes: number
  ingredient: string
  units: number
  appearance: {
    anchor: 'left' | 'center' | 'right'
    accent: string
    lang: 'en' | 'es' | 'fr'
    width: number
    safe: number
    button: string
  }
  tests: string[]
}
export type Location = Pick<BlipItem, 'id' | 'label' | 'x' | 'y' | 'z' | 'heading' | 'radius'>
export interface InteractionInput {
  design: Interaction
  adapterResource?: string
  framework: Framework
  driver: DbDriver
  resource: string
  points: MapFeature[]
  prompts: PromptItem[]
}
export const cases = [
  ['exact', 'Exact cash'],
  ['above', 'One dollar extra'],
  ['low', 'Too little cash'],
  ['full', 'Full bag'],
  ['sold', 'Sold out'],
  ['duplicate', 'Same request twice'],
  ['two', 'Two intentional orders'],
  ['grant', 'Rejected grant'],
  ['throw', 'Grant threw an error'],
  ['receipt', 'Receipt write failed'],
  ['storage', 'Storage unavailable'],
  ['disconnect', 'Lost connection'],
  ['invalid', 'Unknown item'],
  ['far', 'Too far away'],
  ['closed', 'After hours'],
  ['recovery', 'Refund needs help'],
  ['forged', 'Fake price and quantity'],
  ['retry', 'Retry after restart'],
  ['queue', 'Interrupt and retry the receipt'],
  ['role', 'Wrong job'],
  ['talk', 'Ask a question'],
  ['enter', 'Step inside'],
  ['outside', 'Stay outside'],
  ['pickup', 'Pick up and deliver'],
  ['reconnect', 'Return with a parcel'],
  ['lease', 'Rent and reconnect'],
  ['expire', 'Expired rental'],
  ['make', 'Craft an item'],
  ['materials', 'Missing ingredient'],
  ['restore', 'Failed craft and refund'],
  ['offer', 'Matching offer'],
  ['changed', 'Offer changed'],
  ['setup', 'Missing offer'],
] as const
export type CaseId = (typeof cases)[number][0]
export const isMenu = (recipe: Recipe) => ['shop', 'rental', 'craft', 'dialogue'].includes(recipe)
export const uuid = () => globalThis.crypto.randomUUID()
export function newProduct(label: string, item: string, price: number): Product {
  return { id: uuid(), label, item, price, quantity: 1, stock: null }
}
export function createRecipe(recipe: Recipe = 'shop') {
  const title = {
    shop: 'Valentine Bakery',
    rental: 'Trail Stable',
    zone: 'Welcome to Valentine',
    delivery: 'Parcel delivery',
    craft: 'The workshop',
    dialogue: 'Town guide',
  }[recipe]
  const point: BlipItem = {
    id: uuid(),
    kind: 'blip',
    role: 'location',
    label: title,
    sprite: 'blip_shop_store',
    color: '#e8a277',
    x: -324.72,
    y: 803.2,
    z: 117.88,
    heading: 0,
    radius: recipe === 'zone' ? 8 : 2.5,
  }
  const points = [point]
  if (recipe === 'delivery')
    points.push({ ...point, id: uuid(), label: 'Parcel drop-off', x: -178.11, y: 627.75, z: 114.08 })
  const label = {
    shop: 'Browse goods',
    rental: 'Rent a horse',
    zone: 'Read message',
    delivery: 'Pick up or deliver',
    craft: 'Craft an item',
    dialogue: 'Talk',
  }[recipe]
  const prompt: PromptItem = {
    id: uuid(),
    label,
    keyHint: 'G',
    controlName: 'INPUT_INTERACT_OPTION1',
    controlHash: '0x760A9C6F',
    holdMs: 850,
    mode: 'hold',
    locationId: point.id,
    action: isMenu(recipe) ? 'menu' : 'job',
  }
  const products =
    recipe === 'shop'
      ? [
          newProduct('Bread', 'bread', 5),
          newProduct('Coffee', 'coffee', 2),
          newProduct('Lantern oil', 'lantern_oil', 8),
        ]
      : recipe === 'rental'
        ? [newProduct('Bay Morgan', 'a_c_horse_morgan_bay', 10)]
        : recipe === 'delivery'
          ? [newProduct('Delivered parcel', 'parcel', 15)]
          : recipe === 'craft'
            ? [newProduct('Loaf of bread', 'bread', 0)]
            : recipe === 'dialogue'
              ? [
                  {
                    ...newProduct('Where is the market?', 'market', 0),
                    answer: 'Follow the main street past the hotel.',
                  },
                ]
              : []
  const design: Interaction = {
    version: 1,
    id: uuid(),
    recipe,
    title,
    locationId: point.id,
    destinationId: points[1]?.id,
    promptId: prompt.id,
    callback: 'selectItem',
    products,
    hours: { open: 0, close: 0 },
    role: '',
    receipt: 'local',
    startingCash: 50,
    shopId: '',
    minutes: 10,
    message: 'Welcome to Valentine. Enjoy your stay!',
    ingredient: 'flour',
    units: 2,
    appearance: { anchor: 'center', accent: '#ed9c7c', lang: 'en', width: 440, safe: 5, button: '' },
    tests: {
      shop: ['exact', 'low', 'full', 'duplicate', 'receipt', 'queue', 'offer', 'changed'],
      rental: ['lease', 'expire'],
      zone: ['enter', 'outside'],
      dialogue: ['talk'],
      delivery: ['pickup', 'reconnect'],
      craft: ['make', 'materials', 'restore'],
    }[recipe],
  }
  return { design, points, prompt }
}
const validId = (v: string) => typeof v === 'string' && /^[\w-]{1,64}$/.test(v)
const integer = (n: number, min = 0, max = 1000000) => Number.isSafeInteger(n) && n >= min && n <= max
/** Reject malformed designs before binding form fields or generating code.
 * A number input can be empty while the user is typing in a recovered draft.
 * Range and completeness are checked by validateInteraction before export.
 */
export function isInteraction(v: unknown): v is Interaction {
  if (!v || typeof v !== 'object') return false
  const d = v as Interaction
  const optional = (s: unknown) => s === undefined || typeof s === 'string'
  const numeric = (n: unknown) => n === '' || Number.isFinite(n)
  return (
    d.version === 1 &&
    validId(d.id) &&
    recipes.some((r) => r.id === d.recipe) &&
    (d.adapter === undefined || (typeof d.adapter === 'string' && d.adapter.length < 240)) &&
    validId(d.locationId) &&
    validId(d.promptId) &&
    (d.destinationId === undefined || validId(d.destinationId)) &&
    ['sql', 'local'].includes(d.receipt) &&
    [d.callback, d.title, d.role, d.message, d.ingredient, d.shopId].every(
      (text) => typeof text === 'string'
    ) &&
    !!d.hours &&
    [d.hours.open, d.hours.close, d.startingCash, d.minutes, d.units].every(numeric) &&
    !!d.appearance &&
    ['left', 'center', 'right'].includes(d.appearance.anchor) &&
    ['en', 'es', 'fr'].includes(d.appearance.lang) &&
    typeof d.appearance.accent === 'string' &&
    typeof d.appearance.button === 'string' &&
    numeric(d.appearance.safe) &&
    numeric(d.appearance.width) &&
    Array.isArray(d.tests) &&
    d.tests.every((t) => typeof t === 'string') &&
    Array.isArray(d.products) &&
    d.products.length <= 100 &&
    d.products.every(
      (p) =>
        p &&
        typeof p === 'object' &&
        validId(p.id) &&
        typeof p.item === 'string' &&
        typeof p.label === 'string' &&
        optional(p.answer) &&
        optional(p.offerId) &&
        numeric(p.price) &&
        numeric(p.quantity) &&
        (p.stock === null || numeric(p.stock))
    )
  )
}
export function resolveInteraction(input: InteractionInput) {
  const { design: d, points, prompts } = input
  const location = points.find((p): p is BlipItem => p.kind === 'blip' && p.id === d.locationId)
  const destination = points.find((p): p is BlipItem => p.kind === 'blip' && p.id === d.destinationId)
  const prompt = prompts.find((p) => p.id === d.promptId)
  return { location, destination, prompt }
}

export function validateInteraction(input: InteractionInput) {
  const { design: d, framework } = input
  const { location, prompt, destination } = resolveInteraction(input)
  const errors: string[] = []
  if (!d.title.trim()) errors.push('Give the activity a name.')
  if (!location || (d.recipe === 'delivery' && !destination)) errors.push('Choose a location on the map.')
  for (const p of [location, destination]) {
    if (
      p &&
      (![p.x, p.y, p.z, p.heading].every(Number.isFinite) ||
        !Number.isFinite(p.radius ?? 2.5) ||
        (p.radius ?? 2.5) <= 0 ||
        (p.radius ?? 2.5) > 500)
    )
      errors.push('Set a valid position and a radius of up to 500 metres.')
  }
  if (
    d.recipe !== 'zone' &&
    (!prompt ||
      prompt.locationId !== d.locationId ||
      !/^0x[0-9a-f]{1,8}$/i.test(prompt.controlHash) ||
      Number(prompt.controlHash) === 0 ||
      (prompt.mode !== 'hold' && prompt.mode !== 'tap') ||
      (prompt.mode === 'hold' && !integer(prompt.holdMs, 100, 30000)))
  )
    errors.push('Connect a valid input to this place. Hold time is 100–30,000 ms.')
  if (!validId(d.callback) || ['close', 'ready', 'dismiss'].includes(d.callback))
    errors.push('Choose a unique menu callback name.')
  if (d.recipe !== 'zone' && !d.products.length) errors.push('Add at least one choice.')
  if (d.recipe === 'zone' && !d.message.trim()) errors.push('Enter a message for visitors.')
  if (d.recipe === 'delivery' && d.products.length !== 1)
    errors.push('A delivery takes one parcel to one destination.')
  if (
    d.recipe === 'delivery' &&
    location &&
    destination &&
    Math.hypot(location.x - destination.x, location.y - destination.y, location.z - destination.z) <=
      (location.radius ?? 2.5) + (destination.radius ?? 2.5) + 1.5
  )
    errors.push('Move the drop-off outside the pickup area.')
  if (d.recipe === 'craft' && d.products.some((p) => p.item === d.ingredient))
    errors.push('Choose an ingredient different from the finished item.')
  if (d.recipe === 'rental' && d.products.some((p) => p.quantity !== 1))
    errors.push('Rent one horse at a time.')
  if (d.products.length > 100) errors.push('A menu can have up to 100 choices.')
  if (new Set(d.products.map((p) => p.id)).size !== d.products.length)
    errors.push('Two choices share an ID. Duplicate one with a new ID.')
  for (const p of d.products) {
    if (
      !validId(p.id) ||
      !p.label.trim() ||
      !validId(p.item) ||
      !integer(p.price, ['shop', 'rental', 'delivery'].includes(d.recipe) ? 1 : 0) ||
      !integer(p.quantity, 1, 1000) ||
      !(p.stock === null || integer(p.stock))
    )
      errors.push(
        `Check ${p.label || 'the unnamed item'} · use an inventory name, whole prices and a positive quantity.`
      )
    if (d.recipe === 'dialogue' && !p.answer?.trim()) errors.push('Add a response to every question.')
  }
  if (!integer(d.hours.open, 0, 23) || !integer(d.hours.close, 0, 23))
    errors.push('Hours run from 0 through 23. Equal hours mean always open.')
  if (
    !integer(d.startingCash) ||
    !integer(d.minutes, 1, 1440) ||
    !integer(d.units, 1, 1000) ||
    !validId(d.ingredient)
  )
    errors.push('Check the starting money, rental duration and materials.')
  if (
    !/^#[a-f0-9]{6}$/i.test(d.appearance.accent) ||
    !integer(d.appearance.safe, 0, 20) ||
    !integer(d.appearance.width, 240, 960)
  )
    errors.push('Choose a valid color, width and screen margin.')
  if (d.role && !validId(d.role)) errors.push('Choose a valid job name.')
  if (d.adapter && (!input.adapterResource || !validId(input.adapterResource) || framework !== 'standalone'))
    errors.push(
      'This wallet adapter is unavailable. Enable the same plugin version for this folder or choose a player account explicitly.'
    )
  if (framework === 'standalone' && !d.adapter && d.role)
    errors.push('Job restrictions need a player framework.')
  if (framework === 'feather' && ['rental', 'craft', 'delivery'].includes(d.recipe))
    errors.push('Choose standalone, VORP or RSG for this activity. Feather Shops handles purchases only.')
  if (
    framework === 'feather' &&
    d.recipe === 'shop' &&
    (d.role || d.hours.open !== d.hours.close || d.products.some((p) => p.stock !== null))
  )
    errors.push('Set stock, hours and access in Feather Shops so its server can enforce them.')
  return errors
}

export { promptConflicts } from './controls'
