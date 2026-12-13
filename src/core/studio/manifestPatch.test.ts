import {it,expect} from 'vitest'
import {patchManifest} from './manifestPatch'
import {drivers} from './drivers'
import {resourcePlan} from './simulation'
import {startActivity,addPromptRow,promptStyle,interaction,assembledFiles,scoutManifestPatch,exportStudioDesign,importStudioDesign,bindExistingResource,dbDriver} from '@/composables/useResourceProject'
import {flowNodes,flowEdges,createFlowNode,flowStudioState,DEFAULT_SQL_TABLES,compileServerDbLua} from '@/components/flow/flowModel'

const dep=drivers['feather-mysql']
const opts={dependencies:[dep.resource,dep.resource],page:true,clientLibrary:'@uiprompt/uiprompt.lua',serverLibrary:dep.include}
it('reads the active directives only, keeps comments, line endings and unrelated metadata',()=>{
  const base=["\ufefffx_version 'cerulean'","-- server_script '@feather-mysql/lib/DB.lua'","description 'scout/client.lua'","files {'scout/server.lua'}","--[[ ui_page 'other/index.html' ]]","dependencies {'feather-mysql'}",''].join('\r\n')
  const patched=patchManifest(base,opts)!
  expect(patched.startsWith(base)).toBe(true)
  expect(patched).not.toContain("dependency 'feather-mysql'")
  expect(patched).toContain("server_script '@feather-mysql/lib/DB.lua'\r\nserver_script 'scout/server.lua'")
  expect(patched).toContain("client_script '@uiprompt/uiprompt.lua'\r\nclient_script 'scout/client.lua'")
  expect(patched).toContain("ui_page 'scout/index.html'")
  expect(patched.replaceAll('\r\n','')).not.toContain('\n')
  expect(patchManifest(patched,opts)).toBeNull()
  const changed=patched.replace("client_script 'scout/client.lua'","client_script 'manual.lua'")
  expect(()=>patchManifest(changed,opts)).toThrow('changed in Code')
})
it('inserts driver imports before older generated handlers and preserves the original resource',()=>{
  const base="game 'rdr3'\nshared_script 'scout/config.lua'\nclient_script 'scout/client.lua'\nserver_scripts { 'manual.lua', 'scout/server.lua' } -- keep\n"
  const patched=patchManifest(base,opts)!
  expect(patched.endsWith("server_scripts { 'manual.lua', 'scout/server.lua' } -- keep\n")).toBe(true)
  expect(patched.indexOf(dep.include)).toBeLessThan(patched.indexOf('scout/server.lua'))
  expect(patched.indexOf(opts.clientLibrary)).toBeLessThan(patched.indexOf('scout/client.lua'))
  expect(patchManifest(patched,opts)).toBeNull()
  expect(patchManifest(patched,{page:false,dependencies:[]})).toBe(base)
})
it('does not duplicate broadly matched scripts, replace existing pages or hide bad load order',()=>{
  expect(()=>patchManifest("shared_scripts { '**/*.lua' }",opts)).toThrow('pattern')
  expect(()=>patchManifest("ui_page('custom.html') -- scout/index.html",opts)).toThrow('already has a menu')
  expect(()=>patchManifest("ui_page(config.url)",opts)).toThrow('already has a menu')
  expect(()=>patchManifest("server_script 'scout/server.lua'\nserver_script '@feather-mysql/lib/DB.lua'",opts)).toThrow('before')
  expect(()=>patchManifest("client_script 'scout/server.lua'",opts)).toThrow('wrong side')
  expect(()=>patchManifest("server_script {",opts)).toThrow('could not read')
})
it('switches only Studio-managed lines and remembers the driver in a design',async()=>{
  startActivity('inn','shop')
  addPromptRow()
  promptStyle.value='kibook'
  interaction.value!.receipt='sql'
  const initial=scoutManifestPatch("game 'rdr3'\n-- original\n")!
  expect(initial).toContain('@oxmysql/lib/MySQL.lua')
  flowStudioState.dbDriver='feather-mysql'
  const patched=scoutManifestPatch(initial)!
  expect(patched).not.toContain('oxmysql')
  expect(patched.match(/dependency 'feather-mysql'/g)).toHaveLength(1)
  expect(scoutManifestPatch(patched)).toBeNull()
  const saved=exportStudioDesign([],false)
  flowStudioState.dbDriver='oxmysql'
  expect(importStudioDesign(saved)).toBe(true)
  expect(dbDriver.value).toBe('feather-mysql')
  const files=assembledFiles.value
  const contents:Record<string,string>={'fxmanifest.lua':files.fxmanifest,'config.lua':files.configLua,'client/main.lua':files.clientLua,'server/main.lua':files.serverLua}
  const plan=await resourcePlan({name:'inn',path:'C:/inn'},Object.keys(contents).map(p=>({path:'C:/inn/'+p})),[],async path=>contents[path.slice(7)])
  expect(plan.scripts.server.map(s=>s.path)).toEqual(['config.lua',dep.include,'server/main.lua'])
  expect(plan.warnings.join(' ')).toContain('Feather MySQL is simulated')
  expect(plan.scripts.server[1].code).toContain('DB={')
  bindExistingResource({name:'second',path:'C:/second',dependencies:['feather-mysql']})
  expect(dbDriver.value).toBe('feather-mysql')
})
it('keeps Logic library requirements in sync for new and previously imported resources',()=>{
  startActivity('market','shop','standalone')
  const prompt=createFlowNode('trigger_prompt')
  const action=createFlowNode('act_notify')
  flowNodes.value=[prompt,action]
  flowEdges.value=[{id:'sample',from:prompt.id,to:action.id}]
  expect(assembledFiles.value.errors).toEqual([])
  expect(assembledFiles.value.fxmanifest).toContain("'bcc-utils'")
  const base="game 'rdr3'\n"
  const patched=scoutManifestPatch(base)!
  expect(patched).toContain("dependency 'bcc-utils'")
  expect(scoutManifestPatch(patched)).toBeNull()
  flowNodes.value=[]
  flowEdges.value=[]
  const removed=scoutManifestPatch(patched)!
  expect(removed).not.toContain('bcc-utils')
  expect(scoutManifestPatch(removed)).toBeNull()
})
it('keeps the Feather library distinct from the table repository and passes positional values',()=>{
  const code=compileServerDbLua(DEFAULT_SQL_TABLES,'feather-mysql')
  expect(code.indexOf('local FeatherDB = DB')).toBeLessThan(code.indexOf('local DB = {}'))
  expect(code).toContain('FeatherDB.query([[SELECT')
  expect(code).toContain(']], char_id)')
  expect(code).toContain('FeatherDB.insert([[INSERT')
  expect(code).not.toContain("{ char_id }")
})
