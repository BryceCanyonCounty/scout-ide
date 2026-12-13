import { it, describe, expect } from 'vitest'
import {
  fieldValues,
  followEvent,
  inputValues,
  outputs,
  readCases,
  readValues,
  registrations,
  removeCase,
  saveCase,
  toFields,
  validateAction,
  type SavedCase,
} from './casebook'
import type { RunScope } from './simulation'

const test: SavedCase = {
  side: 'client',
  title: 'Bread',
  step: {
    kind: 'nui',
    name: 'buy',
    args: [{ item: 'bread' }],
    expect: [{ kind: 'server', name: 'market:sell', args: ['bread'], count: 1 }],
  },
}
const root = 'C:/server/local/market'
function storage() {
  const data = new Map<string, string>()
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => data.set(key, value),
    removeItem: (key: string) => data.delete(key),
  }
}

describe('Script tests', () => {
  it('preserves argument order and types, including nested menu data', () => {
    const input = [{ product: 'jam', amount: 2, valid: false, extra: { note: 'gift' } }]
    expect(fieldValues(toFields(input, true), true)).toEqual(input)
    expect(inputValues({ raw: true, text: '["jam",3,false]', fields: [] })).toEqual(['jam', 3, false])
    expect(() => fieldValues([...toFields(input, true), ...toFields(input, true)], true)).toThrow(
      /different name/
    )
    expect(() => readValues('[null]')).toThrow(/null/)
    expect(() => readValues('[1e309]')).toThrow(/finite/)
    expect(() => readValues('[{"__proto__":7}]')).toThrow(/Reserved/)
    expect(() => validateAction({ ...test, step: { ...test.step, args: [1, 2] } })).toThrow(/callback/)
    expect(() => validateAction({ ...test, step: { ...test.step, kind: 'command' } })).toThrow(/text/)
  })

  it('can re-run a saved case if the handler disappears, and never shares other roots', () => {
    const local = storage()
    expect(readCases(local, root)).toEqual([])
    saveCase(local, root, test)
    expect(readCases(local, root.toUpperCase().replaceAll('/', '\\'))).toEqual([test])
    expect(readCases(local, root + '2')).toEqual([])
    expect(() => saveCase(local, root, test)).toThrow(/different name/)
    expect(() =>
      saveCase(local, root, {
        ...test,
        title: 'Account',
        step: { ...test.step, args: [{ token: 'do not save' }] },
      })
    ).toThrow(/private/)
    expect(() => saveCase(local, root, { ...test, title: 'New', step: { ...test.step, expect: [] } })).toThrow(
      /expected result/
    )
    expect(removeCase(local, root, test.title)).toEqual([])
    expect(readCases(local, root)).toEqual([])
  })

  it('keeps startup effects out of observed action choices and follows only matching recipients', () => {
    const request = { kind: 'server', name: 'market:sell', args: ['bread'] }
    const scope: RunScope = {
      root,
      resource: 'market',
      mode: 'scenario',
      revision: '1',
      order: { client: ['client.lua'], server: [] },
      dirty: [],
      warnings: [],
      test,
      sides: [
        {
          side: 'client',
          loaded: ['client.lua'],
          checks: [],
          action_start: 2,
          observations: [{ kind: 'register', name: 'nui', args: ['buy'] }, request, request],
        },
      ],
    }
    expect(registrations(scope)).toEqual([{ side: 'client', kind: 'nui', name: 'buy' }])
    expect(outputs(scope)).toEqual([request])
    expect(followEvent(request)).toEqual({
      side: 'server',
      step: { kind: 'event', name: 'market:sell', args: ['bread'], expect: [] },
    })
    expect(followEvent({ kind: 'client', name: 'result', args: [1, false, 5] }).step.args).toEqual([false, 5])
    expect(() => followEvent({ kind: 'client', name: 'result', args: [2, true] })).toThrow(/different player/)
  })
})
