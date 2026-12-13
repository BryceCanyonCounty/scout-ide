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
    local function submit(id,request)
        source=id
        testBox[id]=nil
        testBox.handlers[C.resource..':order']({productId=p.id,requestId=request})
        source=testBuyer
        return testBox[id] and testBox[id][1]
    end
    local function checkBuyer(id,cash,held)
        local account=service:ScoutAccount(id)
        assert(service:ScoutBalance(id,account)==cash,'other_cash')
        assert(service:ScoutCount(id,account,p.item)==held,'other_items')
    end
    if which=='stale' then
        assert(submit(61002,'s0-0_outdated').code=='changed','stale')
        checkBuyer(61002,50,0)
        return
    end
    if which=='refused' then
        for _=1,2 do
            assert(submit(61003,key..'-refusal').code=='refunded','refund')
            checkBuyer(61003,50,0)
            inspect(45,1,1)
        end
        return
    end
    if which=='uncertain' then
        for _=1,2 do
            assert(submit(61004,key..'-unknown').code=='recovery','uncertain')
            checkBuyer(61004,45,1)
        end
        assert(submit(61002,key..'-held').code=='stock_review','held')
        checkBuyer(61002,50,0)
        return
    end
    if which=='review' then
        local other=61004
        assert(submit(61002,key..'-held').code=='stock_review','lost_hold')
        assert(submit(other,key..'-unknown').code=='recovery','recovery')
        checkBuyer(other,45,1)
        testBox.review(0,{tostring(other),'reviewed',key..'-unknown','45'})
        assert(submit(61002,key..'-held').code=='stock_review','no_stock_decision')
        local account=service:ScoutAccount(other)
        -- The operator reverses the test sale through the wallet first.
        assert(service:ScoutChangeItem(other,account,p.item,-1))
        assert(service:ScoutChangeBalance(other,account,5))
        testBox.review(0,{tostring(other),'reviewed',key..'-unknown','50','returned'})
        assert(submit(other,key..'-unknown').code=='reviewed','closed')
        checkBuyer(other,50,0)
        inspect(45,1,1)
        return
    end
    if which=='race' then
        local completed,started=false,false
        testBox.reports={}
        CreateThread(function()
            started=true
            testBox.handlers[C.resource..':order']({productId=p.id,requestId=key..'-2'})
            completed=true
        end)
        for _=1,80 do if started then break end Wait(10) end
        assert(started and not completed,'overlap')
        local contender=submit(61002,key..'-parallel')
        assert(contender and contender.code=='busy','race_lock')
        for _=1,400 do if completed then break end Wait(10) end
        assert(completed and testBox.reports[C.resource..':result'][1].code=='complete','winner')
        assert(submit(61002,key..'-parallel').code=='sold','race_remaining')
        checkBuyer(61002,50,0)
        inspect(40,2,2)
        return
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
    if not ({stale=true,refused=true,uncertain=true,review=true,race=true,logic=true,readfail=true,writefail=true,initial=true,one=true,two=true,first=true,retry=true,reopen=true,second=true,old=true,sold=true})[phase] then return end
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
