-- Scout IDE — Client Auto-Cleanup, Character/Session Replay & Tier 3 Hot-Patch
local trackedPrompts = {}
local trackedBlips = {}
local trackedEntities = {}

local sessionSnapshot = {
    framework = nil,
    charId = nil,
    vorpChar = nil,
    featherSession = nil,
    rsgLoaded = false,
    redemLoaded = false,
}

-- Snapshot framework boot events so reloaded resources never wait forever for a relog
RegisterNetEvent('vorp:SelectedCharacter', function(charId)
    sessionSnapshot.framework = 'vorp'
    sessionSnapshot.charId = charId
end)

RegisterNetEvent('RSGCore:Client:OnPlayerLoaded', function()
    sessionSnapshot.framework = 'rsg'
    sessionSnapshot.rsgLoaded = true
end)

RegisterNetEvent('redemrp_charselect:SpawnCharacter', function()
    sessionSnapshot.framework = 'redem'
    sessionSnapshot.redemLoaded = true
end)

RegisterNetEvent('feather-character:client:spawned', function(session)
    sessionSnapshot.framework = 'feather'
    sessionSnapshot.featherSession = session
end)

-- Optional exports resources can call to register handles for automatic HMR teardown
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

RegisterNetEvent('scout-hmr:client:afterReload', function(res, dependents, ok)
    if not ok then
        TriggerServerEvent('scout-hmr:server:clientTelemetry', {
            level = 'error',
            source = 'client',
            message = ('Reload failed for %s'):format(res),
        })
        return
    end

    -- Replay active framework session so the freshly reloaded script initializes immediately
    if sessionSnapshot.framework == 'vorp' and sessionSnapshot.charId then
        TriggerEvent('vorp:SelectedCharacter', sessionSnapshot.charId)
    elseif sessionSnapshot.framework == 'rsg' and sessionSnapshot.rsgLoaded then
        TriggerEvent('RSGCore:Client:OnPlayerLoaded')
    elseif sessionSnapshot.framework == 'feather' and sessionSnapshot.featherSession then
        TriggerEvent('feather-character:client:spawned', sessionSnapshot.featherSession)
    elseif sessionSnapshot.framework == 'redem' and sessionSnapshot.redemLoaded then
        TriggerEvent('redemrp_charselect:SpawnCharacter')
    end

    TriggerEvent('scout-hmr:reloaded', res, dependents)
    TriggerServerEvent('scout-hmr:server:clientTelemetry', {
        level = 'hmr',
        source = 'client',
        message = ('Client replayed %s session for %s'):format(sessionSnapshot.framework or 'standalone', res),
    })
end)

-- Tier 3: Lua config/module hot-patch receiver
RegisterNetEvent('scout-hmr:client:hotPatch', function(res, file, code)
    local chunk, err = load(code, '@' .. res .. '/' .. file)
    if not chunk then
        TriggerServerEvent('scout-hmr:server:clientTelemetry', {
            level = 'error',
            source = 'client',
            message = ('Hot-patch syntax error in %s/%s: %s'):format(res, file, tostring(err)),
        })
        return
    end
    local ok, runErr = pcall(chunk)
    if not ok then
        TriggerServerEvent('scout-hmr:server:clientTelemetry', {
            level = 'error',
            source = 'client',
            message = ('Hot-patch runtime error in %s/%s: %s'):format(res, file, tostring(runErr)),
        })
        return
    end
    TriggerEvent('scout-hmr:hotPatched', res, file)
end)
