import type { NuiWidget } from '@/components/nui/nuiDesignerModel'
import type { FlowEdge, FlowNode } from '@/components/flow/flowModel'
import { newProduct } from './interaction'

export interface MenuOffer {
  id:string
  action:string
  button:string
  name:string
  item:string
  quantity:number
  price:number|null
  shown?:number
  sent?:number
}

const itemId = (s:unknown): s is string => typeof s==='string'&&/^[\w-]{1,64}$/.test(s)
const valid=(v:unknown,limit=1_000_000):v is number=>typeof v==='number'&&Number.isInteger(v)&&v>=1&&v<=limit

/** Only structured widget data can start a new catalog. Never evaluate code
 * in a custom page or infer a grant from the button's position. */
export function menuOffers(widgets:NuiWidget[]):MenuOffer[]{
  const result:MenuOffer[]=[]
  for(const w of widgets){
    if(w.type!=='button'||!w.callbackName || /^(close|dismiss|ready)$/i.test(w.callbackName))continue
    let info:Record<string,unknown>
    try{ info=JSON.parse(w.callbackPayload||'{}') }catch{ continue }
    if(!info||typeof info!=='object'||Array.isArray(info)||!Object.hasOwn(info,'price'))continue
    const name=typeof info.name==='string'?info.name.trim():typeof info.label==='string'?info.label.trim():''
    const item=info.itemId??info.item
    if(!name&&!itemId(item))continue
    const prices=[...(w.text??'').matchAll(/\$\s*([\d,.]+)/g)]
    const shown=prices.length===1?Number(prices[0][1].replace(/,/g,'')):undefined
    const sent=valid(info.price)?info.price:undefined
    result.push({
      id:w.id, action:w.callbackName,button:w.text||w.name,
      name:name||String(item),item:itemId(item)?item:'',
      quantity:info.quantity===undefined?1:valid(info.quantity,1000)?info.quantity:0,
      shown,sent,price:sent!==undefined&&(!prices.length||shown===sent)?sent:null,
    })
  }
  return result
}

export function catalogProducts(rows:MenuOffer[]){
  if(!rows.length||rows.length>100)throw Error('Choose between 1 and 100 items.')
  return rows.map(row=>{
    if(!row.name.trim()||!valid(row.price)||!itemId(row.item)||!valid(row.quantity,1000))
      throw Error('Check the name, whole price, quantity and inventory ID for '+(row.name||row.button)+'.')
    return {...newProduct(row.name.trim(),row.item,row.price),quantity:row.quantity}
  })
}

/** Practice wallets have their own item IDs. Return a copy so a preview never
 * modifies the original button or a deliberately supplied inventory name. */
export function practiceIds(rows:MenuOffer[]){
  const used=new Set(rows.map(r=>r.item.toLowerCase()))
  return rows.map((row,i)=>{
    if(row.item)return {...row}
    const label=row.name.normalize('NFKD').toLowerCase().replace(/\p{M}/gu,'')
      .replace(/[^a-z0-9]+/g,'_').replace(/^_|_$/g,'').slice(0,54)||'item_'+(i+1)
    let item=label,n=1
    while(used.has(item))item=label+'_'+(++n)
    used.add(item)
    return {...row,item}
  })
}

/** Old Studio templates had many prices wired to one fixed charge and grant.
 * Only examine generated reachable nodes. User-authored Lua is not inferred. */
export function fixedCheckoutIssues(widgets:NuiWidget[],nodes:FlowNode[],edges:FlowEdge[]){
  const options=menuOffers(widgets)
  if(!options.length)return []
  const owned=nodes.filter(n=>!('source'in n&&n.source))
  const errors:string[]=[]
  for(const start of owned.filter(n=>n.kind==='trigger_nui')){
    const buttons=options.filter(p=>p.action===start.config.callbackName)
    if(!buttons.length)continue
    const reached=new Set([start.id])
    for(const id of reached)for(const e of edges)if(e.from===id)reached.add(e.to)
    const chain=owned.filter(n=>reached.has(n.id))
    const charge=chain.find(n=>n.kind==='fw_money'&&n.config.mode==='remove')
    const grant=chain.find(n=>n.kind==='fw_item'&&n.config.mode==='add')
    if(!charge&&!grant)continue
    if(buttons.length>1||buttons.some(p=>p.price===null || charge&&p.price!==Number(charge.config.amount) ||
      grant&&(p.item&&p.item!==grant.config.item||p.quantity!==Number(grant.config.count)))){
      const effect=[charge&&'takes '+charge.config.amount+' '+charge.config.currency,grant&&'gives '+grant.config.count+' × '+grant.config.item].filter(Boolean).join(' and ')
      errors.push('The '+start.config.callbackName+' action always '+effect+'. The menu offers different terms. In Overview, reuse the menu items in a connected shop or change the action in Logic.')
    }
  }
  return errors
}
