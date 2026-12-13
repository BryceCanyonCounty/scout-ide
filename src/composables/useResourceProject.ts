import { computed, ref, watch } from 'vue';
import {createRecipe, isMenu, uuid, type Interaction, type InteractionInput, type Recipe, type Framework} from '@/core/studio/interaction'
import {studioAdapters} from '@/core/studio/extensions'
import {patchManifest} from '@/core/studio/manifestPatch'
import {drivers,isDriver} from '@/core/studio/drivers'
import {schemaProblems} from '@/core/studio/database'
import {compilePlaces,followAnchor} from '@/core/studio/places'
import {compileInteraction} from '@/core/studio/compiler'
import {promptScript} from '@/core/studio/prompts'
import {promptErrors, followsActivity, promptEvent} from '@/core/studio/promptLinks'
import {parseStudioDesign} from '@/core/studio/design'
import {revision} from '@/core/studio/literals'
import {catalogProducts,fixedCheckoutIssues,type MenuOffer} from '@/core/studio/menuCatalog'
import {triggerBindings} from '@/components/flow/graph'
import { adapters } from '@/components/flow/frameworks';
import { mapFeatures, escapeLuaString, pointRole, blipSpriteName, type MapFeature } from '@/components/map/mapStudioModel';
import {
  flowStudioState,
  flowNodes,
  flowEdges,
  sqlTables,
  compileFlowGraph,
  compileSqlSchema,
  compileServerDbLua,
} from '@/components/flow/flowModel';
import {
  nuiDesignWidgets,resetMenuSession,
  compileVisualNuiHtml,
  compileVisualNuiLuaBridge,
} from '@/components/nui/nuiDesignerModel';

/**
 * Scout IDE — Unified Resource Project
 * ------------------------------------
 * One RedM resource, three ways to build it: Visual Studios · Scout AI · Hand Code.
 * Map, Logic Flow, Database, Interface (NUI) and Prompts are *parts* of the same resource,
 * share one identity (name / framework / database driver) and all compile through the
 * single compiler below into the same files.
 */

// ==================== RESOURCE IDENTITY (single source of truth) ====================
export const resourceName = ref('scout_frontier_job');
export const author = ref('RedLookup Dev');
export const description = ref('Assembled end-to-end with Scout IDE (Map + Flow/SQL + Visual NUI)');
// Feather is the house default: anything that has to pick a framework picks Feather.
export const framework = ref<'vorp' | 'feather' | 'bcc' | 'rsg' | 'standalone'>('feather');
export const includeMap = ref(true);

/**
 * Puts every blip in Config.Locations on the in-game map and removes them when the resource
 * stops. The same natives hand-written RedM blips use: BlipAddForCoords and the name setter.
 */
const STUDIO_BLIPS_LUA = [
  'local scoutMapBlips = {}',
  '',
  'CreateThread(function()',
  '    for _, loc in ipairs(Config.Locations or {}) do',
  "        if loc.type == 'blip' then",
  '            local blip = Citizen.InvokeNative(0x554D9D53F696D002, 1664425300, loc.coords.x, loc.coords.y, loc.coords.z)',
  '            if blip and blip ~= 0 then',
  '                SetBlipSprite(blip, GetHashKey(loc.sprite), true)',
  '                Citizen.InvokeNative(0x9CB1A1623062F402, blip, loc.label)',
  '                scoutMapBlips[#scoutMapBlips + 1] = blip',
  '            end',
  '        end',
  '    end',
  'end)',
  '',
  "AddEventHandler('onResourceStop', function(res)",
  '    if res ~= GetCurrentResourceName() then return end',
  '    for _, blip in ipairs(scoutMapBlips) do',
  '        if DoesBlipExist(blip) then RemoveBlip(blip) end',
  '    end',
  'end)',
].join('\n');

/**
 * Zones drawn in Studio are written to Config.Locations as data. What happens inside a zone is
 * the script's own logic, so no zone library is required and nothing is created that does nothing.
 */
const ZONES_NOTE_LUA = [
  '-- Zones drawn in Resource Studio are in Config.Locations (type circle, box or polyzone).',
  '-- Read them where your script needs them, for example with PolyZone or lib.zones from ox_lib.',
].join('\n');
export const includeFlowSql = ref(true);
export const includeNui = ref(true);
export const includePrompts = ref(true);
export const dbDriver = computed(() => flowStudioState.dbDriver);

// ==================== 2. VISUAL RDR2 PROMPT GROUP BUILDER ====================
export interface PromptItem {
  locationId?:string
  action?:'menu'|'job'|'event'|'display'
  event?:string
  id: string;
  label: string;
  keyHint: string;
  controlName: string;
  controlHash: string;
  mode: 'hold' | 'tap';
  holdMs: number;
}

export const RDR3_CONTROLS = [
  { key: 'G', name: 'INPUT_INTERACT_OPTION1', hash: '0x760A9C6F' },
  { key: 'E', name: 'INPUT_ENTER', hash: '0xCEFD9220' },
  { key: 'SPACE', name: 'INPUT_JUMP', hash: '0xD9D0E1C0' },
  { key: 'R', name: 'INPUT_RELOAD', hash: '0xE30CD707' },
  { key: 'F', name: 'INPUT_MELEE_ATTACK', hash: '0xB2F377E8' },
  { key: 'B', name: 'INPUT_OPEN_SATCHEL_MENU', hash: '0x4CC0E2FE' },
  { key: 'J', name: 'INPUT_OPEN_JOURNAL', hash: '0xF3830D8E' },
  { key: 'X', name: 'INPUT_GAME_MENU_TAB_RIGHT_SECONDARY', hash: '0x8CC9CD42' },
];

