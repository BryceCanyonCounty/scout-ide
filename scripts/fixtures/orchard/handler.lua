-- Quote only. The player keeps their money and receives no item.
RegisterNetEvent('orchard:buy', function(item)
    if item == 'bread' then
        TriggerClientEvent('orchard:reply', source, item, Config.Bread)
    end
end)
