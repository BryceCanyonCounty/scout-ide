-- river-bakery — Client Runtime (Assembled by Scout IDE)
-- Run the simulator and test in game before release.

-- [2/4] Visual Flow Client Handlers


-- Optional extra prompts share this group, including at an activity's counter.
local scoutPromptContext = {group=math.random(1,0xffffff)}
do
local C = ScoutActivity
local active, pending, busy, inside, stop = false, nil, false, false, false
local prompt, horse, preparing
local restored=false
local pendingKey = 'scout:pending:'..C.id
local n=0
local function nextId()
    n=n+1
    local version=C.revision:match('%.(%d+%.%d+)$'):gsub('%.','-')
    return ('s%s_%08x%08x%08x-%d'):format(version,GetGameTimer() & 0xffffffff,math.random(1,0x7fffffff),math.random(1,0x7fffffff),n)
end
local function persistRequest()
    local ok,saved=pcall(function()
        local bytes=json.encode(pending)
        if not bytes then return false end
        SetResourceKvp(pendingKey,bytes)
        return GetResourceKvpString(pendingKey)==bytes
    end)
    return ok and saved
end
local function trace(stage,code,id)
    local row={stage=stage,requestId=id or (pending and pending.requestId),code=code,revision=C.revision,resource=C.resource}
    TriggerEvent(C.resource..':scout:trace',row)
    TriggerEvent('scout-hmr:activity',row)
end
local function near(p)
    return p and #(GetEntityCoords(PlayerPedId())-vector3(p.x,p.y,p.z)) <= p.radius
end
local function hint(text)
    SendNUIMessage({action='notice',message=text})
end
local watching, menuVersion = false, 0
for _,product in ipairs(C.products) do
    if product.stock~=nil and C.recipe~='dialogue' and C.framework~='feather' then watching=true end
end
local function dismiss()
    if active and watching and not stop then TriggerServerEvent(C.resource..':watch',false) end
    active=false
    scoutPromptContext.busy=false
    SetNuiFocus(false,false)
    SendNUIMessage({action='close'})
end
local submit
local function openMenu()
    if stop or active or not near(C.location) then return end
    active=true
    scoutPromptContext.busy=true
    SetNuiFocus(true,true)
    menuVersion=menuVersion+1
    SendNUIMessage({action='open',title=C.title,products=C.products,pending=pending,waiting=busy,refresh=watching})
    if watching then TriggerServerEvent(C.resource..':watch',menuVersion) end
    trace('menu','opened')
    if restored and pending and not C.byId[pending.productId] and not busy and C.framework~='feather' then
        submit(pending.productId)
    end
end

if watching then
    RegisterNetEvent(C.resource..':stock',function(version,remaining)
        if not active or version~=menuVersion or type(remaining)~='table' then return end
        SendNUIMessage({action='stock',remaining=remaining})
    end)
end

local function removeHorse()
    if horse and DoesEntityExist(horse) then DeleteEntity(horse) end
    horse=nil
end
local function beginRental(model,seconds)
    if not model or not seconds or seconds<=0 then return end
    CreateThread(function()
        local hash=GetHashKey(model)
        RequestModel(hash)
        local start=GetGameTimer()
        while not HasModelLoaded(hash) and GetGameTimer()-start<8000 and not stop do Wait(50) end
        if stop or not HasModelLoaded(hash) then
            SetModelAsNoLongerNeeded(hash)
            return hint('Horse unavailable. Keep your receipt and check the model.')
        end
        removeHorse()
        local p=C.location
        horse=CreatePed(hash,p.x+2,p.y,p.z,p.heading,false,false,false,false)
        SetModelAsNoLongerNeeded(hash)
        if not horse or not DoesEntityExist(horse) then return hint('Horse unavailable. Check the rental record.') end
        SetEntityAsMissionEntity(horse,true,true)
        Citizen.InvokeNative(0x283978A15512B2FE,horse,true) -- SetRandomOutfitVariation
        local rented=horse
        SetTimeout(seconds*1000,function() if horse==rented then removeHorse() end end)
    end)
end
if C.recipe=='delivery' or C.recipe=='rental' then
    RegisterNetEvent(C.resource..':progress',function(progress)
        if not near(C.location) or type(progress)~='table' then return end
        if progress.parcel then hint('Take the parcel to '..C.destination.label)
        elseif not horse then beginRental(progress.item,progress.leaseSeconds) end
    end)
end
local function reply(result)
    if not pending or type(result)~='table' or pending.requestId~=result.requestId then return end
    busy=false
    trace('reply',result.code)
    if result.code~='busy' and result.code~='timeout' and result.code~='recovery' then
        pending=nil
        restored=false
        DeleteResourceKvp(pendingKey)
    end
    if (result.ok or result.code=='already_rented') and C.recipe=='rental' then beginRental(result.item,result.leaseSeconds) end
    SendNUIMessage({action='result',result=result,pending=pending})
    if not active then hint(result.code=='started' and ('Take the parcel to '..C.destination.label) or result.code) end
end
RegisterNetEvent(C.resource..':result',reply)



