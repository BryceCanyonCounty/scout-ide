import type { BlipItem, MapFeature } from '@/components/map/mapStudioModel'
import type { FlowNode } from '@/components/flow/flowModel'
import type { PromptItem } from '@/composables/useResourceProject'
import type { Interaction } from './interaction'

type XY = {x:number;y:number}
type Sphere = XY & {z:number;radius:number}
type Prism = {outline:XY[];minZ:number;maxZ:number}
type Area = Sphere | Prism
type Binding = {label:string; control:number; hint?:string; areas:(Area|undefined)[]}
export type ControlOptions = {graph?:FlowNode[];map?:boolean}

const interact = 0x760a9c6f
const epsilon = 1e-7
function area(p:MapFeature):Area {
  if(p.kind==='blip' || p.kind==='circle')return {x:p.x,y:p.y,z:p.z,radius:p.radius??2.5}
  if(p.kind==='polyzone')return {outline:p.points,minZ:p.minZ,maxZ:p.maxZ}
  const theta=p.heading*Math.PI/180
  const c=Math.cos(theta), s=Math.sin(theta)
  const outline=[[-1,-1],[1,-1],[1,1],[-1,1]].map(([a,b])=>{
    const dx=a*p.width/2, dy=b*p.length/2
    return {x:p.x+dx*c-dy*s,y:p.y+dx*s+dy*c}
  })
  return {outline,minZ:p.minZ,maxZ:p.maxZ}
}
function distance(p:XY,a:XY,b:XY){
  const dx=b.x-a.x, dy=b.y-a.y
  const t=Math.max(0,Math.min(1,((p.x-a.x)*dx+(p.y-a.y)*dy)/(dx*dx+dy*dy||1)))
  return Math.hypot(p.x-a.x-t*dx,p.y-a.y-t*dy)
}
// Same odd/even test as runtime/places.lua, with the edge distance for a prompt radius.
function near(p:XY,outline:XY[],radius:number){
  let inside=false
  for(let i=0,j=outline.length-1;i<outline.length;j=i++){
    const a=outline[i], b=outline[j]
    if(distance(p,a,b)<=radius+epsilon)return true
    if((a.y>p.y)!==(b.y>p.y)&&p.x<(b.x-a.x)*(p.y-a.y)/(b.y-a.y)+a.x)inside=!inside
  }
  return inside
}
const cross=(p:XY,a:XY,b:XY)=>(a.x-p.x)*(b.y-p.y)-(a.y-p.y)*(b.x-p.x)
function intersect(a:XY[],b:XY[]){
  if(!a.length||!b.length)return false
  if(near(a[0],b,0)||near(b[0],a,0))return true
  for(let i=0;i<a.length;i++){
    const p=a[i],q=a[(i+1)%a.length]
    for(let j=0;j<b.length;j++){
      const r=b[j],s=b[(j+1)%b.length]
      if(cross(p,q,r)*cross(p,q,s)<0 && cross(r,s,p)*cross(r,s,q)<0)return true
      if(distance(p,r,s)<=epsilon||distance(r,p,q)<=epsilon)return true
    }
  }
  return false
}
function overlaps(a?:Area,b?:Area):boolean {
  // An unplaced extra prompt is available everywhere.
  if(!a||!b)return true
  if('radius' in a){
    if('radius' in b)return Math.hypot(a.x-b.x,a.y-b.y,a.z-b.z)<=a.radius+b.radius
    const dz=Math.max(0,b.minZ-a.z,a.z-b.maxZ)
    return dz<=a.radius&&near(a,b.outline,Math.sqrt(Math.max(0,a.radius*a.radius-dz*dz)))
  }
  if('radius' in b)return overlaps(b,a)
  return a.minZ<=b.maxZ&&b.minZ<=a.maxZ&&intersect(a.outline,b.outline)
}

/** Compare all active controls together. Exclude imported code and automatic zones. */
export function promptConflicts(prompts:PromptItem[],points:MapFeature[],design?:Interaction|null,
  {graph=[],map=true}:ControlOptions={}) {
  const controls:Binding[]=[]
  const place=(id?:string)=>{
    const p=points.find((p):p is BlipItem=>p.kind==='blip' && p.id===id)
    return p?area(p):undefined
  }
  for(const p of prompts){
    const primary=design?.promptId===p.id
    if(primary&&design?.recipe==='zone')continue
    const areas=[place(p.locationId)]
    if(primary&&design?.recipe==='delivery')areas.push(place(design.destinationId))
    controls.push({label:p.label,control:Number(p.controlHash),hint:p.keyHint,areas})
  }
  if(map)for(const p of points){
    if(p.source||!p.events?.interact)continue
    controls.push({label:'the map action at '+(p.kind==='blip'?p.label:p.name),control:interact,hint:'G',areas:[area(p)]})
  }
  for(const node of graph){
    if(node.kind!=='trigger_prompt'||'source' in node && node.source)continue
    const [x,y,z]=String(node.config.coords??'').split(',').map(Number)
    const control=Number(node.config.controlHash)
    const radius=Number(node.config.distance)
    if(![x,y,z,control,radius].every(Number.isFinite))continue
    controls.push({label:'the Logic prompt “'+(node.config.label||node.title)+'”',control,
      hint:control===interact?'G':node.config.controlHash,areas:[{x,y,z,radius}]})
  }
  const warnings:string[]=[]
  for(const [i,a] of controls.entries()){
    for(let j=i+1;j<controls.length;j++){
      const b=controls[j]
      if(a.control===b.control&&a.areas.some(p=>b.areas.some(q=>overlaps(p,q)))){
        warnings.push(`${a.label} and ${b.label} both use ${a.hint||b.hint||'this input'} here. Pick a different key or move one place.`)
      }
    }
  }
  return warnings
}
