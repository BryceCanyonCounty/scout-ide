-- A complete Scout API 1 plugin. Nothing runs until the user enables it for a folder.
local function inspect(ctx)
    if not ctx.editor then return end
    local total, hits = 0, 0
    for line in (ctx.editor.content .. '\n'):gmatch('(.-)\n') do
        total = total + 1
        if line:find('TODO', 1, true) then
            hits = hits + 1
            scout.diagnostic(total, ctx.settings.warnings and 'warning' or 'info', 'Unfinished TODO')
        end
        if hits >= 80 then break end
    end
end

local function todos(ctx)
    local hits = {}
    for _, path in ipairs(scout.files()) do
        local text = scout.read(path)
        if text:find('TODO', 1, true) then
            hits[#hits+1] = path
            if #hits >= 25 then break end
        end
    end
    local result = #hits > 0 and table.concat(hits, '\n') or 'No TODOs in the source snapshot.'
    if ctx.truncated then result = result .. '\nPartial workspace snapshot.' end
    scout.panel('Files with TODOs', result)
end

local function header(ctx)
    if not ctx.editor or not ctx.editor.path:lower():match('%.lua$') then
        scout.notify('Open a Lua file first.')
        return
    end
    local note = (ctx.input or ''):gsub('[\r\n]', ' ')
    if not note:match('%S') then return end
    scout.propose(ctx.editor.path, '-- ' .. note .. '\n' .. ctx.editor.content)
end

local function on_pause(ctx)
    local d = ctx.debug
    if d then
        scout.set('last', d.resource .. ' · ' .. d.side .. ' · line ' .. d.line)
    end
end

local function last_stop()
    scout.panel('Last live breakpoint', scout.get('last') or 'No breakpoint recorded in this workspace.')
end

return {
    activate = function() scout.panel('Resource Notes', 'Ready for this workspace.') end,
    deactivate = function() scout.notify('Disabled for this workspace.') end,
    open = inspect,
    save = inspect,
    debug_pause = on_pause,
    commands = { todos = todos, header = header, ['last-stop'] = last_stop }
}
