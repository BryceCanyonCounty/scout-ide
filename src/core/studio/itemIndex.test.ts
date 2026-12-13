import { expect, it } from 'vitest'
import { parseItemList, scanItems } from './itemIndex'

it('recognizes named and bracketed inventory entries without evaluating code', () => {
  const data = `RSGShared.Items = {
    ["flour"]={name="flour",label="Corn Flour",price=3},
    salt={label='Rock salt'},
    bad={name=unknown(),label=computeLabel()}
  }`
  expect(parseItemList('items.lua', data)).toEqual([
    { path: 'items.lua', line: 2, item: 'flour', label: 'Corn Flour' },
    { path: 'items.lua', line: 3, item: 'salt', label: 'Rock salt' },
  ])
  expect(parseItemList('items.lua', "return { { item='cane',label='Sugar cane' } }")[0].item).toBe('cane')
})
it('reads literal inventory inserts with reordered columns, escaped names and comments', () => {
  const data =
    "-- INSERT INTO items (item,label) VALUES ('fake','Test');\n" +
    "INSERT IGNORE INTO `items` (`label`, `limit`, `item`) VALUES ('O''Neil, Fine', 5, 'oat'),\n" +
    "('Honey',1,'honey'); INSERT INTO users (name,label) VALUES ('u','user');"
  expect(parseItemList('set.sql', data)).toEqual([
    { path: 'set.sql', line: 2, item: 'oat', label: "O'Neil, Fine" },
    { path: 'set.sql', line: 3, item: 'honey', label: 'Honey' },
  ])
  expect(parseItemList('set.sql', "insert into items values ('bad','unknown')")).toEqual([])
})
it('keeps candidate origins separate and reports missing files', async () => {
  const files = ['base/items.lua', 'mod/items.lua', 'vendor/items.lua', 'bad.sql', 'unrelated.lua']
  const scan = await scanItems(
    files.map((path) => ({ path, name: path.split('/').at(-1)! })),
    async (path) => {
      if (path === 'bad.sql') throw Error()
      return "return {jam={label='Jam'}}"
    }
  )
  expect(scan.items.map((i) => i.path)).toEqual(files.slice(0, 2))
  expect(scan.skipped).toEqual(['bad.sql'])
  expect(scan.partial).toBe(true)
})