export const promptGroupTitle = ref('Valentine Bounty Board');
export const promptStyle = ref<'native' | 'bcc' | 'kibook'>('native');
export const promptItems = ref<PromptItem[]>([
  { id: 'p1', label: 'Inspect Poster', keyHint: 'G', controlName: 'INPUT_INTERACT_OPTION1', controlHash: '0x760A9C6F', mode: 'hold', holdMs: 1200 },
  { id: 'p2', label: 'Claim Contract', keyHint: 'E', controlName: 'INPUT_ENTER', controlHash: '0xCEFD9220', mode: 'tap', holdMs: 0 },
]);

export function addPromptRow() {
  const d=interaction.value
  const pick = RDR3_CONTROLS.find(c=>!promptItems.value.some(p=>Number(p.controlHash)===Number(c.hash))) ?? RDR3_CONTROLS[0];
  promptItems.value.push({
    id: uuid(),
    label: 'New Action',
    action: d?.recipe==='delivery'?'job':includeNui.value&&(d?isMenu(d.recipe):nuiDesignWidgets.value.length)?'menu':'display',
    locationId:d?.locationId??mapFeatures.value.find(p=>p.kind==='blip')?.id,
    keyHint: pick.key,
    controlName: pick.name,
    controlHash: pick.hash,
    mode: 'hold',
    holdMs: 1000,
  });
}

export function updatePromptControl(item: PromptItem, hash: string) {
  const found = RDR3_CONTROLS.find((c) => c.hash === hash);
  if (found) {
    item.controlHash = found.hash;
    item.controlName = found.name;
    item.keyHint = found.key;
  }
}

export const customPrompts=computed(()=>promptItems.value.filter(p=>p.id!==interaction.value?.promptId))
export const promptResource=computed(()=>resourceName.value.trim().replace(/[^a-zA-Z0-9_-]/g, '_')||'scout_resource')
export const generatedPromptLua=computed(()=>promptScript(customPrompts.value,mapFeatures.value,promptStyle.value,
  promptGroupTitle.value,promptResource.value,!!interaction.value))
export const localPromptEvents=computed(()=>customPrompts.value.filter(p=>
  !p.action||p.action==='event'||(p.action==='job'&&p.event?.trim())).map(p=>promptEvent(p,promptResource.value)))
function generatedControls(){
  return {graph:includeFlowSql.value?flowNodes.value:[],map:includeMap.value}
}
export const promptIssues=computed(()=>promptErrors(promptItems.value,mapFeatures.value,interaction.value,
  includeNui.value&&(!!interaction.value||nuiDesignWidgets.value.length>0),promptStyle.value,generatedControls()))

const emptyCoverage=()=>({
  active:false, designIssue:'', failure:'', indexLimit:false, prompts:0,
  total:0, inspected:[] as string[], skipped:[] as string[], skippedByLimit:[] as string[],
  sqlTotal:0, sql:[] as string[], menu:''
})
export const scanCoverage=ref(emptyCoverage())
export const interaction=ref<Interaction|null>(null)
watch(()=>[interaction.value,interaction.value?.locationId] as const,([d,place],[previous,was])=>{
  if(!d||d!==previous||place===was)return
  for(const p of promptItems.value)if(followsActivity(p,d))p.locationId=place
},{flush:'sync'})
export const selectedProductId=ref('')
export const activeProduct=computed(()=>interaction.value?.products.find(p=>p.id===selectedProductId.value)??interaction.value?.products[0])
export const activityInput=computed(()=>interaction.value?{
  adapterResource:studioAdapters.value.find(a=>a.ref===interaction.value?.adapter)?.resource,
  design:interaction.value,framework:framework.value,driver:dbDriver.value,resource:resourceName.value.replace(/[^A-Za-z0-9_-]/g,'_'),
  points:mapFeatures.value,prompts:promptItems.value
}:null)
export const compiledActivity=computed(()=>activityInput.value&&compileInteraction(activityInput.value))
export const activityRequest=ref(0)
export const shopRequested=ref(0)

export function addActivity(recipe:Recipe) {
  if(interaction.value){
    if(interaction.value.recipe===recipe){activityRequest.value++;return}
    throw new Error('This script already has an activity. Start a new draft to keep both.')
  }
  if(nuiDesignWidgets.value.length) throw new Error('This menu has custom widgets. Start a practice copy to keep the current layout.')
  const {design,prompt,points}=createRecipe(recipe)
  mapFeatures.value.push(...points)
  if(recipe!=='zone')promptItems.value.push(prompt)
  interaction.value=design
  selectedProductId.value=design.products[0]?.id??''
  includeMap.value=includeFlowSql.value=includeNui.value=includePrompts.value=true
  promptGroupTitle.value=design.title
  activityRequest.value++
}
export function startActivity(name:string,recipe:Recipe,fw:Framework='standalone'){
  startDraftResource(name)
  framework.value=fw
  flowStudioState.dbDriver='oxmysql'
  addActivity(recipe)
  const display=name.trim().replace(/[-_]+/g,' ').replace(/\b[a-z]/g,c=>c.toUpperCase())
  if(display&&interaction.value){
    interaction.value.title=display
    const location=mapFeatures.value.find(p=>p.id===interaction.value?.locationId)
    if(location?.kind==='blip')location.label=display
    promptGroupTitle.value=display
  }
}

/** Recover a previous Studio menu into a separate, unsaved resource. Copy
 * only reviewed product values and coordinates, never old handlers or ownership. */
