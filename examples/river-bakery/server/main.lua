-- The request contains only the product ID and a retry key. Never trust a client price or quantity.
do
local C = ScoutActivity
local function readRecord(key)
    local bytes = GetResourceKvpString(key)
    if not bytes then return nil end
    local row = json.decode(bytes)
    if type(row) ~= 'table' then error('unreadable_record') end
    return row
end

local function saveRecord(key, value)
    local bytes = json.encode(value)
    if not bytes then error('storage') end
    SetResourceKvp(key, bytes)
    if GetResourceKvpString(key) ~= bytes then error('storage') end
end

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


local function writeReceipt(order, create)
    if C.receipt ~= 'sql' then return true end
    local stmt, args
    if create then
        stmt = 'INSERT INTO ' .. C.tableName .. ' (purchase_id,customer,product,item,quantity,amount,state,balance) VALUES (?,?,?,?,?,?,?,?)'
        args = {order.id,order.owner,order.product,order.item,order.quantity,order.amount,order.state,order.balance}
    else
        stmt = 'UPDATE ' .. C.tableName .. ' SET state=?,balance=? WHERE purchase_id=? AND customer=?'
        args = {order.state,order.balance,order.id,order.owner}
    end
    local ok, result = pcall(function()
        if C.driver == 'feather-mysql' then
            if create then return DB.insert(stmt,table.unpack(args)) end
            return DB.exec(stmt,table.unpack(args))
        end
        if C.driver == 'feathersql' then
            if create then return exports['feather-sql']:insert(stmt,args) end
            return exports['feather-sql']:update(stmt,args)
        end
        if create then return MySQL.insert.await(stmt,args) end
        return MySQL.update.await(stmt,args)
    end)
    if not ok or type(result)~='number' then return false end
    if result>0 then return true end
    if create then return false end
    -- A previous write may already have succeeded before the journal was updated.
    local checked,rows=pcall(function()
        local query='SELECT state,balance FROM '..C.tableName..' WHERE purchase_id=? AND customer=?'
        local params={order.id,order.owner}
        if C.driver=='feather-mysql' then return DB.query(query,table.unpack(params)) end
        if C.driver=='feathersql' then return exports['feather-sql']:query(query,params) end
        return MySQL.query.await(query,params)
    end)
    -- The operator can resolve an intent written immediately before a crash
    -- at SQL insertion. Only insert when the exact row is confirmed absent.
    if order.state=='reviewed' and checked and type(rows)=='table' and next(rows)==nil then
        return writeReceipt(order,true)
    end
    return checked and type(rows)=='table' and #rows==1 and rows[1].state==order.state and tonumber(rows[1].balance)==order.balance
end

local function near(src,place)
    if not place then return false end
    local ped = GetPlayerPed(src)
    if not ped or ped == 0 then return false end
    local v = GetEntityCoords(ped)
    return v and #(v-vector3(place.x,place.y,place.z)) <= place.radius + 0.75
end
local function openNow()
    local hour = os.date('!*t').hour
    local a,b = C.hours.open,C.hours.close
    if a==b then return true end
    if a<b then return hour>=a and hour<b end
    return hour>=a or hour<b
end
local function trace(id,stage,code)
    local row={requestId=id,stage=stage,code=code,revision=C.revision,resource=C.resource}
    TriggerEvent(C.resource..':scout:trace',row)
    TriggerEvent('scout-hmr:activity',row)
end

-- Subscribers get only remaining quantities. Each reopening has its own version.
local subscribers={}
local function stockLeft(product)
    local sold=(readRecord('sold:'..product.id) or {}).count or 0
    return math.max(0,product.stock-sold)
end
RegisterNetEvent(C.resource..':watch',function(version)
    local src=source
    subscribers[src]=nil
    if type(version)~='number' or version%1~=0 or version<1 or not near(src,C.location) then return end
    local remaining={}
    for _,product in ipairs(C.products) do
        if product.stock~=nil then remaining[product.id]=stockLeft(product) end
    end
    subscribers[src]=version
    TriggerClientEvent(C.resource..':stock',src,version,remaining)
end)
AddEventHandler('playerDropped',function() subscribers[source]=nil end)
local function publishStock(product,remaining)
    for src,version in pairs(subscribers) do
        if near(src,C.location) then
            TriggerClientEvent(C.resource..':stock',src,version,{[product.id]=remaining})
        else subscribers[src]=nil end
    end
end

