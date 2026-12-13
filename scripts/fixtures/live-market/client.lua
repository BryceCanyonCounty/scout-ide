-- Test-only input driver for the private Scout fixture. Never packaged by Studio.
local C=ScoutActivity
local prefix='[market-__TAG__] '
local function report(msg) print(prefix..msg) end
local function focused()
    return type(IsNuiFocused)=='function' and IsNuiFocused()
end
RegisterNUICallback('fixtureObserved',function(data,ack)
    ack({ok=true})
    if data.stage=='button' then
        report('BUTTON '..tostring(data.matches)..' focus='..tostring(focused()))
    elseif data.stage=='result' then
        report('UI '..tostring(data.code)..' body='..tostring(data.matches)..' request='..tostring(data.id))
        SetTimeout(600,function() report('CLOSED focus='..tostring(focused())) end)
    end
end)
RegisterNetEvent(C.resource..':result',function(result)
    if result.replay then
        report('REPLAY '..tostring(result.code)..' balance='..tostring(result.balance)..' remaining='..tostring(result.remaining)..' request='..tostring(result.requestId))
    end
end)
RegisterNetEvent(C.resource..':fixture',function(op,id)
    if op=='retry' then
        TriggerServerEvent(C.resource..':order',{productId=C.products[1].id,requestId=id})
    elseif op=='buy' or op=='hold' then
        CreateThread(function()
            local ped=PlayerPedId()
            local p=C.location
            SetEntityCoords(ped,p.x,p.y,p.z,false,false,false,false)
            FreezeEntityPosition(ped,true)
            Wait(2200)
            report('NEAR '..tostring(#(GetEntityCoords(ped)-vector3(p.x,p.y,p.z))<=p.radius))
            SendNUIMessage({action='fixture',method=op})
            Wait(250)
            TriggerEvent(C.resource..':open')
            SetTimeout(750,function()report('OPEN focus='..tostring(focused()))end)
            Wait(6500)
            FreezeEntityPosition(ped,false)
        end)
    end
end)
AddEventHandler('onResourceStop',function(r)
    if r==C.resource then FreezeEntityPosition(PlayerPedId(),false) end
end)
CreateThread(function()
    while not NetworkIsSessionStarted() or not DoesEntityExist(PlayerPedId()) do Wait(200) end
    Wait(3000)
    report('READY '..C.revision)
end)
