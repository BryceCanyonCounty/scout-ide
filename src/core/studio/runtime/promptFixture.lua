-- Only for local rehearsals. The two optional libraries are stand-ins.
local function register(key,text,group)
    local h=UiPromptRegisterBegin()
    UiPromptSetControlAction(h,key)
    UiPromptSetText(h,text)
    UiPromptSetGroup(h,group)
    return h
end
if ScoutPromptLibrary=='bcc' then
    local api={}
    exports['bcc-utils']={initiate=function() return {Prompts=api} end}
    function api:SetupPromptGroup(group)
        local wrapper={}
        function wrapper:ShowGroup(title) UiPromptSetActiveGroupThisFrame(group,title) end
        function wrapper:RegisterPrompt(text,key,enabled,visible,pulse,mode,options)
            local h=register(key,text,group)
            if mode=='customhold' then UiPromptSetHoldMode(h,options.holdtime)
            elseif mode=='click' then UiPromptSetStandardMode(h,true)
            else error('Unknown bcc-utils prompt mode') end
            UiPromptRegisterEnd(h)
            return {Prompt=h,DeletePrompt=function() UiPromptDelete(h) end}
        end
        return wrapper
    end
elseif ScoutPromptLibrary=='kibook' then
    Uiprompt={}
    local handles={}
    function Uiprompt:new(key,text,group)
        local h=register(key,text,group)
        UiPromptRegisterEnd(h)
        handles[#handles+1]=h
        return {
            setHoldMode=function(_,v) UiPromptSetHoldMode(h,v) end,
            setStandardMode=function(_,v) UiPromptSetStandardMode(h,v) end,
            setEnabledAndVisible=function(_,v) UiPromptSetVisible(h,v) UiPromptSetEnabled(h,v) end,
            hasHoldModeCompleted=function() return UiPromptHasHoldModeCompleted(h) end,
            hasStandardModeCompleted=function() return UiPromptHasStandardModeCompleted(h,0) end,
        }
    end
    AddEventHandler('onResourceStop',function(name)
        if name==GetCurrentResourceName() then for _,h in ipairs(handles) do UiPromptDelete(h) end end
    end)
end
