-- Test-only character. TriggerEvent and AddEventHandler stay native on FXServer.
do
    local callback,replies,permits,mode,stock= nil,{},0,'none',0
    local source=61001
    local function RegisterNetEvent(_,fn) callback=fn end
    local function TriggerClientEvent(_,id,payload)
        assert(id==source,'wrong_player')
        replies[#replies+1]=payload
    end
    local exports={
        vorp_core={GetCore=function()return {getUser=function()
            return {getUsedCharacter={charIdentifier=42}}
        end} end},
        vorp_inventory={
            getItemCount=function()return stock end,
            canCarryItem=function()return mode~='full' end,
            addItem=function(_,src,item,n)
                assert(src==source and item=='bread' and n==1,'wrong_grant')
                if mode=='reject' then return false end
                if mode=='throw' then error('inventory interrupted') end
                if mode=='missing' then return true end
                if mode=='nested' then callback({}) end
                stock=stock+n
                return true
            end
        }
    }
-- GENERATED_ACCOUNT
    local function send(expected)
        local before=#replies
        callback({approved=true,characterId=999,count=100})
        local r=replies[#replies]
        assert(#replies==before+(mode=='nested' and 2 or 1),'reply_count')
        if expected then
            assert(r.ok==false and r.code==expected and not r.steps,'false_success')
        else
            assert(r.ok and r.steps.grant and r.steps.notice,'missing_success')
        end
    end
    send('approval')
    AddEventHandler('-- POLICY_NAME',function(src,cid,decide)
        assert(src==source and cid=='42','actor')
        if permits>0 then
            permits=permits-1
            decide(true)
            if mode=='double' then decide(false) end
        end
    end)
    for _,test in ipairs({'double','full','reject','missing','throw','ok','nested'}) do
        mode,permits=test,1
        if mode=='double' then send('approval')
        elseif mode=='full' then send('capacity')
        elseif mode=='ok' then send(nil)
        elseif mode=='nested' then
            send(nil)
            assert(replies[#replies-1].code=='busy','nested')
        else send('account') end
        mode='spent'
        send('approval')
    end
    assert(stock==2,'stock')
    print('Checked two authorized grants')
end
