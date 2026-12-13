-- Temporary lexical overrides for the isolated server test only.
-- No network event on this test copy can invoke the order function.
local testBuyer, testBox = 61001, {handlers={},reports={}}
local function GetPlayerPed(id) return id>=testBuyer and id<=61004 and id or 0 end
local function RegisterCommand(command,callback,restricted)
    if command==ScoutActivity.resource..'_review_order' then testBox.review=callback end
    return _G.RegisterCommand(command,callback,restricted)
end
local function GetEntityCoords()
    local p=ScoutActivity.location
    return vector3(p.x,p.y,p.z)
end
local function TriggerClientEvent(event,target,...)
    if target~=testBuyer then
        assert(target>=61002 and target<=61004)
        testBox[target]={...}
        return
    end
    testBox.reports[event]={...}
    if testBox.deliver then testBox.deliver(event,...) end
end
local function RegisterNetEvent(event,handler)
    assert(testBox.handlers[event]==nil)
    testBox.handlers[event]=handler
end
local source=testBuyer
