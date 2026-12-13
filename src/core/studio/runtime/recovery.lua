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