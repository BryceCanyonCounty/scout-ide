import {it,expect} from 'vitest'
import {quickFiles} from './quickFiles'
it('ranks exact names above suffixes and applies the result limit last',()=>{
  const file=(name:string,path='test')=>({name,relPath:path+'/'+name,context:'server'})
  const files=[...Array.from({length:85},(_,i)=>file('observer.lua','test/'+i)),file('server.lua'),file('server.lua','shop')]
  expect(quickFiles(files,'test SERVER.lua',1)).toEqual([file('server.lua')])
  expect(quickFiles(files,'shop\\server.lua')).toEqual([file('server.lua','shop')])
  expect(quickFiles(files,'',2)).toEqual(files.slice(0,2))
})
