-- Assertions run against real exports, KVP storage, the transaction handler and SQL.
local C=ScoutActivity
local key='experiment-__TAG__'
local function pulse(s) print('MARKET__TAG__ '..s) end
local function exercise(which)
    local p=C.products[1]
    local service=exports.scout_market_wallet
    local owner=service:ScoutAccount(testBuyer)
    local function inspect(cash,held,sold)
        assert(service:ScoutBalance(testBuyer,owner)==cash,'balance')
        assert(service:ScoutCount(testBuyer,owner,p.item)==held,'bag')
        local stock=GetResourceKvpString('sold:'..p.id)
        assert((stock and json.decode(stock).count or 0)==sold,'sold')
        if testBox.deliver then return end -- Browser exercises the actual subscription.
        testBox.handlers[C.resource..':watch'](1)
        local qty=testBox.reports[C.resource..':stock'][2]
        assert(qty[p.id]==p.stock-sold,'stock')
    end
    if which=='logic' or which=='readfail' or which=='writefail' then exerciseLogic(which) return end
    if which=='initial' then inspect(50,0,0) return end
    if which=='one' then inspect(45,1,1) return end
    if which=='two' then inspect(40,2,2) return end
    local purchase=which=='second' and key..'-2' or which=='sold' and key..'-3' or key
    testBox.reports={}
    testBox.handlers[C.resource..':order']({productId=p.id,requestId=purchase,price=999,quantity=22})
    local resp=testBox.reports[C.resource..':result'][1]
    assert(resp.requestId==purchase,'request')
    if which=='sold' then
        assert(resp.code=='sold' and not resp.ok and resp.remaining==0,'soldout')
    else
        assert(resp.ok and resp.code=='complete','completion')
        assert(resp.quantity==1 and resp.price==5,'server_price')
        assert(not not resp.replay==(which=='retry' or which=='reopen' or which=='old'),'replay')
        assert(not not resp.receiptPending==(which=='first'),'receipt')
        assert(resp.remaining==((which=='second' or which=='old') and 0 or 1),'remaining')
    end
    if which=='second' or which=='sold' or which=='old' then inspect(40,2,2) else inspect(45,1,1) end
end
RegisterCommand('market___TAG__',function(src,args)
    if src~=0 then return end
    local phase=args[1]
    if not ({logic=true,readfail=true,writefail=true,initial=true,one=true,two=true,first=true,retry=true,reopen=true,second=true,old=true,sold=true})[phase] then return end
    local ok,reason=pcall(exercise,phase)
    if ok then pulse('PASS '..phase) else
        pulse('FAIL '..phase..' '..(tostring(reason):match(':%d+: ([a-z_]+)$') or 'lua_error'))
    end
end,true)
AddEventHandler('onResourceStop',function(r) if r==C.resource then pulse('STOPPED') end end)
if C.driver=='feather-mysql' then
    CreateThread(function()
        for _=1,30 do
            local ok,n=pcall(DB.value,'SELECT 1')
            if ok and tonumber(n)==1 then pulse('READY') return end
            Wait(250)
        end
        pulse('FAIL initial database')
    end)
else
    MySQL.ready(function() pulse('READY') end)
end