submit=function(id)
    local item=C.byId[id]
    if busy then return {ok=false,code='busy'} end
    if not item and not (restored and pending and pending.productId==id and C.framework~='feather') then
        return {ok=false,code='invalid'}
    end
    if pending and pending.productId~=id then return {ok=false,code='retry'} end
    if C.recipe=='dialogue' then
        local request=nextId()
        trace('menu','selected',request)
        trace('answer',id,request)
        return {ok=true,code='answer',message=item.answer}
    end
    if C.recipe=='rental' and not pending then
        if preparing then return {ok=false,code='busy'} end
        local hash=GetHashKey(item.item)
        if IsModelValid and not IsModelValid(hash) then return {ok=false,code='model'} end
        preparing=true
        RequestModel(hash)
        local start=GetGameTimer()
        while not HasModelLoaded(hash) and GetGameTimer()-start<8000 and not stop do Wait(50) end
        preparing=false
        local ready=HasModelLoaded(hash)
        SetModelAsNoLongerNeeded(hash)
        if stop or not ready or not active or not near(C.location) then return {ok=false,code='model'} end
    end
    if not pending then
        pending={productId=id,requestId=nextId()}
        if not persistRequest() then
            pending=nil
            return {ok=false,code='storage'}
        end
    end
    local current=pending.requestId
    busy=true
    if C.recipe~='delivery' then trace('menu','selected') end
    trace('submit',id)
    SetTimeout(20000,function()
        if pending and current==pending.requestId and busy then reply({requestId=current,ok=false,code='timeout'}) end
    end)
    if C.framework=='feather' then
        CreateThread(function() checkoutFeather(item,current) end)
    else
        TriggerServerEvent(C.resource..(restored and ':receipt' or ':order'),{productId=id,requestId=current})
    end
    return {pending=true,requestId=current}
end

if C.recipe~='zone' then
    local last=GetResourceKvpString(pendingKey)
    if last then
        local ok,value=pcall(json.decode,last)
        if ok and type(value)=='table' and type(value.requestId)=='string' and #value.requestId<=64
            and value.requestId:match('^[%w_%-]+$') and type(value.productId)=='string' and #value.productId<=64
            and C.recipe~='dialogue' and (C.framework~='feather' or C.byId[value.productId] and value.quoteId) then
            pending=value
            restored=true
        end
    end
end
RegisterNUICallback(C.callback,function(data,cb)
    if not active or not near(C.location) then return cb({ok=false,code='distance'}) end
    cb(submit(type(data)=='table' and data.productId or ''))
end)
RegisterNUICallback('close',function(_,cb) dismiss() cb({ok=true}) end)
if C.recipe=='delivery' then
    AddEventHandler(C.resource..':startDelivery',function()
        if not stop and not busy and near(C.location) then submit(C.products[1].id) end
    end)
elseif C.recipe~='zone' then
    AddEventHandler(C.resource..':open',openMenu)
end

local function act()
    if C.recipe=='delivery' then submit(C.products[1].id)
    elseif C.recipe=='zone' then hint(C.message)
    else openMenu() end
end
local group=scoutPromptContext.group
local label=CreateVarString(10,'LITERAL_STRING',C.title)
if C.recipe~='zone' then
    prompt=UiPromptRegisterBegin()
    UiPromptSetControlAction(prompt,C.input.control)
    UiPromptSetText(prompt,CreateVarString(10,'LITERAL_STRING',C.input.label))
    if C.input.hold then UiPromptSetHoldMode(prompt,C.input.ms)
    else UiPromptSetStandardMode(prompt,true) end
    UiPromptSetEnabled(prompt,false)
    UiPromptSetVisible(prompt,false)
    UiPromptSetGroup(prompt,group,0)
    UiPromptRegisterEnd(prompt)
end
CreateThread(function()
    local latched=false
    while not stop do
        local here=near(C.location) or (C.recipe=='delivery' and near(C.destination))
        if here and not inside then
            TriggerEvent(C.resource..':enter',C.location.id)
            if C.recipe=='zone' then
                local visit=nextId()
                trace('enter','inside',visit)
                hint(C.message)
                trace('notice','sent',visit)
            elseif (C.recipe=='rental' or C.recipe=='delivery') and near(C.location) then TriggerServerEvent(C.resource..':resume') end
        elseif not here and inside then
            TriggerEvent(C.resource..':exit',C.location.id)
            if active then dismiss() end
            latched=false
        end
        inside=here
        local show=here and not active and prompt~=nil
        if prompt and show~=scoutPromptContext.primary then
            UiPromptSetEnabled(prompt,show)
            UiPromptSetVisible(prompt,show)
            scoutPromptContext.primary=show
        end
        if show then
            UiPromptSetActiveGroupThisFrame(group,label,1,0,0,0)
            local done
            if C.input.hold then done=UiPromptHasHoldModeCompleted(prompt)
            else done=UiPromptHasStandardModeCompleted(prompt,0) end
            if done and not latched then act() end
            latched=done
        end
        Wait(here and 0 or 400)
    end
end)
AddEventHandler('onResourceStop',function(name)
    if name~=GetCurrentResourceName() then return end
    stop=true
    scoutPromptContext.stopped=true
    if prompt then UiPromptDelete(prompt) end
    removeHorse()
    dismiss()
end)
end
