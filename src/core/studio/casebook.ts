import { scrubExample } from '@/core/agent/trainingExample'
import { revision } from './literals'
import type { Observation, Registration, RunScope, Step, TestAction } from './simulation'

export const outputTypes = {
  server: 'Send to server',
  client: 'Send to player',
  local: 'Local event',
  reply: 'Menu reply',
  print: 'Console line',
  state: 'Value in Lua',
  money: 'Cash call',
  inventory: 'Inventory call',
  call: 'Game function',
  native: 'Native call',
}
export type OutputType = keyof typeof outputTypes
export type InputField = {
  key: string
  type: 'text' | 'number' | 'boolean' | 'object'
  value: string
}

export function registrations(scope: RunScope) {
  const choices: Registration[] = []
  for (const side of scope.sides) {
    for (const o of side.observations) {
      if (
        o.kind !== 'register' ||
        !['command', 'event', 'nui'].includes(o.name) ||
        typeof o.args[0] !== 'string'
      )
        continue
      choices.push({ side: side.side, kind: o.name as Step['kind'], name: o.args[0] })
    }
  }
  return choices
}

// Only use actual outputs of this callback. Startup and registration evidence
// are retained separately so an earlier print cannot masquerade as success.
export function outputs(scope: RunScope): Observation[] {
  if (!scope.test) return []
  return scope.sides.flatMap((s) =>
    s.action_start == null
      ? []
      : s.observations.slice(s.action_start).filter((o) => Object.hasOwn(outputTypes, o.kind))
  )
}

export function followEvent(o: Observation): TestAction {
  if (o.kind !== 'server' && o.kind !== 'client') throw Error('Choose a network event.')
  if (o.kind === 'client' && ![1, -1].includes(Number(o.args[0]))) {
    throw Error('This message targets a different player. Choose a message for player 1 or everyone.')
  }
  const args = o.kind === 'client' ? o.args.slice(1) : o.args
  validateValues(args)
  return { side: o.kind, step: { kind: 'event', name: o.name, args, expect: [] } }
}

const unsafeKey = (s: string) => ['__proto__', 'prototype', 'constructor'].includes(s)
function validateValues(args: unknown): asserts args is unknown[] {
  if (!Array.isArray(args) || args.length > 64) throw Error('Enter a list with at most 64 values, such as [5].')
  let left = 512
  function validate(value: unknown, depth: number) {
    if (depth > 8 || --left < 0) throw Error('Use smaller values with up to eight nested levels.')
    if (typeof value === 'number' && (!Number.isFinite(value) || Math.abs(value) > Number.MAX_SAFE_INTEGER)) {
      throw Error('Use a finite number within the safe range.')
    }
    if (value == null) throw Error('Use a value instead of null. Remove unused fields.')
    if (typeof value === 'object') {
      for (const [k, v] of Object.entries(value)) {
        if (unsafeKey(k)) throw Error('Reserved field name.')
        validate(v, depth + 1)
      }
    }
  }
  args.forEach((v) => validate(v, 0))
  if (JSON.stringify(args).length > 8000) throw Error('Use fewer than 8,000 characters for this test.')
}

export function readValues(raw: string) {
  let values: unknown
  try {
    values = raw.trim() ? JSON.parse(raw) : []
  } catch {
    throw Error('Enter a JSON list, such as [5] or ["bread", 1].')
  }
  validateValues(values)
  return values
}

export function toFields(args: unknown[], nui = false): InputField[] {
  const fields = nui ? Object.entries(args[0] ?? {}) : args.map((a, i) => [String(i), a] as const)
  return fields.map(([key, value]) => ({
    key: nui ? key : '',
    type:
      typeof value === 'number'
        ? 'number'
        : typeof value === 'boolean'
          ? 'boolean'
          : typeof value === 'object'
            ? 'object'
            : 'text',
    value: typeof value === 'object' ? JSON.stringify(value) : String(value),
  }))
}

export type ValueEntry = { raw: boolean; text: string; fields: InputField[] }

export function entry(args: unknown[] = [], nui = false): ValueEntry {
  return { raw: false, text: JSON.stringify(args), fields: toFields(args, nui) }
}

