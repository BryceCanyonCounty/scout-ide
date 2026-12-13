import { it, expect } from 'vitest'
import { maskLuaHashes } from './cfxLua'
import { applyLiterals, indexLiterals } from './literals'
it('preserves quotes, long strings, comments and source spans around Cfx hashes', () => {
  const text =
    "--[==[ ¶ `one` ]==]\nlocal s=[=[`quote`]=]\nlocal a='x\\'`abc`'\n-- `three`\nConfig={ sprite=`blip_cabin`, city='Saint Denis', price=6 }"
  expect(maskLuaHashes(text)).toEqual(text.replace('`blip_cabin`', ' _          '))
  const { fields, parsed } = indexLiterals(text)
  expect(parsed).toBe(true)
  expect(fields.get('Config.sprite')).toBeNull()
  expect(applyLiterals(text, [{ field: fields.get('Config.price')!, next: '11' }])).toEqual(
    text.replace('price=6', 'price=11')
  )
  expect(indexLiterals('Config={ sprite=`unclosed\nvalue=6 }').parsed).toBe(false)
})