export function startCatalogPractice(name:string,rows:MenuOffer[],placeId?:string){
  const target=name.trim()
  if(!/^[\w-]{1,64}$/.test(target)||target.toLowerCase()===resourceName.value.toLowerCase())
    throw Error('Choose a different script name with letters, numbers, underscores or dashes.')
  const products=catalogProducts(rows)
  const spot=mapFeatures.value.find((p)=>p.id===placeId)
  if(placeId&&(!spot||spot.kind!=='blip'||![spot.x,spot.y,spot.z,spot.heading].every(Number.isFinite)))
    throw Error('Choose an available location or use the practice counter.')
  const coords=spot?.kind==='blip'?{x:spot.x,y:spot.y,z:spot.z,heading:spot.heading,label:spot.label,
    radius:spot.radius&&spot.radius>0&&spot.radius<=500?spot.radius:2.5}:undefined
  startActivity(target,'shop','standalone')
  const design=interaction.value!
  design.products=products
  selectedProductId.value=products[0].id
  if(coords)Object.assign(mapFeatures.value[0],coords)
}

// Follow the same point object while it moves. A disk reload or history restore replaces
// the whole object graph and already contains the correct offsets.
watch(()=>mapFeatures.value.flatMap(p=>p.kind==='blip'&&!p.anchorId?[{p,x:p.x,y:p.y,z:p.z}]:[]),(next,old)=>{
  const previous=new Map(old.map(o=>[o.p,o]))
  for(const {p,x,y,z} of next){
    const o=previous.get(p)
    if(!o||![x,y,z,o.x,o.y,o.z].every(Number.isFinite))continue
    if(x!==o.x||y!==o.y||z!==o.z)followAnchor(mapFeatures.value,p.id,{x:x-o.x,y:y-o.y,z:z-o.z})
  }
},{flush:'sync'})
/** Generate a proposed activity against the current scripts without touching the draft. */
export function assembleStudioActivity(preview?: InteractionInput) {
  const points = preview?.points ?? mapFeatures.value
  const prompts = preview?.prompts ?? promptItems.value
  const design = preview?.design ?? interaction.value
  const additional = prompts.filter(p => p.id !== design?.promptId)
  const play = preview ? compileInteraction(preview) : compiledActivity.value
  const res = resourceName.value.trim().replace(/[^a-zA-Z0-9_-]/g, '_') || 'scout_resource';
  // Steps and tables read from the resource's own files live in those files; only new ones are generated.
  const genTables = sqlTables.value.filter(t => !t.fromSource);
  const compiledFlow = compileFlowGraph(flowNodes.value, flowEdges.value, framework.value, dbDriver.value, res);
  const errors = includeFlowSql.value ? compiledFlow.issues.map(i => i.message) : [];
  if (includeFlowSql.value) {
    errors.push(...schemaProblems(sqlTables.value))
  }
  const hasMenu=includeNui.value && (!!play||nuiDesignWidgets.value.length>0)
  const callbacks=new Set<string>()
  for(const n of flowNodes.value) {
    if(n.kind!=='trigger_nui'||(!includeFlowSql.value&&!('source' in n)))continue
    const key=String(n.config.callbackName)
    if(callbacks.has(key)||(!play&&hasMenu&&key==='close'))errors.push('Two handlers own “'+key+'”. Connect the button to one action.')
    callbacks.add(key)
  }
  if(hasMenu&&!play){
    if(includeFlowSql.value) errors.push(...fixedCheckoutIssues(nuiDesignWidgets.value,flowNodes.value,flowEdges.value))
    for(const w of nuiDesignWidgets.value.filter(w=>w.type==='button')){
      const name=w.callbackName?.trim()
      if(!name||!/^[\w:.-]+$/.test(name))errors.push('Choose a button action for '+w.text)
      if(w.callbackPayload?.trim()){
        try{const payload=JSON.parse(w.callbackPayload);if(!payload||typeof payload!=='object'||Array.isArray(payload))throw new Error()}
        catch {errors.push('Enter an object for the button data on '+w.text)}
      }
    }
  }
  errors.push(...promptErrors(includePrompts.value?prompts:[],points,design,hasMenu,promptStyle.value,generatedControls()))
  if(play){
    errors.push(...play.errors)
    if(!includeNui.value||!includeMap.value||!includePrompts.value||!includeFlowSql.value) errors.push('The activity needs its map, prompts, logic and interface. Enable all four to export.')
    if(nuiDesignWidgets.value.length)errors.push('A connected catalog and a custom layout cannot both own this page. Keep the custom layout in a separate resource.')
    const events = new Set(['client:'+res+':result'])
    const active = design?.recipe
    if(active==='delivery'||active==='rental')events.add('client:'+res+':progress')
    if(active==='delivery')events.add('client:'+res+':startDelivery')
    else if(active!=='zone')events.add('client:'+res+':open')
    if(active!=='dialogue'&&active!=='zone'&&framework.value!=='feather'){
      for(const name of ['order','receipt','watch'])events.add('server:'+res+':'+name)
      if(design?.products.some(p=>p.stock!==null))events.add('client:'+res+':stock')
      if(active==='delivery'||active==='rental')events.add('server:'+res+':resume')
    }
    for(const node of flowNodes.value)for(const {side,name} of triggerBindings(node)){
      if(side==='nui'&&[design?.callback,'close'].includes(name))errors.push('The activity already owns that button. Remove the duplicate handler or rename the custom action.')
      else if(events.has(side+':'+name)) errors.push('The activity already handles '+name+' on the '+side+'. Rename the other event in Logic.')
    }
  }
  const {dependency}=adapters[framework.value]??adapters.standalone;
  const needsDb=includeFlowSql.value && (!!play?.sql || genTables.length>0 || flowNodes.value.some(n=>!('source' in n)&&n.kind.startsWith('db_')))
  const driver=drivers[dbDriver.value]

  const imports = includeFlowSql.value ? compiledFlow.dependencies : []
  const usesLibrary=includePrompts.value&&additional.length>0
  const usesKibook=usesLibrary&&promptStyle.value==='kibook'
  const dependencies = [...new Set([
    ...(usesLibrary && promptStyle.value==='bcc' ? ['bcc-utils'] : []),
    ...(usesKibook ? ['uiprompt'] : []),
    ...(needsDb ? [driver.resource] : []),
    ...(!play && dependency ? [dependency] : []),
    ...imports,
    ...(play?.dependencies ?? []),
  ])]
  const deps = dependencies.map(name => `    '${name}',`).join('\n')

  const fxmanifest = [
    "fx_version 'cerulean'",
    "rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'",
    "game 'rdr3'",
    "lua54 'yes'",
    '',
    `author '${escapeLuaString(author.value)}'`,
    `description '${escapeLuaString(description.value)}'`,
    "version '1.0.0'",
    '',
    'shared_scripts {',
    "    'config.lua',",
    '}',
    '',
    'client_scripts {',
    ...(usesKibook?["    '@uiprompt/uiprompt.lua',"]:[]),
    "    'client/main.lua',",
    '}',
    '',
    'server_scripts {',
    ...(needsDb && driver.include ? ["    '"+driver.include+"',"] : []),
    "    'server/main.lua',",
    '}',
    ...(hasMenu
      ? [
          '',
          "ui_page 'html/index.html'",
          'files {',
          "    'html/index.html',",
          '}',
        ]
      : []),
    ...(deps ? ['', 'dependencies {', deps, '}'] : []),
    '',
  ].join('\n');

  // Only what was placed in Studio. Anything read from the resource's own code is already
  // created by that code; listing it here too would put a second copy in the game.
  const placedFeatures = includeMap.value?points.filter((f) => !f.source):[];
  const places=compilePlaces(placedFeatures)
  errors.push(...places.errors)
  const placedBlips = placedFeatures.filter((f) => f.kind === 'blip' && pointRole(f) === 'blip');
  const placedZones = placedFeatures.filter((f) => f.kind !== 'blip');

  const configLua = [
    resourceIsExisting.value ? 'ScoutStudio = {}' : 'Config = {}',
    `Config.ResourceName = '${res}'`,
    `Config.Framework = '${framework.value}'`,
    `Config.DatabaseDriver = '${dbDriver.value}'`,
    'Config.Debug = false',
    '',
    `-- Map features synced from RDR3 World Map (${placedFeatures.length} items)`,
    'Config.Locations = {',
    ...placedFeatures.map((f) => {
      if (f.kind === 'blip') {
        return `    { type = '${pointRole(f)}', label = '${escapeLuaString(f.label)}', sprite = '${blipSpriteName(f.sprite)}', coords = vector3(${Number(f.x).toFixed(2)}, ${Number(f.y).toFixed(2)}, ${Number(f.z).toFixed(2)}), heading = ${Number(f.heading).toFixed(1)} },`;
      }
      if (f.kind === 'circle') {
        return `    { type = 'circle', name = '${escapeLuaString(f.name)}', coords = vector3(${Number(f.x).toFixed(2)}, ${Number(f.y).toFixed(2)}, ${Number(f.z).toFixed(2)}), radius = ${Number(f.radius).toFixed(1)} },`;
      }
      if (f.kind === 'box') {
        return `    { type = 'box', name = '${escapeLuaString(f.name)}', coords = vector3(${Number(f.x).toFixed(2)}, ${Number(f.y).toFixed(2)}, ${Number(f.z).toFixed(2)}), length = ${Number(f.length).toFixed(1)}, width = ${Number(f.width).toFixed(1)}, heading = ${Number(f.heading).toFixed(1)} },`;
      }
      const pts = f.points.map((p) => `vector2(${Number(p.x).toFixed(2)}, ${Number(p.y).toFixed(2)})`).join(', ');
      return `    { type = 'polyzone', name = '${escapeLuaString(f.name)}', points = { ${pts} }, minZ = ${f.minZ}, maxZ = ${f.maxZ} },`;
    }),
    '}',
    '',
  ].join('\n');

  const baseConfig=resourceIsExisting.value ? configLua.replace(/^Config\./gm,'ScoutStudio.') : configLua;
  const configText=baseConfig+(play?'\n'+play.configLua:'')
  const clientParts: string[] = [
    `-- ${res} — Client Runtime (Assembled by Scout IDE)`,
    '-- Run the simulator and test in game before release.',
    '',
  ];
  if (includeMap.value && placedBlips.length > 0) {
    clientParts.push('-- [1/4] World Map Blips');
    clientParts.push(resourceIsExisting.value ? STUDIO_BLIPS_LUA.replace('Config.Locations','ScoutStudio.Locations') : STUDIO_BLIPS_LUA);
    clientParts.push('');
  }
  if(places.client)clientParts.push(places.client)
  if (includeMap.value && placedZones.length > 0) {
    clientParts.push(resourceIsExisting.value ? ZONES_NOTE_LUA.replace('Config.Locations','ScoutStudio.Locations') : ZONES_NOTE_LUA);
    clientParts.push('');
  }
  if (includeFlowSql.value) {
    clientParts.push('-- [2/4] Visual Flow Client Handlers');
    clientParts.push(compiledFlow.clientLua);
    clientParts.push('');
  }
  if(play) clientParts.push(play.clientLua)
  if (hasMenu && !play) {
    clientParts.push('-- Visual NUI Bridge & Callbacks');
    clientParts.push(compileVisualNuiLuaBridge(nuiDesignWidgets.value, res,callbacks));
  }
  if (includePrompts.value && additional.length) {
    clientParts.push('-- RDR2 Prompt Group');
    clientParts.push(promptScript(additional, points, promptStyle.value, promptGroupTitle.value, res, !!design));
    clientParts.push('');
  }
  const clientLua = clientParts.join('\n');

  const baseServer = includeFlowSql.value
    ? `${compiledFlow.serverLua}\n\n-- Database Repository Helpers (${dbDriver.value})\n${compileServerDbLua(genTables, dbDriver.value)}`
    : [
        `-- ${res} — Server Runtime (Assembled by Scout IDE)`,
        framework.value === 'vorp'
          ? 'local Core = exports.vorp_core:GetCore()'
          : framework.value === 'feather'
            ? "local ready = exports['feather-core']:AwaitReady(10000)\nif not ready.ok then error(ready.message) end"
            : framework.value === 'rsg'
              ? "local RSGCore = exports['rsg-core']:GetCoreObject()"
              : '-- Standalone RedM Server',
        '',
        `RegisterNetEvent('${res}:server:ping', function()`,
        '    local src = source',
        `    print(('[${res}] Received ping from player %s'):format(src))`,
        'end)',
        '',
      ].join('\n');

  const serverLua=play?play.serverLua+'\n'+(genTables.length||flowNodes.value.length?baseServer:''):baseServer
  const sql = !genTables.length?play?.sql??'':includeFlowSql.value
    ? (play?.sql??'')+compileSqlSchema(sqlTables.value)
    : `-- No SQL tables selected for ${res}\n`;

  const html = play?play.html:includeNui.value
    ? compileVisualNuiHtml(nuiDesignWidgets.value, res)
    : `<!-- Visual NUI disabled for ${res} -->\n`;

  return { res, dependencies, fxmanifest, configLua:configText, clientLua, serverLua, sql, html, errors,needsDb,hasMenu };
}
export const assembledFiles = computed(() => assembleStudioActivity());