export function inputValues(input: ValueEntry, nui = false) {
  return input.raw ? readValues(input.text) : fieldValues(input.fields, nui)
}

export function fieldValues(fields: InputField[], nui = false) {
  const payload: Record<string, unknown> = Object.create(null)
  const args = fields.map((field) => {
    let v: unknown = field.value
    switch (field.type) {
      case 'number':
        if (!field.value.trim()) throw Error('Enter a number.')
        v = Number(field.value)
        break
      case 'boolean':
        v = field.value === 'true'
        break
      case 'object':
        try {
          v = JSON.parse(field.value)
        } catch {
          throw Error('Enter a JSON object or list.')
        }
        if (!v || typeof v !== 'object') throw Error('Enter a JSON object or list.')
    }
    if (nui) {
      const key = field.key.trim()
      if (!key || unsafeKey(key) || Object.hasOwn(payload, key))
        throw Error('Give each menu field a different name.')
      payload[key] = v
    }
    return v
  })
  const values = nui ? [payload] : args
  validateValues(values)
  return values
}

export type SavedCase = TestAction & { title: string }
type LocalStore = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
const caseKey = (root: string) =>
  'scout.cases.v1.' + revision(root.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase())

export function validateAction({ side, step }: TestAction) {
  if (
    !['client', 'server'].includes(side) ||
    !['event', 'command', 'nui'].includes(step.kind) ||
    typeof step.name !== 'string' ||
    !step.name.trim() ||
    step.name.length > 200
  )
    throw Error('Choose a registered action.')
  const args = step.args ?? []
  validateValues(args)
  if (step.kind === 'command' && args.some((v) => typeof v !== 'string'))
    throw Error('Commands take text. Enter each word separately.')
  if (
    step.kind === 'nui' &&
    (args.length > 1 || (args.length && (typeof args[0] !== 'object' || Array.isArray(args[0]))))
  ) {
    throw Error('A menu callback accepts one object, such as [{"product":"bread"}].')
  }
  if (!Array.isArray(step.expect) || step.expect.length > 1) throw Error('Choose one expected result.')
  for (const check of step.expect) {
    if (
      !Object.hasOwn(outputTypes, check.kind) ||
      typeof check.name !== 'string' ||
      (check.kind !== 'print' && !check.name.trim())
    )
      throw Error('Name the expected result.')
    if (
      check.contains != null ||
      (check.count != null && (!Number.isInteger(check.count) || check.count < 0 || check.count > 500))
    ) {
      throw Error('Enter a whole number from 0 to 500 for the number of matches.')
    }
    if (check.args !== undefined) validateValues(check.args)
  }
}

function checked(item: SavedCase) {
  validateAction(item)
  if (typeof item.title !== 'string' || !item.title.trim() || item.title.length > 80)
    throw Error('Name this test in 80 characters or fewer.')
  if (item.step.expect.length !== 1) throw Error('Choose an expected result before saving.')
  const text = JSON.stringify(item)
  if (text.length > 8000 || scrubExample(text) !== text) {
    throw Error('Save a short test with sample data only. Remove private values, player IDs and links.')
  }
  return item
}

export function readCases(storage: LocalStore, root: string): SavedCase[] {
  const text = storage.getItem(caseKey(root))
  if (!text) return []
  if (text.length > 220000) throw Error('This test list is too large to load.')
  const list = JSON.parse(text)
  if (!Array.isArray(list) || list.length > 24) throw Error('Could not read this test list.')
  return list.map(checked)
}

export function saveCase(storage: LocalStore, root: string, test: SavedCase) {
  const list = readCases(storage, root)
  const entry = checked(test)
  if (list.some((t) => t.title.toLowerCase() === entry.title.toLowerCase()))
    throw Error('Use a different name or remove the previous test first.')
  if (list.length >= 24) throw Error('Remove a test to make room. Each script holds up to 24 tests.')
  const next = [...list, entry]
  storage.setItem(caseKey(root), JSON.stringify(next))
  return next
}

export function removeCase(storage: LocalStore, root: string, title: string) {
  const next = readCases(storage, root).filter((t) => t.title !== title)
  if (next.length) storage.setItem(caseKey(root), JSON.stringify(next))
  else storage.removeItem(caseKey(root))
  return next
}
