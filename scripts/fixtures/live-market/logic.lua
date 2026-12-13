-- This local-only fixture drives Studio's emitted repository and graph against
-- the same temporary database. It registers no network handlers.
local function exerciseLogic(phase)
    local repo=(function()
-- GENERATED_REPO
    end)()
    local getId='test:buyer'
    local function GetPlayerIdentifierByType() return getId end
    local observed,request
    local function RegisterNetEvent(_,fn) request=fn end
    local function TriggerClientEvent(_,_,payload) observed=payload end
-- GENERATED_LOGIC
    if phase=='writefail' or phase=='readfail' then
        getId='test:failure'
        request({status='must not be stored'})
        assert(observed and observed.ok==false and observed.code=='database','error_reply')
        assert(observed.step==(phase=='readfail' and 'read' or 'newrow'),'error_step')
        assert(not observed.rows and not observed.insertId and not observed.steps,'false_success')
        return
    end
    -- ACCOUNT_CHECK
    local rows=repo.GetScoutSample(getId)
    assert(type(rows)=='table' and not next(rows),'empty_rows')
    request({status="Pat's order"})
    assert(observed and observed.steps.newrow and not observed.steps.existing,'empty_branch')
    assert(tonumber(observed.insertId)>0,'insert_id')
    rows=repo.GetScoutSample(getId)
    assert(type(rows)=='table' and #rows==1 and rows[1].status=="Pat's order",'one_row')
    request({status='ignore'})
    assert(observed.steps.existing and not observed.steps.newrow,'found_branch')
    assert(#observed.rows==1 and observed.rows[1].status=="Pat's order",'found_rows')
    rows=repo.GetScoutSample(getId)
    assert(rows[1].status=='processed','update')
    assert(tonumber(repo.InsertScoutSample(getId,'second'))>0,'second_row')
    rows=repo.GetScoutSample(getId)
    assert(#rows==2,'two_rows')
    assert(not next(repo.GetScoutSample('other')),'owner')
end
