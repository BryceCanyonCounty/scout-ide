import type { PromptItem } from '@/composables/useResourceProject'
import type { MapFeature } from '@/components/map/mapStudioModel'
import { luaData } from './compiler'
import { promptEvent } from './promptLinks'

/** Non-catalog prompts use one keyboard registration and one action, regardless of the library. */
export function promptScript(
  items: PromptItem[],
  points: MapFeature[],
  style: 'native' | 'kibook' | 'bcc',
  title: string,
  resource: string,
  catalog: boolean
) {
  if (!items.length) return ''
  const definitions = items.map((p) => {
    const place = points.find((v) => v.kind === 'blip' && v.id === p.locationId)
    const spot =
      place?.kind === 'blip' ? { x: place.x, y: place.y, z: place.z, radius: place.radius ?? 2.5 } : null
    return {
      label: p.label,
      hash: Number(p.controlHash),
      hold: p.mode === 'hold',
      duration: p.holdMs,
      spot,
      id: p.id,
      action: p.action || 'event',
      event: p.action === 'display' || p.action === 'menu' ? undefined : promptEvent(p, resource),
    }
  })
  const declare =
    style === 'bcc'
      ? "local group = exports['bcc-utils'].initiate().Prompts:SetupPromptGroup(inputs.group)"
      : 'local group = inputs.group'
  const setup =
    style === 'native'
      ? `local handle=UiPromptRegisterBegin()
    UiPromptSetControlAction(handle,row.hash)
    UiPromptSetText(handle,CreateVarString(10,'LITERAL_STRING',row.label))
    if row.hold then UiPromptSetHoldMode(handle,row.duration) else UiPromptSetStandardMode(handle,true) end
    UiPromptSetEnabled(handle,false)
    UiPromptSetVisible(handle,false)
    UiPromptSetGroup(handle,group,0)
    UiPromptRegisterEnd(handle)`
      : style === 'bcc'
        ? "local handle=group:RegisterPrompt(row.label,row.hash,1,1,true,row.hold and 'customhold' or 'click',{holdtime=row.duration})"
        : `local handle=Uiprompt:new(row.hash,row.label,group,false)
    if row.hold then handle:setHoldMode(true) else handle:setStandardMode(true) end`
  // BCC's HasCompleted yields for 500 ms on a hold. Poll its registered
  // handle directly so a cancelled hold cannot fire later, outside the zone.
  const handle = style === 'bcc' ? 'h.Prompt' : 'h'
  const mode =
    style === 'kibook'
      ? 'if row.hold then completed=h:hasHoldModeCompleted() else completed=h:hasStandardModeCompleted() end'
      : `if row.hold then completed=UiPromptHasHoldModeCompleted(${handle})
                    else completed=UiPromptHasStandardModeCompleted(${handle},0) end`
  const show =
    style === 'bcc' ? 'group:ShowGroup(title)' : 'UiPromptSetActiveGroupThisFrame(group,label,1,0,0,0)'
  const toggle =
    style === 'kibook'
      ? 'h:setEnabledAndVisible(near)'
      : `UiPromptSetEnabled(${handle},near)
                UiPromptSetVisible(${handle},near)`
  // The imported UipromptManager owns its own onResourceStop hook.
  const cleanup =
    style === 'kibook'
      ? '-- UipromptManager releases its own registrations.'
      : 'for _,row in ipairs(rows) do ' +
        (style === 'bcc' ? 'row.handle:DeletePrompt()' : 'UiPromptDelete(row.handle)') +
        ' end'
  const open = catalog ? 'TriggerEvent(' + luaData(resource + ':open') + ')' : 'OpenScoutNui()'
  return `do
local inputs=${catalog ? 'scoutPromptContext or ' : ''}{group=math.random(1,0xffffff)}
local rows=${luaData(definitions)}
local title=${luaData(title)}
local label=CreateVarString(10,'LITERAL_STRING',title)
${declare}
for _,row in ipairs(rows) do
    ${setup}
    row.handle=handle
end
CreateThread(function()
    while not inputs.stopped do
        local player=GetEntityCoords(PlayerPedId())
        local visible=false
        for _,row in ipairs(rows) do
            local h,p=row.handle,row.spot
            local near=not inputs.busy and (not p or #(player-vector3(p.x,p.y,p.z))<=p.radius)
            if row.shown~=near then
                ${toggle}
                row.shown=near
            end
            local completed=false
            if near then
                visible=true
                ${mode}
            end
            if completed and not row.down then
                if row.action=='menu' then ${open}
                elseif row.event then TriggerEvent(row.event,row.id,row.label) end
            end
            row.down=completed
        end
        if visible and not inputs.primary and not inputs.busy then ${show} end
        Wait(visible and 0 or 350)
    end
end)
AddEventHandler('onResourceStop',function(name)
    if name~=GetCurrentResourceName() then return end
    inputs.stopped=true
    ${cleanup}
end)
end`
}
