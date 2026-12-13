-- All balance and inventory decisions stay on the server. A positive response needs observable evidence.
local function accountFor(src)
    if C.adapter then
        local service=exports[C.adapter]
        local id,job=service:ScoutAccount(src)
        if type(id)~='string' or not id:match('^[%w_:%-]+$') or #id>60 then return end
        local function same()
            if service:ScoutAccount(src)~=id then error('session_changed') end
        end
        return {
            id=C.adapter..':'..id,job=job,
            cash=function() same() return service:ScoutBalance(src,id) end,
            count=function(item) same() return service:ScoutCount(src,id,item) end,
            fits=function(item,n) same() return service:ScoutFits(src,id,item,n)==true end,
            change=function(amount) same() return service:ScoutChangeBalance(src,id,amount)==true end,
            give=function(item,n) same() return service:ScoutChangeItem(src,id,item,n)==true end,
        }
    end
    if C.framework == 'standalone' then
        local id = GetPlayerIdentifierByType(src, 'license')
        if not id then return end
        local key = 'wallet:' .. id
        local wallet = readRecord(key) or {cash=C.startingCash, items=C.recipe=='craft' and {[C.ingredient]=C.units*3} or {}}
        local function same()
            if GetPlayerIdentifierByType(src,'license')~=id then error('session_changed') end
        end
        local function persist() saveRecord(key, wallet) return true end
        return {
            id=id, cash=function() same() return wallet.cash end,
            change=function(amount)
                same()
                if wallet.cash + amount < 0 then return false end
                wallet.cash = wallet.cash + amount
                return persist()
            end,
            count=function(item) same() return wallet.items[item] or 0 end,
            fits=function(item,n) return (wallet.items[item] or 0) + n <= 1000 end,
            give=function(item,n)
                same()
                if (wallet.items[item] or 0) + n < 0 then return false end
                wallet.items[item] = (wallet.items[item] or 0) + n
                return persist()
            end,
        }
    end
    if C.framework == 'vorp' or C.framework == 'bcc' then
        local core = exports.vorp_core:GetCore()
        local function character()
            local user = core.getUser(src)
            return user and user.getUsedCharacter
        end
        local current = character()
        if not current or not current.charIdentifier then return end
        local function same()
            local player = character()
            if not player or player.charIdentifier ~= current.charIdentifier then error('session_changed') end
            return player
        end
        return {
            id='vorp-' .. current.charIdentifier, job=current.job,
            cash=function() return tonumber(same().money) end,
            change=function(amount)
                local char = same()
                if amount < 0 then return char.removeCurrency(0, -amount) end
                return char.addCurrency(0, amount)
            end,
            fits=function(item,n) same() return exports.vorp_inventory:canCarryItem(src,item,n) == true end,
            count=function(item) same() return exports.vorp_inventory:getItemCount(src,false,item) end,
            give=function(item,n)
                same()
                if n < 0 then return exports.vorp_inventory:subItem(src,item,-n) end
                return exports.vorp_inventory:addItem(src,item,n,{})
            end,
        }
    end
    if C.framework == 'rsg' then
        local core = exports['rsg-core']:GetCoreObject()
        local current = core.Functions.GetPlayer(src)
        if not current or not current.PlayerData.citizenid then return end
        local function same()
            local player = core.Functions.GetPlayer(src)
            if not player or player.PlayerData.citizenid ~= current.PlayerData.citizenid then error('session_changed') end
            return player
        end
        return {
            id='rsg-' .. current.PlayerData.citizenid, job=(current.PlayerData.job or {}).name,
            cash=function() return tonumber(same().PlayerData.money.cash) end,
            change=function(amount)
                if amount < 0 then return same().Functions.RemoveMoney('cash',-amount,C.resource) end
                return same().Functions.AddMoney('cash',amount,C.resource)
            end,
            fits=function(item,n) same() return exports['rsg-inventory']:CanAddItem(src,item,n) == true end,
            count=function(item) same() return exports['rsg-inventory']:GetItemCount(src,item) end,
            give=function(item,n)
                local f = same().Functions
                if n < 0 then return f.RemoveItem(item,-n,nil,C.resource) end
                return f.AddItem(item,n,nil,{},C.resource)
            end,
        }
    end
end
