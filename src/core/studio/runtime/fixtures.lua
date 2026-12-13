-- Temporary Lua VM only. No game, currency, database or inventory is connected.
local f=ScoutFixture
local cash, bag = f.cash, {[f.item]=0}
if f.ingredient then bag[f.ingredient]=f.materials end
if f.test=='full' and f.standalone then bag[f.item]=1000 end
if f.now then os.time=function() return f.now end end
local rows=f.rows or {}
local timer
if f.control then
    Wait=function() end
    function SetTimeout(_,cb) timer=cb end
    local keys
    function StartFindKvp(prefix)
        keys={}
        for k in pairs(f.store) do
            if k:sub(1,#prefix)==prefix then keys[#keys+1]=k end
        end
        return 1
    end
    function FindKvp() return table.remove(keys) end
    function EndFindKvp() end
    RegisterCommand('retryReceipts',function() f.test='ok' timer() end)
    RegisterCommand('restoreSession',function() f.test='ok' end)
end
local uid='license:scout-1'
local key='wallet:'..uid
local store=f.store or {}
if not store[key] then store[key]=json.encode({cash=cash,items=bag}) end
Observed={cash=cash,materials=f.materials,count=0,charged=0,grants=0,refunded=0,receipts=0,store=store}
if f.store then
    local restored=json.decode(store[key])
    cash=restored.cash
    bag=restored.items
    Observed.cash=restored.cash
    Observed.count=restored.items[f.item] or 0
    if f.ingredient then Observed.materials=restored.items[f.ingredient] or 0 end
end
function GetResourceKvpString(k) return store[k] end
function SetResourceKvp(k,bytes)
    store[k]=bytes
    if k==key then
        local w=json.decode(bytes)
        if w.cash<Observed.cash then Observed.charged=Observed.charged+1 end
        if w.cash>Observed.cash then Observed.refunded=Observed.refunded+1 end
        if (w.items[f.item] or 0)>Observed.count then Observed.grants=Observed.grants+1 end
        if f.ingredient then Observed.materials=w.items[f.ingredient] or 0 end
        Observed.cash=w.cash
        Observed.count=w.items[f.item] or 0
    elseif k:sub(1,6)=='order:' and json.decode(bytes).state=='complete' then
        if not Observed.completed then Observed.completed={} end
        if not Observed.completed[k] then Observed.receipts=Observed.receipts+1 end
        Observed.completed[k]=true
    end
end
function DeleteResourceKvp(k) store[k]=nil end
function GetPlayerIdentifierByType() return uid end
os.date=function() return {hour=f.hour} end
local function saveAccount() store[key]=json.encode({cash=cash,items=bag}) end
local function debit(n)
    cash=cash-n
    saveAccount()
    Observed.cash=cash
    Observed.charged=Observed.charged+1
    return true
end
local function credit(n)
    if f.test=='recovery' then return false end
    cash=cash+n
    saveAccount()
    Observed.cash=cash
    Observed.refunded=Observed.refunded+1
    return true
end
local function give(item,n)
    if f.test=='grant' or f.test=='recovery' or f.test=='restore' and item==f.item then return false end
    if f.test=='throw' then error('inventory unavailable') end
    bag[item]=(bag[item] or 0)+n
    saveAccount()
    Observed.count=bag[f.item]
    if item==f.item then Observed.grants=Observed.grants+1 end
    if f.ingredient then Observed.materials=bag[f.ingredient] end
    return true
end
local function fits() return f.test~='full' end
local function count(item) return bag[item] or 0 end
local function insert(stmt,args)
    if f.test=='storage' then return nil end
    if not stmt:find('INSERT INTO',1,true) or #args~=8 or rows[args[1]] then return false end
    rows[args[1]]=args
    Observed.insert=args
    return 1
end
local function update(stmt,args)
    if f.test=='receipt' then error('write failed') end
    local row=rows[args[3]]
    if not row or args[4]~=row[2] or not stmt:find('UPDATE',1,true) then return 0 end
    Observed.update=args
    return 1
end
DB={insert=function(s,...)return insert(s,{...})end,exec=function(s,...)return update(s,{...})end}
MySQL={insert={await=insert},update={await=update}}
exports={
    ['feather-sql']={insert=function(_,s,a)return insert(s,a)end,update=function(_,s,a)return update(s,a)end},
    vorp_core={GetCore=function()return {getUser=function()
        if f.test=='disconnect' and Observed.charged>0 then return nil end
        return {getUsedCharacter={charIdentifier=42,job=f.job,money=cash,
            removeCurrency=function(_,amount)debit(amount) end,addCurrency=function(_,amount)credit(amount) end}}
    end}end},
    vorp_inventory={canCarryItem=fits,subItem=function(_,src,item,n)return give(item,-n)end,addItem=function(_,src,item,n)return give(item,n)end,getItemCount=function(_,src,cb,item)return count(item)end},
    ['rsg-core']={GetCoreObject=function()return {Functions={GetPlayer=function()
        if f.test=='disconnect' and Observed.charged>0 then return nil end
        return {PlayerData={citizenid=42,money={cash=cash},job={name=f.job}},Functions={
            AddItem=give,RemoveItem=function(item,n)return give(item,-n)end,RemoveMoney=function(_,n)return debit(n)end,AddMoney=function(_,n)return credit(n)end}}
    end}}end},
    ['rsg-inventory']={CanAddItem=fits,GetItemCount=function(_,src,item)return count(item)end},
}
if f.adapter then
    exports[f.adapter]={
        ScoutAccount=function() return 'test-1',f.job end,
        ScoutBalance=function()return cash end,
        ScoutCount=function(_,src,id,item)return count(item) end,
        ScoutFits=fits,
        ScoutChangeBalance=function(_,src,id,n) if n<0 then return debit(-n) end return credit(n) end,
        ScoutChangeItem=function(_,src,id,item,n)return give(item,n) end,
    }
end
