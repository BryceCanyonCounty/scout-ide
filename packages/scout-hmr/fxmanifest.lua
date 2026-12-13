fx_version 'cerulean'
game 'rdr3'
rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'

lua54 'yes'

author 'BCC Scripts (Scout IDE · RedLookup Family)'
description 'Scout IDE Live Reload: restarts a saved script and the scripts that depend on it, cleans up tracked prompts/blips/entities, reports results to Scout IDE'
version '0.3.0'

client_scripts {
    'client/main.lua',
}

server_scripts {
    'server/main.lua',
    'server/debug.lua',
}
