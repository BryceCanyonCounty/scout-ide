import {it,expect} from 'vitest'
import {createFlowNode, flowEdges, flowNodes} from '@/components/flow/flowModel'
import {mapFeatures, type BoxZoneItem, type PolyZoneItem} from '@/components/map/mapStudioModel'
import {startActivity,assembledFiles,promptIssues,includeFlowSql,includeMap} from '@/composables/useResourceProject'
import {promptConflicts} from './controls'
import {createRecipe} from './interaction'

const common={id:'a',name:'Gate',events:{interact:'gate:press'},color:'red',minZ:0,maxZ:3,debugPoly:false}
const box:BoxZoneItem={...common,kind:'box',x:0,y:0,z:1,width:2,length:20,heading:90}
const poly:PolyZoneItem={...common,kind:'polyzone',points:[{x:0,y:0},{x:12,y:0},{x:12,y:2},{x:2,y:2},{x:2,y:9},{x:0,y:9}]}
const at=(x:number,y:number,z=1,radius=1)=>{
  const hold=createFlowNode('trigger_prompt')
  Object.assign(hold.config,{coords:[x,y,z].join(','),distance:String(radius)})
  return hold
}
it('matches rotated box and concave polygon edges including height and a spherical radius',()=>{
  const test=(x:number,y:number,z=1)=>promptConflicts([],[box],null,{graph:[at(x,y,z)]})
  expect(test(9,0)).toHaveLength(1)
  expect(test(0,9)).toEqual([])
  expect(test(-7,1.9,3.9)).toEqual([])
  expect(test(-7,1.7,3.6)).toHaveLength(1)
  expect(promptConflicts([],[poly],null,{graph:[at(3.1,3.1)]})).toEqual([])
  expect(promptConflicts([],[poly],null,{graph:[at(3,9)]})).toHaveLength(1)
})
it('catches crossing zones and overlapping holds and ignores other floors or disabled controls',()=>{
  const crossing={...box,id:'b',name:'Yard',heading:0}
  expect(promptConflicts([],[box,crossing])[0]).toContain('both use G')
  expect(promptConflicts([],[box,{...crossing,minZ:4,maxZ:7}])).toEqual([])
  expect(promptConflicts([],[box,crossing],null,{map:false})).toEqual([])
  expect(promptConflicts([],[],null,{graph:[at(0,0),at(1,1)]})).toHaveLength(1)
  expect(promptConflicts([],[],null,{graph:[at(0,0),at(0,0,8)]})).toEqual([])
})
it('never reserves a key on automatic entry',()=>{
  const {points,prompt,design}=createRecipe('zone')
  points[0].events={interact:'gate:press'}
  expect(promptConflicts([prompt],points,design)).toEqual([])
})
it('checks connected inputs against enabled Logic and map actions when saving',()=>{
  startActivity('letters','delivery')
  const point=mapFeatures.value[1]
  if(point.kind!=='blip')throw Error()
  flowNodes.value=[at(point.x,point.y,point.z)]
  flowEdges.value=[]
  expect(promptIssues.value[0]).toContain('Logic prompt')
  expect(assembledFiles.value.errors).toContain(promptIssues.value[0])
  includeFlowSql.value=false
  expect(promptIssues.value).toEqual([])
  point.events={interact:'gate:press'}
  expect(promptIssues.value[0]).toContain('map action')
  includeMap.value=false
  expect(promptIssues.value).toEqual([])
  startActivity('next','shop')
})
