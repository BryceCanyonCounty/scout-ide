fx_version 'cerulean'
game 'rdr3'
rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'

lua54 'yes'

author 'BCC Scripts (Scout IDE · RedLookup Family)'
description 'Zero-relog RedM HMR companion: auto-cleanup, character/session replay, topological reload, Lua hot-patch & telemetry'
version '0.1.0'

client_scripts {
    'client/main.lua',
}

server_scripts {
    'server/main.lua',
}
