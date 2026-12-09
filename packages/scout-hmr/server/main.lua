-- Scout IDE — Tier 1 & Tier 3 Server HMR Companion
-- Dev-only resource: connects to Scout IDE's local bridge at http://127.0.0.1:47321
-- Never runs in production unless `set scout_hmr_enabled 1` or localhost bridge responds.

local BRIDGE_URL = GetConvar('scout_hmr_url', 'http://127.0.0.1:47321')
local POLL_MS = 450
local connected = false

local function postTelemetry(payload)
    PerformHttpRequest(BRIDGE_URL .. '/telemetry', function() end, 'POST', json.encode(payload), {
        ['Content-Type'] = 'application/json',
    })
end

local function handleJob(job)
    if type(job) ~= 'table' or not job.kind then return end

    if job.kind == 'hot_patch' and job.resource and job.code then
        -- Tier 3: Sub-second Lua config/module hot-patch without tearing down the resource
        print(('[Scout HMR] Hot-patching %s (%s)'):format(job.resource, job.file or 'chunk'))
        TriggerClientEvent('scout-hmr:client:hotPatch', -1, job.resource, job.file or 'chunk', job.code)
        TriggerEvent('scout-hmr:server:hotPatch', job.resource, job.file or 'chunk', job.code)
        postTelemetry({
            level = 'hmr',
            source = 'server',
            message = ('Hot-patched %s:%s without restart'):format(job.resource, job.file or 'chunk'),
        })
        return
    end

    if job.kind == 'reload_resource' and job.resource then
        local res = job.resource
        local dependents = job.dependents or {}

        -- 1. Tell all clients to cleanly tear down prompts, blips, entities & stuck NUI focus
        TriggerClientEvent('scout-hmr:client:beforeReload', -1, res, dependents)
        Wait(120)

        -- 2. Stop dependents in reverse order, refresh manifest metadata, restart target, restore dependents
        for i = #dependents, 1, -1 do
            local dep = dependents[i]
            if GetResourceState(dep) == 'started' then
                StopResource(dep)
            end
        end

        ExecuteCommand('refresh')
        Wait(80)

        if GetResourceState(res) == 'started' then
            StopResource(res)
            Wait(60)
        end

        local ok = StartResource(res)

        for i = 1, #dependents do
            StartResource(dependents[i])
        end

        -- 3. Replay character/session lifecycle events on all clients so reloaded scripts boot immediately
        Wait(240)
        TriggerClientEvent('scout-hmr:client:afterReload', -1, res, dependents, ok)

        postTelemetry({
            level = ok and 'hmr' or 'error',
            source = 'server',
            message = ok
                and ('Reloaded %s (+%d dependents) with session replay'):format(res, #dependents)
                or ('Failed to start resource %s'):format(res),
        })
    end
end

RegisterNetEvent('scout-hmr:server:clientTelemetry', function(payload)
    if type(payload) == 'table' then
        payload.player = source
        postTelemetry(payload)
    end
end)

CreateThread(function()
    print('[Scout HMR] Dev bridge listening for Scout IDE at ' .. BRIDGE_URL)
    while true do
        PerformHttpRequest(BRIDGE_URL .. '/poll', function(status, body)
            if status == 200 and body and body ~= '' then
                if not connected then
                    connected = true
                    print('[Scout HMR] Connected to Scout IDE!')
                    postTelemetry({
                        level = 'info',
                        source = 'server',
                        message = 'scout-hmr connected to FXServer (' .. GetCurrentResourceName() .. ')',
                    })
                end
                local ok, data = pcall(json.decode, body)
                if ok and type(data) == 'table' and type(data.jobs) == 'table' then
                    for _, job in ipairs(data.jobs) do
                        handleJob(job)
                    end
                end
            else
                connected = false
            end
        end, 'GET')
        Wait(POLL_MS)
    end
end)
