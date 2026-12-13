-- FOCUS_HELPER
AddEventHandler('onResourceStop',function(r)
    if r=='__RESOURCE__' then
        SetTimeout(850,function() print('[market-__TAG__] STOP focus='..tostring(focused())) end)
    end
end)