// Keep the Flow studio framework in sync with the resource identity (one framework for the whole resource)
watch(
  framework,
  (fw) => {
    flowStudioState.framework = fw;
  },
  { immediate: true }
);
watch(
  () => flowStudioState.framework,
  (fw) => {
    if (framework.value !== fw) framework.value = fw;
  }
);

export type ResourcePartId = 'overview' | 'map' | 'logic' | 'database' | 'interface' | 'prompts' | 'assets';

export interface ResourcePartDef {
  id: ResourcePartId;
  label: string;
  hint: string;
  compilesTo: string;
}

export const RESOURCE_PARTS: ResourcePartDef[] = [
  { id: 'overview', label: 'Overview', hint: 'Name, framework & files', compilesTo: 'fxmanifest.lua' },
  { id: 'map', label: 'Map & Zones', hint: 'Blips, zones, peds & props', compilesTo: 'config.lua · client/main.lua' },
  { id: 'logic', label: 'Logic', hint: 'Events, conditions & actions', compilesTo: 'client/main.lua · server/main.lua' },
  { id: 'database', label: 'Database', hint: 'Tables & saved data', compilesTo: 'sql/install.sql · server/main.lua' },
  { id: 'interface', label: 'Interface', hint: 'In-game menus & HUD', compilesTo: 'html/index.html · client/main.lua' },
  { id: 'prompts', label: 'Prompts', hint: 'On-screen key prompts', compilesTo: 'client/main.lua' },
  { id: 'assets', label: 'Assets', hint: 'Peds, wagons, props & blips', compilesTo: 'spawn snippets' },
];

