-- Compiled into one development chunk by the IDE, never evaluated from network data.
-- The wrapper supplies id, server and breaks. Preserve one line per original source line.
local noop = function() return false end
-- Cfx builds can return integer 1 on the server.
local side = IsDuplicityVersion()
if (side == true or side == 1) ~= server then return noop end
local send = server and TriggerEvent or TriggerServerEvent
local channel = server and 'scout-hmr:debug:server' or 'scout-hmr:debug:client'
local control = 'scout-hmr:debug:control'
local co, info, clock, wait = coroutine, debug.getinfo, GetGameTimer, Citizen.Wait
local seq, hit, alive, paused, heartbeat = 0, 0, true, false, clock()
local mode, owner, baseline, pauseNext = nil, nil, 0, false
local function report(kind, extra)
    local msg = extra or {}
    msg.kind, msg.id, msg.hit, msg.seq = kind, id, hit, seq
    send(channel, msg)
end
local function receive(cmd)
    if not alive or type(cmd) ~= 'table' or cmd.id ~= id then return end
    if server then
        if GetInvokingResource() ~= 'scout-hmr' then return end
    elseif tonumber(source) ~= 65535 then return end
    heartbeat = clock()
    if cmd.action == 'stop' then alive = false paused = false return end
    if type(cmd.seq) ~= 'number' or cmd.seq <= seq then return end
    seq = cmd.seq
    if type(cmd.breaks) == 'table' then
        breaks = {}
        for _, n in ipairs(cmd.breaks) do breaks[n] = true end
    else
        breaks = {}
    end
    if cmd.action == 'pause' and not paused then pauseNext = true end
    if paused and cmd.hit == hit and (cmd.action == 'continue' or cmd.action == 'into' or cmd.action == 'over' or cmd.action == 'out') then
        mode = cmd.action
        if mode == 'continue' then owner = nil mode = nil end
        paused = false
        report('resumed')
    end
end
if server then AddEventHandler(control, receive) else RegisterNetEvent(control, receive) end
local function depth()
    local d = 0
    while d < 80 and info(d + 3,'l') do d = d + 1 end
    return d
end
local function safeName(n)
    local s = n:lower()
    s = s:gsub('[^a-z]', '')
    return not (s:find('secret') or s:find('passw') or s:find('token') or s:find('apikey')
        or s:find('credential') or s:find('license') or s:find('cookie') or s:find('authorization')
        or s:find('privatekey') or s:find('webhook') or s:find('connectionstring'))
end
local function text(v)
    local t = type(v)
    if t == 'string' then return ('%q'):format(v:sub(1,120)):gsub('[^ -~]','?') end
    if t == 'number' or t == 'boolean' or t == 'nil' or t == 'vector3' or t == 'vector2' or t == 'vector4' or t == 'quat' then return tostring(v) end
    return '<'..t..'>'
end
local function preview(v)
    if type(v) ~= 'table' then return text(v) end
    local entries = {}
    for k, x in next, v do
        if #entries == 5 then entries[6] = '...' break end
        local key = text(k)
        entries[#entries+1] = key..'='..(safeName(key) and text(x) or '<hidden>')
    end
    return ('{'..table.concat(entries, ', ')..'}'):sub(1,220)
end
report('ready')
return function(n, names, ...)
    if not alive or paused then return false end
    if n > 0 then
        if not (breaks[n] or pauseNext or mode) then return false end
        if owner and co.status(owner) == 'dead' then mode = nil owner = nil end
        if owner and co.running() ~= owner and not pauseNext and not breaks[n] then return false end
        if not (breaks[n] or pauseNext or mode) then return false end
        if clock() - heartbeat > 8000 then alive = false return false end
        if not breaks[n] and not pauseNext then
            if mode == 'over' and depth() > baseline then return false end
            if mode == 'out' and depth() >= baseline then return false end
        end
        if not co.isyieldable() then
            if breaks[n] then report('skipped',{line=n}) breaks[n] = nil end
            return false
        end
        return true
    end
    hit = hit + 1
    local locals, stack = {}, {}
    for key in names:gmatch('[^,]+') do
        local value = select(#locals + 1, ...)
        locals[#locals+1] = { name=key, value=safeName(key) and preview(value) or '<hidden>', kind=type(value) }
    end
    for level=2,13 do
        local f = info(level, 'nSl')
        if not f then break end
        stack[#stack+1] = { name=f.name or '<anonymous>', file=f.short_src or '?', line=f.currentline or 0 }
    end
    owner, baseline, paused, pauseNext, mode = co.running(), depth(), true, false, nil
    report('paused', { line=-n, locals=locals, stack=stack })
    local started = clock()
    while paused and alive do
        wait(30)
        if clock()-heartbeat > 8000 or clock()-started > 120000 then
            report('expired')
            paused = false
            alive = false
        end
    end
    return false
end
