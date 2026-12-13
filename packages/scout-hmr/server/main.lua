-- Scout IDE Live Reload (server side)
-- Dev-only resource: talks to Scout IDE on this PC at http://127.0.0.1:47321.
--
-- Every request carries the token Scout IDE wrote into server.cfg as
--   set scout_hmr_token "<token>"
-- Without the right token Scout IDE refuses the request and asks you to update Live Reload.
--
-- After a script is reloaded, this resource fires ONE event on the server and on every client:
--   'scout-hmr:resourceRestarted' (resourceName)
-- Nothing else is replayed: no framework "character loaded" events are re-sent. A script that
-- needs to set itself up again after a reload can opt in:
--
--   AddEventHandler('scout-hmr:resourceRestarted', function(name)
--       if name ~= GetCurrentResourceName() then return end
--       -- rebuild prompts, blips, menus... for the player who is already in game
--   end)
--
-- This resource never sends code to clients and never runs code it receives.

local BRIDGE_URL = GetConvar('scout_hmr_url', 'http://127.0.0.1:47321')
local POLL_MS = 450
local connected = false
local warnedAboutToken = false

local function bridgeHeaders()
    return {
        ['Content-Type'] = 'application/json',
        ['X-Scout-Token'] = GetConvar('scout_hmr_token', ''),
    }
end

local function postTelemetry(payload)
    PerformHttpRequest(BRIDGE_URL .. '/telemetry', function() end, 'POST', json.encode(payload), bridgeHeaders())
end

-- Local development only. Forward bounded observations without player identifiers or account data.
local rates={}
local function allowed(player)
    if GetConvar('scout_live_debug','0')~='1' then return false end
    local now=GetGameTimer()
    local item=rates[player]
    if not item or now<item.time or now-item.time>1000 then item={time=now,count=0} rates[player]=item end
    item.count=item.count+1
    return item.count<=24
end
AddEventHandler('playerDropped',function() rates[source]=nil end)
local function field(s)
    return type(s)=='string' and #s<=80 and s:match('^[%w_.%-]+$')
end
local function relay(side,row)
    if type(row)~='table' or not field(row.resource) or not field(row.stage) or not field(row.revision)
        or not field(row.code) or not field(row.requestId) then return end
    local data={resource=row.resource,revision=row.revision,stage=row.stage,code=row.code,requestId=row.requestId,at=GetGameTimer()}
    postTelemetry({source=side,level='info',message='scout-activity:'..json.encode(data)})
end
AddEventHandler('scout-hmr:activity',function(row)
    if GetConvar('scout_live_debug','0')=='1' and type(row)=='table' and row.resource==GetInvokingResource() then
        relay('server',row)
    end
end)
RegisterNetEvent('scout-hmr:activity:client',function(row)
    if allowed(source) then relay('client',row) end
end)
RegisterNetEvent('scout-hmr:mark',function(x,y,z,heading)
    if not allowed(source) then return end
    local function valid(n) return type(n)=='number' and n==n and math.abs(n)<50000 end
    if valid(x) and valid(y) and valid(z) and valid(heading) then
        postTelemetry({source='client',level='info',message='scout-mark:'..json.encode({x=x,y=y,z=z,heading=heading})})
    end
end)

local function startAndCheck(name)
    StartResource(name)
    local waited = 0
    while GetResourceState(name) == 'starting' and waited < 2000 do
        Wait(50)
        waited = waited + 50
    end
    return GetResourceState(name) == 'started'
end

local function handleJob(job)
    if type(job) ~= 'table' or job.kind ~= 'reload_resource' or type(job.resource) ~= 'string' then return end

    local res = job.resource
    local dependents = type(job.dependents) == 'table' and job.dependents or {}

    if res == GetCurrentResourceName() then
        postTelemetry({
            level = 'error',
            source = 'server',
            resource = res,
            message = 'Could not reload Live Reload itself. Restart your server to load changes to Live Reload itself.',
        })
        return
    end

    -- 1. Tell all clients to clean up tracked prompts, blips, entities and stuck NUI focus
    TriggerClientEvent('scout-hmr:client:beforeReload', -1, res, dependents)
    Wait(120)

    -- 2. Stop dependents in reverse order, refresh manifests, restart the target, then the dependents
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

    local ok = startAndCheck(res)
    local failedDeps = {}
    local restarted = {}
    if ok then
        restarted[#restarted + 1] = res
        for i = 1, #dependents do
            if startAndCheck(dependents[i]) then
                restarted[#restarted + 1] = dependents[i]
            else
                failedDeps[#failedDeps + 1] = dependents[i]
            end
        end
    end

    -- 3. Let reloaded scripts opt in to setting themselves up again (see the header comment)
    Wait(240)
    for _, name in ipairs(restarted) do
        TriggerEvent('scout-hmr:resourceRestarted', name)
    end
    TriggerClientEvent('scout-hmr:client:afterReload', -1, res, restarted, ok)

    if not ok then
        postTelemetry({
            level = 'error',
            source = 'server',
            resource = res,
            message = ('Could not start %s after the reload (it is %s). Check the server console for the error.')
                :format(res, tostring(GetResourceState(res))),
        })
    elseif #failedDeps > 0 then
        postTelemetry({
            level = 'error',
            source = 'server',
            resource = res,
            message = ('Reloaded %s, but could not start %s. Check the server console for the error.')
                :format(res, table.concat(failedDeps, ', ')),
        })
    else
        postTelemetry({
            level = 'hmr',
            source = 'server',
            resource = res,
            message = #dependents > 0
                and ('Reloaded %s and %d script(s) that depend on it'):format(res, #dependents)
                or ('Reloaded %s'):format(res),
        })
    end
end

RegisterNetEvent('scout-hmr:server:clientTelemetry', function(payload)
    if type(payload) == 'table' then
        postTelemetry({
            level = payload.level == 'error' and 'error' or 'info',
            source = 'client',
            message = ('[player %s] %s'):format(tostring(source), tostring(payload.message or '')),
        })
    end
end)

CreateThread(function()
    print('[Scout Live Reload] Looking for Scout IDE at ' .. BRIDGE_URL)
    while true do
        PerformHttpRequest(BRIDGE_URL .. '/poll', function(status, body)
            if status == 200 and body and body ~= '' then
                warnedAboutToken = false
                if not connected then
                    connected = true
                    print('[Scout Live Reload] Connected to Scout IDE.')
                    postTelemetry({
                        level = 'info',
                        source = 'server',
                        message = 'Live Reload connected to the server (' .. GetCurrentResourceName() .. ')',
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
                if status == 401 and not warnedAboutToken then
                    warnedAboutToken = true
                    print('[Scout Live Reload] Scout IDE refused this server. In Scout IDE, click "Update Live Reload", then restart the server.')
                end
            end
        end, 'GET', '', bridgeHeaders())
        Wait(POLL_MS)
    end
end)