/** What Studio can actually show or write for the selection, including an imported add-on. */
export function partOutputs(part: ResourcePartId): string[] {
  const imported = resourceIsExisting.value
  const files = {
    config: imported ? 'scout/config.lua' : 'config.lua',
    client: imported ? 'scout/client.lua' : 'client/main.lua',
    server: imported ? 'scout/server.lua' : 'server/main.lua',
    sql: imported ? 'scout/install.sql' : 'sql/install.sql',
    html: imported ? 'scout/index.html' : 'html/index.html',
  }
  const play = compiledActivity.value
  switch (part) {
    case 'overview': return play ? [files.config, files.client, files.server, files.html, ...(play.sql ? [files.sql] : [])] : ['fxmanifest.lua']
    case 'map': return [files.config, files.client]
    case 'assets': return [files.client, files.config]
    case 'logic': return [files.server, files.client]
    case 'prompts': return play ? [files.config, files.client] : [files.client]
    case 'database': return [...(assembledFiles.value.sql.trim() && includeFlowSql.value ? [files.sql] : []), files.server]
    case 'interface': return [files.html, files.client]
  }
}

export const activityJournal = computed(() =>
  !!interaction.value && ['shop', 'rental', 'delivery', 'craft'].includes(interaction.value.recipe)
    && framework.value !== 'feather'
)

export const partCounts = computed<Record<ResourcePartId, number | null>>(() => ({
  overview: null,
  map: mapFeatures.value.length,
  logic: flowNodes.value.length+(interaction.value?1:0),
  database: sqlTables.value.length + (activityJournal.value ? 1 : 0),
  interface: interaction.value ? Math.max(1, interaction.value.products.length) : nuiDesignWidgets.value.length,
  prompts: promptItems.value.length,
  assets: mapFeatures.value.filter(f => f.kind === 'blip' && ['ped', 'prop'].includes(pointRole(f))).length,
}));

export const partEnabled = computed<Record<ResourcePartId, boolean>>(() => ({
  overview: true,
  map: includeMap.value,
  logic: includeFlowSql.value,
  database: includeFlowSql.value,
  interface: includeNui.value,
  prompts: includePrompts.value,
  assets: true,
}));

