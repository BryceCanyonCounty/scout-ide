-- Feather Shops 0.6.1 owns the atomic payment, inventory and receipt. Match the configured offer before paying.
local function checkoutFeather(item,id)
    local function finish(code,more)
        local result=more or {}
        result.requestId=id
        result.ok=code=='complete'
        result.code=code
        reply(result)
    end
    if not item.offerId or item.offerId=='' or C.shopId=='' then return finish('setup') end
    local function call(route,data)
        local ok,res=pcall(function() return exports['feather-core']:CallRPCAsync(route,data,nil,15000) end)
        if ok and type(res)=='table' then return res end
    end
    if not pending.quoteId then
        trace('quote','requested',id)
        local r=call('shops.quote.v1',{shopId=C.shopId,offerId=item.offerId,quantity=item.quantity})
        if not r or not r.ok or not r.value then return finish('setup') end
        local q=r.value
        if q.itemName~=item.item or q.itemQuantity~=item.quantity or q.total~=item.price*10^(q.currencyPrecision or 0)
            or q.shopId~=C.shopId or q.offerId~=item.offerId then return finish('changed') end
        if not pending or pending.requestId~=id then return end
        trace('match','ready',id)
        pending.quoteId=q.id
        if not persistRequest() then return finish('storage') end
    end
    if not pending or pending.requestId~=id then return end
    trace('checkout','requested',id)
    local result=call('shops.purchase.v1',{quoteId=pending.quoteId,requestId=id})
    if result and result.ok and result.value and result.value.state=='fulfilled' then
        local remaining
        local wallets=call('shops.wallets.v1',{})
        if wallets and wallets.ok then
            for _,w in ipairs(wallets.value or {}) do
                if w.currency==result.value.currency then remaining=w.balance/10^(w.precision or 0) end
            end
        end
        return finish('complete',{balance=remaining,productId=item.id,quantity=item.quantity,item=item.item,price=item.price})
    end
    local details=result and result.details
    if details and details.safeToClear and (details.purchaseState=='rejected' or details.purchaseState=='not_accepted') then
        return finish(result.code or 'charge',{message=result.message})
    end
    finish('recovery')
end
