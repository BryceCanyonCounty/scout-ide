-- Disposable Feather RPC fixture. Never included in an export.
local f=ScopedOffer
Observed={purchases=0,quotes=0}
exports={
    ['feather-core']={CallRPCAsync=function(_,route,data)
        if route=='shops.quote.v1' then
            if data.quantity~=f.qty or data.shopId~=f.shop or data.offerId~=f.offer then return end
            Observed.quotes=Observed.quotes+1
            return {ok=true,value={id='quoted',shopId=f.shop,offerId=f.offer,itemName=f.item,itemQuantity=f.qty,total=f.total,currencyPrecision=2}}
        elseif route=='shops.purchase.v1' then
            if data.quoteId~='quoted' or not data.requestId then return end
            Observed.purchases=Observed.purchases+1
            return {ok=true,value={state='fulfilled',currency='USD'}}
        elseif route=='shops.wallets.v1' then
            return {ok=true,value={{currency='USD',balance=0,precision=2}}}
        end
    end},
}