/** The exact code a given part contributes to the compiled resource (powers the Code / Split views). */
export function partCode(part: ResourcePartId): { file: string; code: string } {
  const f = assembledFiles.value;
  const outputs = partOutputs(part)
  if (part === 'map') {
    const placed = mapFeatures.value.filter((feat) => !feat.source);
    const hasBlips = placed.some((feat) => feat.kind === 'blip' && pointRole(feat) === 'blip');
    const hasZones = placed.some((feat) => feat.kind !== 'blip');
    const ref = resourceIsExisting.value ? 'ScoutStudio.Locations' : 'Config.Locations'
    const locations = f.configLua.slice(Math.max(0, f.configLua.indexOf(ref))).split('\n-- Catalog, place and input')[0].trim()
    const places = compilePlaces(placed)
    const blips = STUDIO_BLIPS_LUA.replace('Config.Locations', ref)
    return {
      file: `${outputs[0]} · ${ref}` + (hasBlips ? `, and the blip code in ${outputs[1]}` : ''),
      code: placed.length
        ? [locations, hasBlips ? blips : '', places.client, hasZones ? ZONES_NOTE_LUA.replace('Config.Locations', ref) : ''].filter(Boolean).join('\n\n')
        : mapFeatures.value.length
          ? '-- Everything on the map comes from your own code and is edited in place there.\n-- Place a blip or draw a zone here to have Studio write code for it.'
          : '-- No map features yet. Place a blip or draw a zone on the map.',
    };
  }
  if (part === 'logic') {
    if(interaction.value)return {file:outputs.slice().reverse().join(' + '),code:f.clientLua+'\n\n'+f.serverLua}
    const c = compileFlowGraph(flowNodes.value, flowEdges.value, framework.value, dbDriver.value, f.res);
    return {
      file: outputs.slice().reverse().join(' + ') + ' · logic',
      code: `-- ${outputs[1]}\n${c.clientLua}\n\n-- ${outputs[0]}\n${c.serverLua}`,
    };
  }
  if (part === 'database') return { file: outputs[0], code: f.sql.trim() && includeFlowSql.value ? f.sql : f.serverLua };
  if (part === 'interface') return { file: outputs[0], code: f.html };
  if (part === 'prompts') return { file: outputs[outputs.length - 1] + ' · prompts section', code: [compiledActivity.value?.clientLua, customPrompts.value.length ? generatedPromptLua.value : ''].filter(Boolean).join('\n') };
  if (part === 'assets') {
    return { file:outputs[0],code:compilePlaces(mapFeatures.value.filter(f => !f.source)).client||'-- Pick an asset and choose Place here to generate local scenery.' };
  }
  if (interaction.value) return { file: outputs[0], code: f.configLua }
  return { file: 'fxmanifest.lua', code: f.fxmanifest };
}

/** Builds a rich context prompt so Scout AI works on exactly the same resource the visual studios edit. */
export function buildScoutPartPrompt(part:ResourcePartId):string {
  const {file,code}=partCode(part)
  const d=interaction.value
  const product=activeProduct.value
  const language=file.endsWith('.html')?'html':file.endsWith('.sql')?'sql':'lua'
  const typed={
    resource:resourceName.value, part, framework:framework.value, file,language,
    revision:compiledActivity.value?.revision??revision(code),source:resourcePath.value?'visual design for an existing path':'draft',
    selection:d?{recipe:d.recipe,title:d.title,product,callback:d.callback,request:['productId','requestId'],
      server:framework.value==='feather'?'shops.purchase.v1':resourceName.value+':order',reply:resourceName.value+':result',
      location:mapFeatures.value.find(p=>p.id===d.locationId),prompt:promptItems.value.find(p=>p.id===d.promptId),receipt:d.receipt}:
      part==='interface'?nuiDesignWidgets.value.filter(w=>w.callbackName).map(w=>({id:w.id,name:w.name,event:w.callbackName,bind:w.dataBindKey})).slice(0,24):
      part==='prompts'?promptItems.value.slice(0,12):part==='database'?sqlTables.value.slice(0,6).map(t=>({name:t.name,fields:t.columns.map(c=>c.name)})):
      part==='map'?mapFeatures.value.slice(0,6).map(({source,...p})=>({...p,owner:source?.fileName??'Studio'})):
      flowNodes.value.slice(0,16).map(n=>({kind:n.kind,side:n.side,config:n.config})),
    checks:assembledFiles.value.errors, gameplay:'No live result attached'
  }
  return 'Help me with this selection. Use the connected fields and identify any missing evidence.\n```json\n'+JSON.stringify(typed,null,2)+'\n```\nMy question: '
}

// Current disk owner of the active Studio design.
export const resourcePath = ref<string | null>(null);
/** True when importing a resource. The generator uses scout/ and source edits require review. */
export const resourceIsExisting = ref(false);
export const lastSavedAt = ref<number | null>(null);
const savedSignature = ref<string | null>(null);
const generatedSignature=ref('');
export const generatedChanged=computed(()=>generatedSignature.value!==JSON.stringify(assembledFiles.value));
/** Everything that would be lost if the Studio were cleared: the files it writes and the design behind them. */
export const filesSignature = computed(() => JSON.stringify(assembledFiles.value) + JSON.stringify(designSnapshot()));
export const hasUnsavedChanges = computed(() => savedSignature.value !== filesSignature.value);

export function markResourceSaved(path: string) {
  resourcePath.value = path;
  generatedSignature.value=JSON.stringify(assembledFiles.value);
  savedSignature.value = filesSignature.value;
  lastSavedAt.value = Date.now();
}

/** What is on screen now counts as "nothing to lose" (after loading a resource, or starting an empty one). */
export function markStudioClean() {
  generatedSignature.value=JSON.stringify(assembledFiles.value);
  savedSignature.value = filesSignature.value;
}

/** After undoing the first save keep the visible design as a recoverable draft. */
export function detachStudioDraft() {
  resourcePath.value=null
  resourceIsExisting.value=false
  writtenFingerprints.value={}
  designFingerprint=null
  savedSignature.value=null
  generatedSignature.value=''
  lastSavedAt.value=null
}

