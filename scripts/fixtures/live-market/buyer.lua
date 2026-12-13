-- Temporary lexical overrides for the isolated server test only.
-- No network event on this test copy can invoke the order function.
local testBuyer, testBox = 61001, {handlers={},reports={}}
local function GetPlayerPed(id) return id==testBuyer and testBuyer or 0 end
local function GetEntityCoords()
    local p=ScoutActivity.location
    return vector3(p.x,p.y,p.z)
end
local function TriggerClientEvent(event,target,...)
    assert(target==testBuyer)
    testBox.reports[event]={...}
    if testBox.deliver then testBox.deliver(event,...) end
end
local function RegisterNetEvent(event,handler)
    assert(testBox.handlers[event]==nil)
    testBox.handlers[event]=handler
end
local source=testBuyer
