-- In this temporary, server-only fixture the exported client executes in a
-- separate lexical scope. Model the game boundary, never the purchase result.
do
local C=ScoutActivity
local menu,network={},{}
local swallow,held=false,false
local function publish(kind,data)
    print('SCOUTUI__TAG__ '..json.encode({kind=kind,data=data}))
end
local function RegisterNUICallback(name,handler)
    assert(not menu[name],'two NUI callbacks')
    menu[name]=handler
end
local function RegisterNetEvent(name,handler)
    assert(not network[name],'two network callbacks')
    network[name]=handler
end
local function TriggerServerEvent(name,...)
    local args={...}
    assert(testBox.handlers[name],'no server receiver')
    -- Use a new Cfx task so the callback returns before the server reply.
    SetTimeout(0,function()
        testBox.handlers[name](table.unpack(args))
    end)
end
testBox.deliver=function(name,...)
    assert(network[name],'no client receiver')
    if name==C.resource..':result' and swallow then
        swallow=false
        local result=...
        publish('lost',{requestId=result.requestId,pending=result.receiptPending,code=result.code})
        return
    end
    network[name](...)
end
local function SetNuiFocus(k,m)
    assert(k==m)
    publish('focus',{focused=k})
end
local function SendNUIMessage(message) publish('message',message) end
-- The game's local retry record survives restarting the temporary resource.
local function SetResourceKvp(key,data) _G.SetResourceKvp('browser:'..key,data) end
local function GetResourceKvpString(key) return _G.GetResourceKvpString('browser:'..key) end
local function DeleteResourceKvp(key) _G.DeleteResourceKvp('browser:'..key) end
local function PlayerPedId() return testBuyer end
local function CreateVarString(_,_,text) return text end
local function ignore() end
local Citizen={InvokeNative=function() return 0 end}
local function UiPromptRegisterBegin() return 6 end
local UiPromptSetControlAction,UiPromptSetText,UiPromptSetEnabled=ignore,ignore,ignore
local UiPromptSetVisible,UiPromptSetGroup,UiPromptRegisterEnd=ignore,ignore,ignore
local UiPromptSetActiveGroupThisFrame=ignore
local function UiPromptSetHoldMode(_,ms) assert(ms==C.input.ms and C.input.hold) end
local function UiPromptSetStandardMode() assert(not C.input.hold) end
local function UiPromptHasHoldModeCompleted()
    assert(C.input.hold)
    local pressed=held
    held=false
    return pressed
end
local function UiPromptHasStandardModeCompleted() error('expected a hold prompt') end
local function UiPromptDelete() publish('deleted',{prompt=true}) end
AddEventHandler(C.resource..':scout:trace',function(row)
    if row.requestId then publish('trace',row) end
end)
-- CLIENT_BODY
-- A source-zero console command with a fixed grammar. Client data is read only
-- from the generated catalog. There is no evaluator or external network bridge.
RegisterCommand('market_ui___TAG__',function(src,args)
    if src~=0 then return end
    local action=args[1]
    if action=='hold' then held=true return end
    if action=='drop' then swallow=true return publish('armed',{drop=true}) end
    local name=action=='close' and 'close' or C.callback
    if action~='close' and (action~='buy' or not C.byId[args[2]]) then return end
    local packet=action=='close' and {} or {productId=args[2]}
    menu[name](packet,function(ack) publish('ack',ack) end)
end,true)
end