export function startDraftResource(name: string) {
  const clean = name.trim().replace(/[^a-zA-Z0-9_-]/g, '_') || 'my_resource';
  resetStudioParts();
  resourceName.value = clean;
  resourcePath.value = null;
  resourceIsExisting.value = false;
  writtenFingerprints.value = {};
  designFingerprint=null;
  lastSavedAt.value = null;
  markStudioClean();
}

// ==================== SAVED DESIGN ====================
// The parts built in Resource Studio (logic, tables, interface, prompts, map) are kept in
// `<resource>/.scout/studio.json`, so opening the resource again brings them back and Save
// never has to guess. The folder is left out of release zips.
export const STUDIO_DESIGN_PATH = ['.scout', 'studio.json'] as const;

/** Fingerprints of the generated files as Studio last wrote them, keyed by path inside the resource. */
const writtenFingerprints = ref<Record<string, string>>({});
let designFingerprint:string|null=null;
export function designConflict(content:string|null) {
  return (content===null ? null : textFingerprint(content))!==designFingerprint;
}
// A design can arrive with someone else's mod. Never use its keys as paths to read.
const generatedLayouts = {
  full: ['fxmanifest.lua', 'config.lua', 'client/main.lua', 'server/main.lua', 'sql/install.sql', 'html/index.html'],
  scout: ['scout/config.lua', 'scout/client.lua', 'scout/server.lua', 'scout/install.sql', 'scout/index.html'],
} as const;

export const managedStudioFiles = computed(() => {
  const base = resourcePath.value?.replace(/[\\/]+$/, '');
  if (!base) return [];
  const sep = base.includes('\\') ? '\\' : '/';
  const layout = resourceIsExisting.value ? 'scout' : 'full';
  return generatedLayouts[layout].flatMap((rel) => {
    const fingerprint = writtenFingerprints.value[rel];
    return typeof fingerprint === 'string'
      ? [{ rel, path: base + sep + rel.replaceAll('/', sep), fingerprint }]
      : [];
  });
});

export function isGeneratedFile(path: string) {
  const name = path.replace(/\\/g, '/').toLowerCase();
  return managedStudioFiles.value.some((file) => file.path.replace(/\\/g, '/').toLowerCase() === name);
}

/** Short fingerprint of a file's text. Only used to notice that a file changed outside the Studio. */
export function textFingerprint(text: string): string {
  const t = text.replace(/\r\n/g, '\n');
  let h1 = 0x811c9dc5;
  let h2 = 5381;
  for (let i = 0; i < t.length; i++) {
    const c = t.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 0x01000193);
    h2 = (Math.imul(h2, 33) + c) | 0;
  }
  return `${t.length}:${(h1 >>> 0).toString(16)}:${(h2 >>> 0).toString(16)}`;
}

function designSnapshot() {
  return {
    activity:interaction.value,
    identity: {
      author: author.value,
      description: description.value,
      framework: framework.value,
      dbDriver: flowStudioState.dbDriver,
      includeMap: includeMap.value,
      includeFlowSql: includeFlowSql.value,
      includeNui: includeNui.value,
      includePrompts: includePrompts.value,
    },
    prompts: { title: promptGroupTitle.value, style: promptStyle.value, items: promptItems.value },
    logic: { nodes: flowNodes.value, edges: flowEdges.value },
    database: { tables: sqlTables.value },
    interface: { widgets: nuiDesignWidgets.value },
    map: { features: mapFeatures.value },
  };
}

/** Keep the last on-disk fingerprints when recovering a visual draft. */
export function studioDraft() {
  if (!hasUnsavedChanges.value) return;
  return {
    path:resourcePath.value,
    name:resourceName.value,
    baseline:designFingerprint,
    serialized:JSON.stringify({version:1,layout:resourceIsExisting.value?'scout':'full',
      ...designSnapshot(), written:writtenFingerprints.value}),
  };
}

export function recoverStudioDraft(draft:NonNullable<ReturnType<typeof studioDraft>>) {
  if (!importStudioDesign(draft.serialized,true)) return false;
  resourcePath.value=draft.path;
  resourceName.value=draft.name;
  resourceIsExisting.value=JSON.parse(draft.serialized).layout==='scout';
  designFingerprint=draft.baseline;
  savedSignature.value=null;
  generatedSignature.value='';
  lastSavedAt.value=null;
  return true;
}

/** The design file's text for the files that were just written (`written`: path inside the resource to its text). */
export function exportStudioDesign(written: Array<{ rel: string; content: string }>, remember = true,
  values?: { features: MapFeature[]; nodes: typeof flowNodes.value }): string {
  const fingerprints: Record<string, string> = {};
  for (const w of written) fingerprints[w.rel.replace(/\\/g, '/')] = textFingerprint(w.content);
  if (remember) writtenFingerprints.value = fingerprints;
  const snapshot = designSnapshot();
  if (values) {
    snapshot.map.features = values.features;
    snapshot.logic.nodes = values.nodes;
  }
  const serialized = (
    JSON.stringify(
      { version: 1, layout: resourceIsExisting.value ? 'scout' : 'full', ...snapshot, written: fingerprints },
      null,
      2
    ) + '\n'
  );
  if (remember) designFingerprint=textFingerprint(serialized);
  return serialized;
}

/**
 * Load a saved design. Returns false, changing nothing, when the text is not a design this
 * version understands.
 */
