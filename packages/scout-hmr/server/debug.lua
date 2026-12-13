-- Optional development bridge. Additional opt-in on every server.
-- Only fixed control messages cross the bridge. No source, paths from the IDE,
-- expressions or commands are evaluated here. Only a local player may participate.
local url = 'http://127.0.0.1:47321/debug'
local current, loading, lastPoll, lastSent = nil, false, 0, 0
local events = {}
local function allowed()
    local players = GetPlayers()
    if #players == 0 then return true, nil end
    if #players ~= 1 then return false, nil end
    local addr = GetPlayerEndpoint(players[1])
    local localOnly = addr == '127.0.0.1' or addr == '::1' or addr == '::ffff:127.0.0.1' or (addr or ''):match('^127%.0%.0%.1:%d+$')
    if not localOnly then return false, nil end
    return true, tonumber(players[1])
end

local function push(event)
    if #events < 10 then events[#events+1] = event end
end

local function accept(message)
    if type(message) ~= 'table' or message.id ~= current.id then return end
    if message.kind ~= 'ready' and message.kind ~= 'paused' and message.kind ~= 'resumed' and message.kind ~= 'expired' and message.kind ~= 'skipped' then return end
    local ok, encoded = pcall(json.encode, message)
    if ok and type(encoded) == 'string' and #encoded < 16000 then push(message) end
end

AddEventHandler('scout-hmr:debug:server',function(message)
    if current and current.side == 'server' and GetInvokingResource() == current.resource then accept(message) end
end)
RegisterNetEvent('scout-hmr:debug:client',function(message)
    if not current or current.side ~= 'client' or current.player ~= tonumber(source) then return end
    local safe, player = allowed()
    if safe and player == current.player then accept(message) end
end)
AddEventHandler('onResourceStop',function(name)
    if current and current.running and not loading and name == current.resource then
        current.running = false
        push({kind='unloaded'})
    end
end)

local function forward(job)
    local data = {id=job.id,seq=job.seq,action=job.action,hit=job.hit,breaks=job.breaks}
    if job.side == 'server' then
        TriggerEvent('scout-hmr:debug:control', data)
    elseif current.player then
        TriggerClientEvent('scout-hmr:debug:control',current.player,data)
    end
    lastSent = GetGameTimer()
end

local function restart(job)
    loading = true
    local name = job.resource
    if GetResourceState(name)=='started' then StopResource(name) Wait(80) end
    ExecuteCommand('refresh')
    Wait(120)
    StartResource(name)
    local started = GetGameTimer()
    while GetResourceState(name)=='starting' and GetGameTimer()-started < 3000 do Wait(50) end
    loading = false
    return GetResourceState(name)=='started'
end

local function handle(job,safe,player)
    if type(job) ~= 'table' or not job.id then current = nil events = {} return end
    if type(job.resource) ~= 'string' or not job.resource:match('^[%w_.-]+$') or job.resource == GetCurrentResourceName() then return end
    if job.phase == 'inspecting' then
        if not current or current.id ~= job.id then
            events = {}
            current = {id=job.id,resource=job.resource,side=job.side,player=player}
        end
        return
    end
    if not current or current.id ~= job.id or current.resource ~= job.resource then
        if job.phase == 'stopping' then
            current = {id=job.id,resource=job.resource,side=job.side,done=true}
            push({kind='failed'})
        end
        return
    end
    if loading then return end
    if job.phase == 'stopping' then
        if current.done then return end
        current.done = true
        forward(job)
        if job.reload and current.started then
            if not safe or not restart(job) then push({kind='failed'}) return end
        end
        push({kind='stopped'})
        return
    end
    if not safe or (job.side=='client' and (not player or player~=current.player)) then return end
    if job.phase == 'loading' and not current.started then
        if GetResourceState(job.resource) ~= 'started' then push({kind='failed'}) return end
        current.started = true
        if not restart(job) then push({kind='failed'}) return end
        current.running = true
    end
    if current.running and (current.seq ~= job.seq or GetGameTimer()-lastSent > 1000) then
        forward(job)
        current.seq=job.seq
    end
end

CreateThread(function()
    local pending, serial, busySince = false, 0, 0
    while true do
        local enabled = GetConvar('scout_live_debug','0') == '1'
        if enabled and not loading and (not pending or GetGameTimer()-busySince>3500) then
            pending, busySince, serial = true, GetGameTimer(), serial+1
            local index = serial
            local safe, player = allowed()
            local req = { safe=safe, player=player, events=events }
            if current then
                req.id=current.id
                req.directory=GetResourcePath(current.resource)
            end
            local sent = #events
            PerformHttpRequest(url, function(code,body)
                if index ~= serial then return end
                if code==200 then
                    lastPoll=GetGameTimer()
                    for i=1,sent do table.remove(events,1) end
                    local ok, job = pcall(json.decode, body)
                    if ok then
                        local nowSafe, nowPlayer=allowed()
                        handle(job,nowSafe,nowPlayer)
                    end
                end
                pending=false
            end,'POST',json.encode(req),{['Content-Type']='application/json',['X-Scout-Token']=GetConvar('scout_hmr_token','')})
        end
        if current and not loading and (not enabled or GetGameTimer()-lastPoll>6500) then
            forward({id=current.id,side=current.side,action='stop'})
            current=nil
            events={}
        end
        Wait(current and 100 or 750)
    end
end)
