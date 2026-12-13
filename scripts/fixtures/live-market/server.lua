-- No remote test commands. Only the console of this disposable instance can control the fixture.
local C=ScoutActivity
local function report(msg) print('[market-__TAG__] '..msg) end
local function verify(src)
    local wallet=exports.scout_market_wallet
    local account=wallet:ScoutAccount(src)
    local product=C.products[1]
    local held=wallet:ScoutCount(src,account,product.item)
    local balance=wallet:ScoutBalance(src,account)
    local stock=GetResourceKvpString('sold:'..product.id)
    local sold=stock and json.decode(stock).count or 0
    report(('STATE balance=%d held=%d sold=%d'):format(balance,held,sold))
end
RegisterCommand('fixture___TAG__',function(src,args)
    if src~=0 then return end
    local players=GetPlayers()
    if #players~=1 then return report('Waiting for a single local client') end
    local player=tonumber(players[1])
    local op=args[1]
    if op=='state' then verify(player)
    elseif op=='buy' or op=='hold' or op=='retry' then
        TriggerClientEvent(C.resource..':fixture',player,op,args[2])
    end
end,true)
report('LOADED '..C.revision)
