import {it,expect} from 'vitest'
import {menuOffers,practiceIds,catalogProducts,fixedCheckoutIssues} from './menuCatalog'
import {NUI_TEMPLATES,nuiDesignWidgets} from '@/components/nui/nuiDesignerModel'
import {FLOW_TEMPLATES,flowNodes,flowEdges} from '@/components/flow/flowModel'
import {assembledFiles,exportStudioDesign,importStudioDesign,interaction,startCatalogPractice,startDraftResource,resourcePath,framework} from '@/composables/useResourceProject'
import {mapFeatures} from '@/components/map/mapStudioModel'
import {createRecipe} from './interaction'

const menu=()=>NUI_TEMPLATES.find(t=>t.id==='saloon-shop')!.build()
const flow=()=>FLOW_TEMPLATES.find(t=>t.id==='shop-purchase')!.build()

it('flags an old uniform charge and grant even when the menu offers three prices',()=>{
  const {nodes,edges}=flow()
  const buttons=menu()
  const errors=fixedCheckoutIssues(buttons,nodes,edges)
  expect(errors[0]).toContain('takes 25 cash and gives 1 × saddlebag')
  expect(fixedCheckoutIssues(buttons,nodes,[])).toEqual([])
  for(const button of buttons)button.callbackName='other'
  expect(fixedCheckoutIssues(buttons,nodes,edges)).toEqual([])
})
it('requires ambiguous prices and inventory IDs to be resolved before resetting any draft',()=>{
  startDraftResource('current')
  nuiDesignWidgets.value=menu()
  const old=nuiDesignWidgets.value.find(w=>w.name==='Buy Lantern Oil')!
  old.text='Lantern Oil · $7'
  const original=exportStudioDesign([],false)
  const rows=menuOffers(nuiDesignWidgets.value)
  expect(rows[2]).toMatchObject({shown:7,sent:8,price:null,item:''})
  expect(()=>startCatalogPractice('current',rows)).toThrow('different script')
  expect(()=>startCatalogPractice('practice',rows)).toThrow('inventory ID')
  expect(()=>startCatalogPractice('practice',practiceIds(rows))).toThrow('Lantern Oil')
  expect(exportStudioDesign([],false)).toBe(original)
})
it('imports only reviewed values with distinct IDs, one callback, separate files and no original handlers',()=>{
  startDraftResource('sunset-store')
  resourcePath.value='C:/old/sunset-store'
  framework.value='vorp'
  const {nodes,edges}=flow()
  flowNodes.value=nodes
  flowEdges.value=edges
  nuiDesignWidgets.value=menu()
  const spot=createRecipe().points[0]
  spot.x=-200
  mapFeatures.value=[spot]
  const before=exportStudioDesign([],false)
  expect(assembledFiles.value.errors.join(' ')).toContain('different terms')
  const rows=practiceIds(menuOffers(nuiDesignWidgets.value))
  startCatalogPractice('second-counter',rows,spot.id)
  expect(resourcePath.value).toBeNull()
  expect(framework.value).toBe('standalone')
  expect(assembledFiles.value.errors).toEqual([])
  expect(interaction.value?.products.map(p=>[p.item,p.price])).toEqual([['arabian_saddlebag',45],['camp_stew_pot',25],['lantern_oil',8]])
  expect(interaction.value?.products.every(p=>!rows.some(r=>r.id===p.id))).toBe(true)
  expect(assembledFiles.value.clientLua).not.toContain('scout:flow:selectItem')
  expect(mapFeatures.value[0]).toMatchObject({x:-200})
  expect(spot.id).not.toBe(mapFeatures.value[0].id)
  expect(importStudioDesign(before)).toBe(true)
  expect(nuiDesignWidgets.value.some(w=>w.name==='Buy Lantern Oil')).toBe(true)
})
it('keeps supplied IDs and quantity and refuses broken input, dynamic code or a free purchase',()=>{
  const button=menu().find(w=>w.name==='Buy Lantern Oil')!
  const offer=(payload:string)=>menuOffers([{...button,callbackPayload:payload}])
  expect(offer('return payment()')).toEqual([])
  expect(offer('{"price":2}')).toEqual([])
  expect(()=>catalogProducts(offer('{"price":0,"item":"oil"}'))).toThrow('whole price')
  const explicit=offer('{"price":8,"item":"lamp-oil","quantity":3,"name":"Oil"}')
  expect(catalogProducts(explicit)[0]).toMatchObject({item:'lamp-oil',price:8,quantity:3})
  const rows=practiceIds([...explicit,{...explicit[0],name:'Lamp-oil',item:''}])
  expect(rows.map(r=>r.item)).toEqual(['lamp-oil','lamp_oil'])
})
