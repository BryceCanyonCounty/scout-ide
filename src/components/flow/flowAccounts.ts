import type { FlowNode } from './flowModel'

/** Only custom account chains need a policy. Catalog activities have their
 * own eligibility checks, durable receipts and recovery protocol. */
export function approvalEvent(resource: string, steps: FlowNode[]) {
  if (!steps.some((n) => n.kind === 'fw_item' || n.kind === 'fw_money')) return
  const key = steps.find((n) => n.category === 'trigger')?.id.replace(/[^\w-]/g, '') || 'custom'
  return (resource.replace(/[^\w-]/g, '') || 'scout_flow') + ':scout:authorize:' + key
}

export function accountStart(policy: string, res: string, event: string) {
  return [
    '-- This custom flow can change a real account. Check eligibility in server code.',
    '-- Listen with AddEventHandler, never RegisterNetEvent. Consume one entitlement',
    '-- for this character, then call decide(true) before returning. Missing approval denies the action.',
    `local policy = '${policy}'`,
    'local running = {}',
    `RegisterNetEvent('${event}', function(data)`,
    '    local src = source',
    '    if not src or src == 0 then return end',
    '    local step = "session"',
    '    local function reject(code, message)',
    `        TriggerEvent('${res}:scout:failed', step, code)`,
    `        TriggerClientEvent('${event}:response',src,{ok=false,code=code,step=step,message=message})`,
    '        return false',
    '    end',
    "    if running[src] then return reject('busy','Your previous request is still in progress.') end",
    '    running[src] = true',
    '    local function run()',
  ]
}

export const checkEligibility = [
  "    if not charId or charId=='' then return end",
  "    step = 'approval'",
  '    local approvals, allowed = 0, false',
  '    TriggerEvent(policy,src,charId,function(value)',
  '        approvals=approvals+1',
  '        allowed=value==true',
  '    end)',
  '    if approvals~=1 or not allowed then',
  "        return reject('approval','The server did not authorize this action.')",
  '    end',
]

export const accountFinish = [
  '    return true',
  '    end',
  '    local ok, done = pcall(run)',
  '    running[src] = nil',
  '    if not ok or done == nil then',
  "        reject('account','The account step could not be confirmed. Check any earlier changes before retrying.')",
  '    end',
]
