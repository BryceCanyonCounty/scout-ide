-- Kept in a closure owned by the host. Programs cannot see the expected result.
local report, side, player, coords, completed, control, dispatch = ...
local rawget, next, type, tostring, select, concat, unpack, error =
    rawget, next, type, tostring, select, table.concat, table.unpack, error
local handlers = {command={}, event={}, nui={}}
local function register(kind, name, callback)
    if callback == nil then return end
    if type(name) ~= "string" or type(callback) ~= "function" then error("Invalid "..kind.." handler") end
    local list = handlers[kind][name] or {}
    list[#list+1] = callback
    handlers[kind][name] = list
    report("register", kind, name)
end
local function wrap(name, kind)
    local base = _G[name]
    _G[name] = function(id, fn, ...)
        register(kind, id, fn)
        return base(id, fn, ...)
    end
end
wrap("RegisterCommand","command")
wrap("RegisterNUICallback","nui")
wrap("RegisterNetEvent","event")
wrap("RegisterServerEvent","event")
wrap("AddEventHandler","event")
local depth=0
for key, target in next, {TriggerEvent="local",TriggerClientEvent="client",TriggerServerEvent="server"} do
    local base = _G[key]
    _G[key] = function(name, ...)
        report(target, name, ...)
        if dispatch and target=='local' and handlers.event[name] then
            if depth>=16 then error('Local event loop at '..name) end
            depth=depth+1
            local callbacks=handlers.event[name]
            for i=1,#callbacks do callbacks[i](...) end
            depth=depth-1
        end
        return base(name, ...)
    end
end
-- Observe the actual mock calls. A print that describes a transfer is not a transfer.
if side=="server" and exports and exports.vorp_core and exports.vorp_inventory then
    local core,inventory=exports.vorp_core,exports.vorp_inventory
    local make=core.GetCore
    core.GetCore=function(...)
        local api=make(...)
        local get=api.getUser
        api.getUser=function(...)
            local user=get(...)
            local character=user and user.getUsedCharacter
            if character then
                for _,key in next, {"addCurrency","removeCurrency"} do
                    local base=character[key]
                    character[key]=function(unit,amount)
                        report("money",key,unit,amount)
                        return base(unit,amount)
                    end
                end
            end
            return user
        end
        return api
    end
    for _,key in next, {"addItem","subItem"} do
        local base=inventory[key]
        inventory[key]=function(self,src,item,count,...)
            report("inventory",key,src,item,count)
            return base(self,src,item,count,...)
        end
    end
end
local original = print
print = function(...)
    local line = {}
    for i=1,select("#", ...) do line[i] = tostring(select(i,...)) end
    report("print","", concat(line,"\t"))
    return original(...)
end
-- Legacy scenarios without a selected key intentionally keep the original mock.
local keys={}
if control then
    local nextId=600
    UiPromptRegisterBegin=function()
        nextId=nextId+1
        keys[nextId]={enabled=true, visible=true}
        return nextId
    end
    UiPromptSetControlAction=function(h,key) keys[h].control=key end
    UiPromptSetHoldMode=function(h) keys[h].mode='hold' end
    UiPromptSetStandardMode=function(h) keys[h].mode='tap' end
    UiPromptSetEnabled=function(h,v) keys[h].enabled=v and v~=0 end
    UiPromptSetVisible=function(h,v) keys[h].visible=v and v~=0 end
    UiPromptRegisterEnd=function(h) keys[h].registered=true end
    UiPromptDelete=function(h) keys[h]=nil end
end
for _,key in next, {"SetNuiFocus","SetNuiFocusKeepInput","SendNUIMessage","SetBlipSprite","BlipAddForCoords","UiPromptSetControlAction","UiPromptRegisterEnd","UiPromptDelete","GetEntityCoords","PlayerPedId"} do
    local base = _G[key]
    _G[key] = function(...)
        report("call",key,...)
        if key=="GetEntityCoords" and coords then return vector3(coords[1],coords[2],coords[3]) end
        return base(...)
    end
end
if side=="server" then
    -- Client focus is not a server action. Don't record unavailable calls.
    SetNuiFocus,SetNuiFocusKeepInput,IsNuiFocused,IsNuiFocusKeepingInput=nil,nil,nil,nil
end
local native = Citizen.InvokeNative
Citizen.InvokeNative = function(hash,...)
    report("native", tostring(hash), ...)
    return native(hash,...)
end
IsDuplicityVersion = function() return side=="server" end
GetPlayerPed = function() return 101 end
GetPlayers = function() return {tostring(player)} end
local function activated(h,mode)
    if completed~=mode then return false end
    if control==nil then return true end
    local key=keys[h]
    local hit=key~=nil and key.registered and key.control==control and key.enabled and key.visible and key.mode==mode
    if hit and not key.observed then
        key.observed=true
        report("prompt",tostring(control),mode)
    end
    return hit
end
UiPromptHasHoldModeCompleted = function(h) return activated(h,'hold') end
UiPromptHasStandardModeCompleted = function(h) return activated(h,'tap') end
IsControlJustPressed = function(_,key) return completed=="tap" and (control==nil or key==control) end
local env = _G
return function(kind, name, args, fields)
    if kind~="startup" then
        local list = handlers[kind][name] or {}
        if #list ~= 1 then error("Expected one "..kind.." handler for "..name..", found "..#list) end
        env.source = player
        if kind=="command" then list[1](player, args, name.." "..concat(args," "))
        elseif kind=="nui" then list[1](args[1] or {}, function(reply) report("reply",name,reply) end)
        else list[1](unpack(args)) end
    end
    for _,field in next, fields do
        local v = env
        for part in field:gmatch("[^.]+") do
            if type(v)~="table" then v=nil break end
            v=rawget(v,part)
        end
        report("state",field,v)
    end
end
