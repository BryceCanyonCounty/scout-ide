-- Training fixture. Ask the server for a quote only.
RegisterCommand('fruitstand', function()
    SetNuiFocus(true, true)
    SendNUIMessage({ show = true })
end, false)

RegisterNUICallback('buy', function(data, cb)
    TriggerServerEvent('orchard:byu', data.item)
    cb({sent = true})
end)

RegisterNetEvent('orchard:reply', function(item, price)
    SendNUIMessage({item = item, price = price})
end)

RegisterNUICallback('close', function(_, cb)
    SetNuiFocus(false, false)
    cb({ok = true})
end)
