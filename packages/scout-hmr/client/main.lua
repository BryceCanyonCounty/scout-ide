-- Scout IDE Live Reload (client side): cleanup before a reload and one scoped event after it.
--
-- After a reload this fires, on this client only:
--   'scout-hmr:resourceRestarted' (resourceName)
-- once for every script that was restarted. A script that needs to set itself up again for a
-- player who is already in game can opt in:
--
--   AddEventHandler('scout-hmr:resourceRestarted', function(name)
--       if name ~= GetCurrentResourceName() then return end
--       -- rebuild prompts, blips, menus...
--   end)
--
-- Framework "character loaded" events are NOT replayed: replaying them would re-run the setup of
-- every other script on the server. This resource never receives or runs code.
local trackedPrompts = {}
local trackedBlips = {}
local trackedEntities = {}

-- Optional exports resources can call to register handles for automatic cleanup on reload
exports('TrackPrompt', function(resourceName, promptHandle)
    trackedPrompts[resourceName] = trackedPrompts[resourceName] or {}
    table.insert(trackedPrompts[resourceName], promptHandle)
end)

exports('TrackBlip', function(resourceName, blipHandle)
    trackedBlips[resourceName] = trackedBlips[resourceName] or {}
    table.insert(trackedBlips[resourceName], blipHandle)
end)

exports('TrackEntity', function(resourceName, entityHandle)
    trackedEntities[resourceName] = trackedEntities[resourceName] or {}
    table.insert(trackedEntities[resourceName], entityHandle)
end)

local function cleanupResource(res)
    -- 1. Always release stuck NUI focus so cursors never freeze on screen
    SetNuiFocus(false, false)
    SetNuiFocusKeepInput(false)

    -- 2. Delete tracked prompts
    if trackedPrompts[res] then
        for _, p in ipairs(trackedPrompts[res]) do
            pcall(function() UiPromptDelete(p) end)
        end
        trackedPrompts[res] = nil
    end

    -- 3. Remove tracked blips
    if trackedBlips[res] then
        for _, b in ipairs(trackedBlips[res]) do
            if DoesBlipExist(b) then
                RemoveBlip(b)
            end
        end
        trackedBlips[res] = nil
    end

    -- 4. Delete tracked dev entities
    if trackedEntities[res] then
        for _, e in ipairs(trackedEntities[res]) do
            if DoesEntityExist(e) then
                DeleteEntity(e)
            end
        end
        trackedEntities[res] = nil
    end
end

RegisterNetEvent('scout-hmr:client:beforeReload', function(res, dependents)
    cleanupResource(res)
    if type(dependents) == 'table' then
        for _, dep in ipairs(dependents) do
            cleanupResource(dep)
        end
    end
end)

RegisterNetEvent('scout-hmr:client:afterReload', function(res, restarted, ok)
    if not ok then
        TriggerServerEvent('scout-hmr:server:clientTelemetry', {
            level = 'error',
            message = ('Could not reload %s'):format(tostring(res)),
        })
        return
    end

    if type(restarted) == 'table' then
        for _, name in ipairs(restarted) do
            if type(name) == 'string' then
                -- The game may still be loading the script's client files: wait until it has
                -- started (its handlers are registered) before telling it, for up to 10 seconds.
                CreateThread(function()
                    local waited = 0
                    while GetResourceState(name) ~= 'started' and waited < 10000 do
                        Wait(50)
                        waited = waited + 50
                    end
                    Wait(0)
                    TriggerEvent('scout-hmr:resourceRestarted', name)
                end)
            end
        end
    end
end)

-- Test client only. Send a position only when the modder explicitly runs scout_mark.
RegisterCommand('scout_mark',function()
    local ped=PlayerPedId()
    local pos=GetEntityCoords(ped)
    TriggerServerEvent('scout-hmr:mark',pos.x,pos.y,pos.z,GetEntityHeading(ped))
end,false)

AddEventHandler('scout-hmr:activity',function(row)
    if type(row)=='table' and row.requestId and GetInvokingResource()==row.resource then
        TriggerServerEvent('scout-hmr:activity:client',row)
    end
end)