local players, products = {}, {}
-- Durable outbox. Only the receipt is retried, never a payment or an item grant.
local function orderKey(owner,id) return 'order:'..owner..':'..id end
local function commitReceipt(order,skipSql)
    local key=orderKey(order.owner,order.id)
    local queue='receipt:'..key
    order.receiptPending=C.receipt=='sql' and not skipSql
    -- Publish the queue key first. An interruption can leave an extra queue
    -- entry, but cannot hide a terminal receipt from the recovery worker.
    if order.receiptPending then saveRecord(queue,{key=key,tableName=C.tableName}) end
    saveRecord(key,order)
    if order.receiptPending then
        if writeReceipt(order,false) then
            order.receiptPending=false
            saveRecord(key,order)
            DeleteResourceKvp(queue)
        end
    end
end
local function replayReceipt(key,order)
    if not order or not order.receiptPending or C.receipt~='sql' then return end
    if writeReceipt(order,false) then
        -- A console review may have changed the decision during the database call.
        local current=readRecord(key)
        if not current or current.state~=order.state or not current.receiptPending then return end
        order.receiptPending=false
        saveRecord(key,order)
        DeleteResourceKvp('receipt:'..key)
        trace(order.id,'receipt','synchronized')
    end
end
local function drainQueue()
    local handle=StartFindKvp('receipt:')
    if not handle or handle==-1 then return end
    local batch={}
    while true do
        local k=FindKvp(handle)
        if not k then break end
        batch[#batch+1]=k
    end
    EndFindKvp(handle)
    for _,k in ipairs(batch) do
        local ok=pcall(function()
            local record=readRecord(k)
            if not record or record.tableName~=C.tableName then return end
            local order=readRecord(record.key)
            if not order or record.key~=orderKey(order.owner,order.id) then error('missing_order') end
            if players[order.owner] then return end
            if not order.receiptPending then return DeleteResourceKvp(k) end
            -- The SQL call can yield. Use the same lock as a player retry or
            -- operator review, including when the database driver throws.
            players[order.owner]=true
            local synchronized=pcall(replayReceipt,record.key,order)
            players[order.owner]=nil
            if not synchronized then error('update_failed') end
        end)
        if not ok then print('A queued receipt could not be read. Check this resource’s server storage.') end
        Wait(20)
    end
end
if C.receipt=='sql' then
    local function tick()
        if not pcall(drainQueue) then print('Receipt retry unavailable. Check server storage.') end
        SetTimeout(60000,tick)
    end
    SetTimeout(10000,tick)
end

-- Inspect an unresolved intent from the server console only. No automated second payment.
-- Acknowledge an external repair with the exact request ID and the verified final balance.
local function review(account,args)
    local active=readRecord('active:'..account.id)
    if not active or not active.id then return print('No unresolved order for this player.') end
    local key=orderKey(account.id,active.id)
    local order=readRecord(key)
    if not order then return print('Missing intent. Restore the server journal from backup.') end
    local cash=account.cash()
    print(('Request %s / %s / %s x %s / amount %s / balance %s now %s'):format(
        order.id,order.state,order.item,order.quantity,order.amount,order.before or order.balance,cash))
    if (order.state~='pending' and order.state~='recovery') or args[2]~='reviewed'
        or args[3]~=order.id or tonumber(args[4])~=cash then
        return print('Verify the wallet, bag, stock and progress first. Correct any discrepancy externally, then confirm with reviewed, the request ID and current balance.')
    end
    local holdKey='stock-hold:'..order.product
    local hold=readRecord(holdKey)
    local reserved=hold and hold.id==order.id and hold.owner==account.id
    if reserved then
        local decision=args[5]
        if decision~='delivered' and decision~='returned' then
            return print('Check the last unit. Append delivered if the customer kept it, or returned if the sale was reversed.')
        end
        local stockKey='sold:'..order.product
        local sold=(readRecord(stockKey) or {}).count or 0
        if sold~=hold.sold and sold~=hold.sold+1 then
            return print('Stock changed during review. Reconcile server storage before continuing.')
        end
        -- Write the absolute count. A retry after an interrupted review must
        -- not count the sale again. No wallet or inventory export is called.
        local count=hold.sold+(decision=='delivered' and 1 or 0)
        saveRecord(stockKey,{count=count})
        order.stockDecision=decision
        local product=C.byId[order.product]
        if product and product.stock then
            order.remaining=math.max(0,product.stock-count)
            publishStock(product,order.remaining)
        end
    end
    order.previousState=order.state
    order.state='reviewed'
    order.balance=cash
    order.reviewedAt=os.time()
    commitReceipt(order,false)
    if reserved then saveRecord(holdKey,{}) end
    saveRecord('active:'..account.id,{})
    trace(order.id,'recovery','reviewed')
    print('Review recorded. No currency or inventory was changed.')
end
local function inspectOrder(src,args)
    if src~=0 then return end
    local player=tonumber(args[1])
    if not player then return print('Supply the current server ID.') end
    local connected,account=pcall(accountFor,player)
    if not connected or not account then return print('Reconnect the player first. Supply the current server ID.') end
    if players[account.id] then return print('A request is still in progress.') end
    players[account.id]=true
    local ok=pcall(review,account,args)
    players[account.id]=nil
    if not ok then print('Review could not be recorded. Check the journal.') end
end
RegisterCommand(C.resource..'_review_order',inspectOrder,true)

local function outcome(order)
    return {ok=order.state=='complete',code=order.state,productId=order.product,price=order.amount,
        quantity=order.quantity,balance=order.balance,item=order.item,remaining=order.remaining,
        leaseSeconds=order.expires and math.max(0,order.expires-os.time()),receiptPending=order.receiptPending,requestId=order.id}
end
local function failed(code)
    return {ok=false,code=code}
end

-- A thrown call may already have had an effect. Verify the delta before considering a refund.
local function change(read, apply, amount)
    local before = read()
    if type(before)~='number' then return 'unknown' end
    if amount==0 then return 'done' end
    local called, accepted = pcall(apply,amount)
    local checked, after = pcall(read)
    if not checked or type(after)~='number' then return 'unknown' end
    if after==before then return 'unchanged' end
    if after~=before+amount or not called or accepted==false then return 'unknown' end
    return 'done'
end

local function purchase(src,account,p,id,lookup)
    local key = 'order:'..account.id..':'..id
    local saved = readRecord(key)
    if saved then
        if saved.product~=p.id then return failed('conflict') end
        if saved.state=='pending' then return failed('recovery') end
        replayReceipt(key,saved)
        trace(id,'replay',saved.state)
        local result=outcome(saved)
        -- Replaying an old receipt must not put stock back into the menu.
        if p.stock~=nil then result.remaining=stockLeft(p) end
        result.replay=true
        return result
    end
    -- A lookup after restart never creates a new payment, including if the
    -- player reconnected as another character or moved to another server.
    if lookup then return failed('unconfirmed') end
    local version=id:match('^s(%d+%-%d+)_')
    if version and version~=C.revision:match('%.(%d+%.%d+)$'):gsub('%.','-') then return failed('changed') end
    local unfinished = readRecord('active:'..account.id)
    if unfinished and unfinished.id then
        local prior=readRecord('order:'..account.id..':'..unfinished.id)
        if not prior or prior.state=='pending' or prior.state=='recovery' then return failed('recovery') end
    end
    local progressKey = 'progress:'..account.id
    local progress = readRecord(progressKey) or {}
    local delivery = C.recipe=='delivery'
    local craft = C.recipe=='craft'
    local rental = C.recipe=='rental'
    local place = delivery and progress.parcel and C.destination or C.location
    if not near(src,place) then return failed('distance') end
    if not openNow() then return failed('closed') end
    if C.role~='' and C.role~=account.job then return failed('role') end
    if delivery and not progress.parcel then
        saveRecord(progressKey,{parcel=true,started=os.time(),product=p.id,requestId=id})
        saveRecord(key,{id=id,owner=account.id,product=p.id,state='started'})
        trace(id,'pickup','started')
        return failed('started')
    end
    if delivery and (progress.requestId==id or progress.product~=p.id) then return failed('conflict') end
    if rental and (progress.expires or 0)>os.time() then
        return {ok=false,code='already_rented',item=progress.model,leaseSeconds=progress.expires-os.time()}
    end
    local holdKey='stock-hold:'..p.id
    local hold=readRecord(holdKey)
    if hold and hold.id then
        -- A restart can leave the lock behind after saving the final receipt.
        local prior=readRecord(orderKey(hold.owner,hold.id))
        if not prior or prior.state=='pending' or prior.state=='recovery' then
            return failed('stock_review')
        end
        saveRecord(holdKey,{})
    end
    local stockKey='sold:'..p.id
    local sold = (readRecord(stockKey) or {}).count or 0
    if p.stock and sold>=p.stock then return {ok=false,code='sold',productId=p.id,remaining=0} end
    local cash = account.cash()
    if type(cash)~='number' then return failed('session') end
    if not delivery and cash<p.price then return failed('low') end
    if not delivery and not rental and not account.fits(p.item,p.quantity) then return failed('full') end
    if craft and (account.count(C.ingredient) or 0)<C.units then return failed('materials') end

    local order={id=id,product=p.id,owner=account.id,item=p.item,quantity=p.quantity,
        amount=p.price,state='pending',before=cash,balance=cash,revision=C.revision}
    -- A durable intent is stored before touching either account. A restart cannot replay a debit.
    saveRecord(key,order)
    saveRecord('active:'..account.id,{id=id})
    trace(id,'validate','ready')
    local function finish(state,skipSql)
        order.state=state
        order.balance=account.cash()
        commitReceipt(order,skipSql)
        if p.stock and state~='recovery' then saveRecord(holdKey,{}) end
        if state~='recovery' then saveRecord('active:'..account.id,{}) end
        trace(id,'receipt',order.receiptPending and 'pending' or state)
        return outcome(order)
    end
    if not writeReceipt(order,true) then return finish('storage',true) end
    -- A grant can take effect and then report failure. Pause this product
    -- until the operator reconciles stock, including across a resource restart.
    if p.stock then saveRecord(holdKey,{id=id,owner=account.id,sold=sold}) end
    trace(id,'journal',C.receipt=='sql' and 'sql' or 'local')
    local function itemDelta(item,n)
        return change(function() return account.count(item) end,
            function(amount) return account.give(item,amount) end,n)
    end
    if craft then
        local used=itemDelta(C.ingredient,-C.units)
        trace(id,'materials',used)
        if used~='done' then return finish(used=='unchanged' and 'materials' or 'recovery') end
    end
    local function restoreMaterials()
        if not craft then return true end
        local restored=itemDelta(C.ingredient,C.units)
        trace(id,'restore',restored)
        return restored=='done'
    end
    local charge=change(account.cash,account.change,delivery and p.price or -p.price)
    trace(id,delivery and 'reward' or 'charge',charge)
    if charge~='done' then
        if charge=='unchanged' and restoreMaterials() then return finish('charge') end
        return finish('recovery')
    end
    if delivery then
        saveRecord(progressKey,{})
    elseif rental then
        order.expires=os.time()+C.minutes*60
        saveRecord(progressKey,{expires=order.expires,model=p.item,requestId=id})
        trace(id,'lease','started')
    else
        local grant=itemDelta(p.item,p.quantity)
        trace(id,'grant',grant)
        if grant=='unchanged' then
            local refund=change(account.cash,account.change,p.price)
            trace(id,'refund',refund)
            if refund=='done' and restoreMaterials() then return finish('refunded') end
            return finish('recovery')
        end
        if grant~='done' then return finish('recovery') end
    end
    if p.stock then
        saveRecord(stockKey,{count=sold+1})
        order.remaining=p.stock-sold-1
        publishStock(p,order.remaining)
    end
    return finish('complete')
end

local function handleOrder(src,request,lookup)
    if type(request)~='table' or type(request.requestId)~='string' or #request.requestId>64
        or not request.requestId:match('^[%w_%-]+$') then return end
    local id=request.requestId
    local function respond(result)
        result.requestId=id
        trace(id,'response',result.code)
        TriggerClientEvent(C.resource..':result',src,result)
    end
    trace(id,'receive','received')
    if type(request.productId)~='string' or #request.productId>64 then return respond(failed('invalid')) end
    local product=C.byId[request.productId] or (lookup and {id=request.productId})
    if not product then return respond(failed('invalid')) end
    local connected,account=pcall(accountFor,src)
    if not connected or not account then return respond(failed('session')) end
    if players[account.id] or products[product.id] then return respond(failed('busy')) end
    players[account.id],products[product.id]=true,true
    local ok,result=pcall(purchase,src,account,product,id,lookup)
    players[account.id],products[product.id]=nil,nil
    if not ok then
        print('Purchase '..id..' requires reconciliation. Check the order journal before retrying.')
        return respond(failed('recovery'))
    end
    local current,owner=pcall(accountFor,src)
    if not current or not owner or owner.id~=account.id then return end
    respond(result)
end
RegisterNetEvent(C.resource..':order',function(request) handleOrder(source,request,false) end)
RegisterNetEvent(C.resource..':receipt',function(request) handleOrder(source,request,true) end)
if C.recipe=='rental' or C.recipe=='delivery' then
    RegisterNetEvent(C.resource..':resume',function()
        local src=source
        local account=accountFor(src)
        if not account or not near(src,C.location) then return end
        local progress=readRecord('progress:'..account.id)
        if not progress or not progress.requestId then return end
        if progress.parcel then
            TriggerClientEvent(C.resource..':progress',src,{parcel=true})
        elseif progress.expires and progress.expires>os.time() then
            TriggerClientEvent(C.resource..':progress',src,{item=progress.model,leaseSeconds=progress.expires-os.time()})
        end
    end)
end
end

