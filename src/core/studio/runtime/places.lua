-- Linked locations, local events and client-side scenery.
do
local places=-- PLACE_DATA
local objects={}
local active={}
local stop=false
local function contains(p,pos)
    if p.kind=='blip' or p.kind=='circle' then
        return #(pos-vector3(p.x,p.y,p.z))<=p.radius
    end
    if pos.z<p.minZ or pos.z>p.maxZ then return false end
    if p.kind=='box' then
        local angle=math.rad(p.heading)
        local c,s=math.cos(angle),math.sin(angle)
        local dx,dy=pos.x-p.x,pos.y-p.y
        return math.abs(dx*c+dy*s)<=p.width/2 and math.abs(-dx*s+dy*c)<=p.length/2
    end
    local yes=false
    local b=p.points[#p.points]
    for _,a in ipairs(p.points) do
        if (a.y>pos.y)~=(b.y>pos.y) and pos.x<(b.x-a.x)*(pos.y-a.y)/(b.y-a.y)+a.x then yes=not yes end
        b=a
    end
    return yes
end
local function remove(id)
    local entity=objects[id]
    if entity and entity~=true and DoesEntityExist(entity) then DeleteEntity(entity) end
    objects[id]=nil
end
local function spawn(p)
    local hash=GetHashKey(p.model)
    objects[p.id]=true
    CreateThread(function()
        RequestModel(hash)
        local start=GetGameTimer()
        while not stop and not HasModelLoaded(hash) and GetGameTimer()-start<8000 do Wait(50) end
        local entity
        if not stop and HasModelLoaded(hash) and objects[p.id] then
            if p.role=='ped' then
                entity=CreatePed(hash,p.x,p.y,p.z,p.heading,false,false,false,false)
            elseif p.role=='vehicle' then
                entity=CreateVehicle(hash,p.x,p.y,p.z,p.heading,false,false,false,false)
            else
                entity=CreateObject(hash,p.x,p.y,p.z,false,false,false,false,false)
            end
        end
        SetModelAsNoLongerNeeded(hash)
        if not entity or entity==0 or not DoesEntityExist(entity) then
            if not stop and objects[p.id] then
                print('Could not load scenery at '..p.label..'. Check the model and height.')
                Wait(10000)
            end
            objects[p.id]=nil
            return
        end
        objects[p.id]=entity
        SetEntityAsMissionEntity(entity,true,true)
        SetEntityHeading(entity,p.heading)
        if p.role=='ped' then Citizen.InvokeNative(0x283978A15512B2FE,entity,true) end
        if p.freeze then FreezeEntityPosition(entity,true) end
    end)
end
CreateThread(function()
    while not stop do
        local pos=GetEntityCoords(PlayerPedId())
        local delay=250
        for _,p in ipairs(places) do
            if p.model then
                local distance=#(pos-vector3(p.x,p.y,p.z))
                if distance<=p.streamDistance and not objects[p.id] then spawn(p)
                elseif distance>p.streamDistance+10 and p.cleanup=='leave' then remove(p.id) end
            end
            if p.events then
                local here=contains(p,pos)
                if here and not active[p.id] and p.events.enter then TriggerEvent(p.events.enter,p.id) end
                if not here and active[p.id] and p.events.exit then TriggerEvent(p.events.exit,p.id) end
                if here and p.events.interact then
                    delay=0
                    if IsControlJustPressed(0,0x760A9C6F) then TriggerEvent(p.events.interact,p.id) end
                end
                active[p.id]=here
            end
        end
        Wait(delay)
    end
end)
AddEventHandler('onResourceStop',function(res)
    if res~=GetCurrentResourceName() then return end
    stop=true
    for _,p in ipairs(places) do
        if active[p.id] and p.events and p.events.exit then TriggerEvent(p.events.exit,p.id) end
        remove(p.id)
    end
end)
end