export function importStudioDesign(raw: string, draft=false): boolean {
  const d=parseStudioDesign(raw,draft)
  if (!d) return false
  const {logic:{nodes,edges},database:{tables},interface:{widgets},map:{features},prompts:{items}}=d
  interaction.value=d.activity??null
  selectedProductId.value=interaction.value?.products[0]?.id??''
  const id = d.identity ?? {};
  if (typeof id.author === 'string') author.value = id.author;
  if (typeof id.description === 'string') description.value = id.description;
  if (typeof id.framework==='string') framework.value = id.framework as Framework;
  if (isDriver(id.dbDriver)) flowStudioState.dbDriver = id.dbDriver;
  for (const [key, target] of [
    ['includeMap', includeMap],
    ['includeFlowSql', includeFlowSql],
    ['includeNui', includeNui],
    ['includePrompts', includePrompts],
  ] as const) {
    if (typeof id[key] === 'boolean') target.value = id[key];
  }
  if (typeof d.prompts?.title === 'string') promptGroupTitle.value = d.prompts.title;
  if (d.prompts.style) promptStyle.value = d.prompts.style;
  promptItems.value = items;
  flowNodes.value = nodes;
  flowEdges.value = edges;
  sqlTables.value = tables;
  nuiDesignWidgets.value = widgets;
  mapFeatures.value = features;
  // A resource the Studio created from scratch keeps its files where they are (not under scout/).
  if (d.layout === 'full') resourceIsExisting.value = false;
  designFingerprint=textFingerprint(raw);
  writtenFingerprints.value = d.written && typeof d.written === 'object' ? { ...d.written } : {};
  return true;
}

/**
 * True when a generated file on disk is not what the Studio last wrote there: it was edited by
 * hand, or it comes from before designs were saved. Saving over it would lose that work.
 */
export function changedOutsideStudio(rel: string, diskText: string, newText: string): boolean {
  if (diskText.replace(/\r\n/g, '\n') === newText.replace(/\r\n/g, '\n')) return false;
  const known = writtenFingerprints.value[rel.replace(/\\/g, '/')];
  return known !== textFingerprint(diskText);
}

/** Clears every part so a newly selected resource never shows another resource's leftovers. */
export function resetStudioParts() {
  scanCoverage.value=emptyCoverage()
  interaction.value=null
  selectedProductId.value=''
  flowStudioState.dbDriver='oxmysql'
  framework.value='standalone'
  mapFeatures.value = [];
  flowNodes.value = [];
  flowEdges.value = [];
  sqlTables.value = [];
  nuiDesignWidgets.value = [];
  resetMenuSession()
  promptItems.value = [];
  promptGroupTitle.value='Interactions';
  promptStyle.value='native';
  author.value='Scout Creator';
  description.value='Built with Scout IDE';
  includeNui.value=includeMap.value=includeFlowSql.value=includePrompts.value=true;
}

export function inferFramework(deps: string[]): 'vorp' | 'feather' | 'bcc' | 'rsg' | 'standalone' {
  const d = deps.map((x) => x.toLowerCase());
  if (d.some((x) => x.includes('feather-core') || x === 'feather')) return 'feather';
  if (d.some((x) => x.includes('vorp'))) return 'vorp';
  if (d.some((x) => x.includes('rsg'))) return 'rsg';
  if (d.some((x) => x.includes('bcc'))) return 'bcc';
  return 'standalone';
}

export function bindExistingResource(info: { name: string; path: string; dependencies: string[] }) {
  resourceName.value = info.name;
  resourcePath.value = info.path;
  resourceIsExisting.value = true;
  framework.value = inferFramework(info.dependencies);
  const d = info.dependencies.map((x) => x.toLowerCase());
  if (d.includes('feather-mysql')) flowStudioState.dbDriver = 'feather-mysql';
  else if (d.some((x) => x.includes('feather-sql') || x.includes('feathersql'))) flowStudioState.dbDriver = 'feathersql';
  else if (d.some((x) => x.includes('oxmysql'))) flowStudioState.dbDriver = 'oxmysql';
  writtenFingerprints.value = {};
  designFingerprint=null;
  savedSignature.value = null;
  lastSavedAt.value = null;
}

/**
 * Files Resource Studio will write. Drafts get a complete resource; existing resources get
 * generated files under `scout/`. Source field changes and manifest edits are planned separately.
 */
export function plannedResourceWrites(base: string, sep: string): Array<{ path: string; content: string }> {
  const f = assembledFiles.value;
  if (resourceIsExisting.value) {
    const out = [
      { path: `${base}${sep}scout${sep}config.lua`, content: f.configLua },
      { path: `${base}${sep}scout${sep}client.lua`, content: f.clientLua },
      { path: `${base}${sep}scout${sep}server.lua`, content: f.serverLua },
    ];
    if (includeFlowSql.value && f.sql.trim()) out.push({ path: `${base}${sep}scout${sep}install.sql`, content: f.sql });
    if (f.hasMenu) out.push({ path: `${base}${sep}scout${sep}index.html`, content: f.html });
    return out;
  }
  const out = [
    { path: `${base}${sep}fxmanifest.lua`, content: f.fxmanifest },
    { path: `${base}${sep}config.lua`, content: f.configLua },
    { path: `${base}${sep}client${sep}main.lua`, content: f.clientLua },
    { path: `${base}${sep}server${sep}main.lua`, content: f.serverLua },
  ];
  if (includeFlowSql.value && f.sql.trim()) out.push({ path: `${base}${sep}sql${sep}install.sql`, content: f.sql });
  if (f.hasMenu) out.push({ path: `${base}${sep}html${sep}index.html`, content: f.html });
  return out;
}

/** Keep the author's directives and load Scout libraries before the generated handlers. */
export function scoutManifestPatch(existingManifest: string,protectPage=false):string|null{
  const f=assembledFiles.value
  const extras=includePrompts.value&&customPrompts.value.length>0
  const driver=drivers[dbDriver.value]
  return patchManifest(existingManifest,{
    dependencies:f.dependencies,
    page:f.hasMenu,
    serverLibrary:f.needsDb?driver.include??undefined:undefined,
    clientLibrary:extras&&promptStyle.value==='kibook'?'@uiprompt/uiprompt.lua':undefined,
  },protectPage)
}

// The sample content shown before a resource is picked is not unsaved work.
markStudioClean();
