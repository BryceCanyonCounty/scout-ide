import type { FlowNode } from './flowModel'
import type { Observation } from '@/core/studio/simulation'

export type AccountFailure = 'approval' | 'account'
export const changesAccounts = (n: FlowNode) => n.kind === 'fw_money' || n.kind === 'fw_item'

// This fixture runs only in the isolated simulator. It starts each run with
// enough money and items to exercise the graph. Report effects at the adapter
// boundary, separately from the steps the generated code says it reached.
export function trialAccount(nodes: FlowNode[], policy?: string) {
  const job = nodes.find((n) => n.kind === 'fw_session')?.config.requireJob || 'tester'
  if (!/^[\w-]+$/.test(job) || (policy && !/^[\w-]+:scout:authorize:[\w-]+$/.test(policy)))
    throw Error('Check the job ID or approval event before testing.')
  return `
local balance={money=1e9,gold=1e9}
local bag={}
local function count(key) return bag[key] or 1e9 end
local function change(kind,key,amount)
  if ScoutFail=='account' then return false end
  if kind=='item' then
    bag[key]=count(key)+amount
  else
    local field=key=='cash' and 'money' or key
    balance[field]=balance[field]+amount
  end
  TriggerEvent('scout_trial:effect',kind,key,amount)
  return true
end
balance.job='${job}'
balance.charIdentifier=1
balance.removeCurrency=function(k,n)return change('money',k==0 and 'cash' or 'gold',-n)end
balance.addCurrency=function(k,n)return change('money',k==0 and 'cash' or 'gold',n)end
exports.vorp_core={GetCore=function()return {getUser=function()return {getUsedCharacter=balance}end}end}
exports.vorp_inventory={
  getItemCount=function(_,src,_,item)assert(src==1) return count(item)end,
  canCarryItem=function()return true end,
  addItem=function(_,src,item,n)assert(src==1) return change('item',item,n)end,
  subItem=function(_,src,item,n)assert(src==1) return change('item',item,-n)end
}
exports['rsg-core']={GetCoreObject=function()return {Functions={GetPlayer=function(src)
  assert(src==1)
  return {PlayerData={citizenid=1,job={name='${job}'}},Functions={
    AddMoney=function(k,n)return change('money',k,n)end,
    RemoveMoney=function(k,n)return change('money',k,-n)end
  }}
end}}end}
exports['rsg-inventory']={
  AddItem=function(_,src,item,n)assert(src==1) return change('item',item,n)end,
  RemoveItem=function(_,src,item,n)assert(src==1) return change('item',item,-n)end
}
exports['feather-jobs']={CheckAssignment=function(_,req)return {ok=true,value={matched=req.jobKey=='${job}'}}end}
exports['feather-inventory']={initiate=function()return {Items={
  GrantItem=function(item,n,src)assert(src==1) return {ok=change('item',item,n)}end,
  RemoveItemByName=function(item,n,src)assert(src==1) return {ok=change('item',item,-n)}end
}}end}
function GetGameTimer() return 1000 end
exports['feather-economy']={
  FindAccountsByOwner=function(_,req)
    assert(req.ownerId==1)
    return {ok=true,value={
      {accountType='wallet',currency='dollars',status='open',accountId='cash'},
      {accountType='wallet',currency='gold',status='open',accountId='gold'}
    }}
  end,
  GetSystemAccount=function()return {ok=true,value={accountId='sink'}}end,
  Transfer=function(_,req)
    assert(req.toAccountId=='sink')
    return {ok=change('money',req.fromAccountId,-req.amount/100)}
  end,
  Issue=function(_,req)return {ok=change('money',req.accountId,req.amount/100)}end
}
${
  policy
    ? `AddEventHandler('${policy}',function(src,id,decide)
  assert(src==1 and tostring(id)=='1','Unexpected character')
  decide(ScoutFail~='approval')
end)`
    : ''
}
`
}

export function trialEffects(nodes: FlowNode[], observations: Observation[]) {
  const expected = nodes
    .filter(changesAccounts)
    .map(({ kind, config: c }) => [
      kind === 'fw_money' ? 'money' : 'item',
      kind === 'fw_money' ? c.currency : c.item.trim(),
      (c.mode === 'add' ? 1 : -1) * Number(kind === 'fw_money' ? c.amount : c.count),
    ])
  const actual = observations
    .filter((o) => o.kind === 'local' && o.name === 'scout_trial:effect')
    .map((o) => o.args)
  if (JSON.stringify(actual) !== JSON.stringify(expected))
    throw Error('The simulated changes to the wallet or bag did not match the selected steps.')
  return actual.map(([, label, n]) => (Number(n) > 0 ? '+' : '') + n + ' ' + label)
}
