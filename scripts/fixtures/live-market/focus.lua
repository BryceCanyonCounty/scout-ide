-- RedM can return a native BOOL as 1, while losing focus returns false.
local function focused()
    local value=IsNuiFocused()
    if value==1 or value==true then return true end
    if value==0 or value==false then return false end
    return 'unknown'
end
