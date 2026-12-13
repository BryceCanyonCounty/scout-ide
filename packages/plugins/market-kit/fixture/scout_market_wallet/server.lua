-- Isolated practice credits. Does not use a framework economy.
local function owner(src)
    return GetPlayerIdentifierByType(src,'license')
end
local function read(src,id)
    if not id or id~=owner(src) then error('session_changed') end
    local raw=GetResourceKvpString(id)
    if not raw then return {balance=50,items={}} end
    return json.decode(raw)
end
local function save(id,state)
    local raw=json.encode(state)
    SetResourceKvp(id,raw)
    return GetResourceKvpString(id)==raw
end
exports('ScoutAccount',function(src) return owner(src),'visitor' end)
exports('ScoutBalance',function(src,id) return read(src,id).balance end)
exports('ScoutCount',function(src,id,item) return read(src,id).items[item] or 0 end)
exports('ScoutFits',function(src,id,item,n) return (read(src,id).items[item] or 0)+n<=10 end)
exports('ScoutChangeBalance',function(src,id,n)
    local wallet=read(src,id)
    if wallet.balance+n<0 then return false end
    wallet.balance=wallet.balance+n
    return save(id,wallet)
end)
exports('ScoutChangeItem',function(src,id,item,n)
    local wallet=read(src,id)
    local count=(wallet.items[item] or 0)+n
    if count<0 or count>10 then return false end
    wallet.items[item]=count
    return save(id,wallet)
end)
