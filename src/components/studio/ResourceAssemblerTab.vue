<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import {
  Package,
  MapPin,
  Workflow,
  Database,
  CheckCircle2,
  FolderPlus,
  FileCode2,
  Play,
  Copy,
  CornerDownLeft,
  Sparkles,
  Search,
  Plus,
  Trash2,
  Keyboard,
  PanelsTopLeft,
  ImageOff,
} from 'lucide-vue-next';
import {createPlacement,displayModel,type PlaceRole} from '@/core/studio/places'
import {mapFeatures, mapStudioState,snapshotMapHistory,type BlipItem} from '@/components/map/mapStudioModel';
import { flowNodes, sqlTables } from '@/components/flow/flowModel';
import { nuiDesignWidgets } from '@/components/nui/nuiDesignerModel';
import {
  resourceName,
  author,
  framework,
  includeMap,
  includeFlowSql,
  includeNui,
  includePrompts,
  dbDriver,
  RDR3_CONTROLS,
  promptGroupTitle,
  promptStyle,
  promptItems,
  customPrompts,
  addPromptRow,
  updatePromptControl,
  generatedPromptLua,
  interaction,
  filesSignature,
  promptResource,
  promptIssues,
  type PromptItem,
  assembledFiles,
} from '@/composables/useResourceProject';
import { isMenu } from '@/core/studio/interaction'
import { connectPrompt, followsActivity, promptEvent, type PromptAction } from '@/core/studio/promptLinks'
import { checkPrompt, promptTrials } from '@/core/studio/promptTrials'
import { backend, friendlyError, type RedLookupEntry } from '@/composables/useBackend';

const props = defineProps<{
  workspaceRoot: string | null;
  mode?: 'assembler' | 'prompts' | 'assets';
  embedded?: boolean;
}>();

const emit = defineEmits<{
  (e: 'open-generated-file', payload: { path: string; name: string; content: string; context: string }): void;
  (e: 'insert-code', code: string): void;
  (e: 'simulate-code', payload: { name: string; content: string }): void;
  (e: 'workspace-changed'): void;
  (e: 'toast', msg: string): void;
  (e: 'save-resource'): void;
}>();

type StudioMode = 'assembler' | 'prompts' | 'assets';
const studioMode = ref<StudioMode>(props.mode ?? 'assembler');
watch(
  () => props.mode,
  (m) => {
    if (m) studioMode.value = m;
  }
);

// ==================== 1. UNIFIED 1-CLICK RESOURCE ASSEMBLER ====================
type PreviewKey = 'fxmanifest' | 'config' | 'client' | 'server' | 'sql' | 'html';
const PREVIEW_FILES: Array<{ key: PreviewKey; label: string }> = [
  { key: 'fxmanifest', label: 'fxmanifest.lua' },
  { key: 'config', label: 'config.lua' },
  { key: 'client', label: 'client/main.lua' },
  { key: 'server', label: 'server/main.lua' },
  { key: 'sql', label: 'sql/install.sql' },
  { key: 'html', label: 'html/index.html' },
];
const previewFileKey = ref<PreviewKey>('fxmanifest');
const previewFileLabel = computed(
  () => PREVIEW_FILES.find((p) => p.key === previewFileKey.value)?.label ?? 'this file'
);
const exporting = ref(false);


const activePreviewCode = computed(() => {
  const f = assembledFiles.value;
  if (previewFileKey.value === 'fxmanifest') return f.fxmanifest;
  if (previewFileKey.value === 'config') return f.configLua;
  if (previewFileKey.value === 'client') return f.clientLua;
  if (previewFileKey.value === 'server') return f.serverLua;
  if (previewFileKey.value === 'sql') return f.sql;
  return f.html;
});

async function exportFullResourceToWorkspace() {
  const f = assembledFiles.value;
  if (!props.workspaceRoot) {
    openAllAsTabs();
    emit('toast', 'No folder is open, so the files were opened in tabs instead.');
    return;
  }
  exporting.value = true;
  try {
    const sep = props.workspaceRoot.includes('\\') ? '\\' : '/';
    const base = `${props.workspaceRoot}${sep}${f.res}`;
    const writes: Array<[string, string]> = [
      [`${base}${sep}fxmanifest.lua`, f.fxmanifest],
      [`${base}${sep}config.lua`, f.configLua],
      [`${base}${sep}client${sep}main.lua`, f.clientLua],
      [`${base}${sep}server${sep}main.lua`, f.serverLua],
    ];
    if (includeFlowSql.value) writes.push([`${base}${sep}sql${sep}install.sql`, f.sql]);
    if (includeNui.value) writes.push([`${base}${sep}html${sep}index.html`, f.html]);

    if (f.errors.length) throw new Error(f.errors.join('\n'));
    await backend.commitFiles(writes.map(([path, content]) => ({ path, content, expected: null })), true);
    emit('workspace-changed');
    emit('open-generated-file', {
      path: `${base}${sep}fxmanifest.lua`,
      name: 'fxmanifest.lua',
      content: f.fxmanifest,
      context: 'manifest',
    });
    emit('toast', `Created ${f.res} with ${writes.length} files in your folder.`);
  } catch (err) {
    emit('toast', `Could not create ${f.res}. ${friendlyError(err)}`);
  } finally {
    exporting.value = false;
  }
}

function openAllAsTabs() {
  const f = assembledFiles.value;
  emit('open-generated-file', { path: `${f.res}/fxmanifest.lua`, name: 'fxmanifest.lua', content: f.fxmanifest, context: 'manifest' });
  emit('open-generated-file', { path: `${f.res}/config.lua`, name: 'config.lua', content: f.configLua, context: 'shared' });
  emit('open-generated-file', { path: `${f.res}/client/main.lua`, name: 'client/main.lua', content: f.clientLua, context: 'client' });
  emit('open-generated-file', { path: `${f.res}/server/main.lua`, name: 'server/main.lua', content: f.serverLua, context: 'server' });
  if (includeFlowSql.value) {
    emit('open-generated-file', { path: `${f.res}/sql/install.sql`, name: 'install.sql', content: f.sql, context: 'sql' });
  }
  if (includeNui.value) {
    emit('open-generated-file', { path: `${f.res}/html/index.html`, name: 'index.html', content: f.html, context: 'nui' });
  }
  emit('toast', `Opened the files for ${f.res} in tabs.`);
}

// ==================== 3. VISUAL PED / VEHICLE / OBJECT / BLIP BROWSER ====================
const assetKind = ref<'ped' | 'vehicle' | 'object' | 'blip'>('ped');
const assetQuery = ref('');
const assetResults = ref<RedLookupEntry[]>([]);
const assetLoading = ref(false);
/** True when the last search threw, so the empty state can say so instead of "nothing found". */
const assetFailed = ref(false);
/** Pictures come from redlookup.com. Ids whose picture did not load (offline, missing) get a placeholder. */
const failedThumbs = ref(new Set<number>());

const ASSET_KIND_WORDS: Record<'ped' | 'vehicle' | 'object' | 'blip', string> = {
  ped: 'peds or horses',
  vehicle: 'wagons or boats',
  object: 'props',
  blip: 'map blips',
};

const places=computed(()=>mapFeatures.value.filter((p):p is BlipItem=>p.kind==='blip'&&!p.anchorId))
const origin=ref(places.value.find(p=>p.id===mapStudioState.anchorId)?.id??places.value[0]?.id??'')
const anchor=computed(()=>places.value.find(p=>p.id===origin.value))
const rotation=ref(anchor.value?.heading||0)
watch(anchor,p=>{rotation.value=p?.heading??0})
const role=computed<PlaceRole>(()=>assetKind.value==='object'?'prop':assetKind.value)
const onlyStars=ref(false)
const favorites=ref<RedLookupEntry[]>([])
const replace=ref('')
const pendingReplacement=ref('')
const matching=computed(()=>mapFeatures.value.filter((p):p is BlipItem=>p.kind==='blip'&&!p.source&&p.role===role.value&&!!p.anchorId))
const replaced=computed(()=>matching.value.filter(p=>(p.model||p.sprite)===replace.value))
watch([assetKind,replace],()=>{pendingReplacement.value='';if(!replaced.value.length)replace.value=''})
const key='scout:favorite-assets:v1'
try{
  const cache=JSON.parse(localStorage.getItem(key)||'[]')
  if(Array.isArray(cache))favorites.value=cache.filter(item=>item&&typeof item.name==='string'&&/^[\w-]+$/.test(item.name)&&typeof item.hash_hex==='string')
}catch{/* Storage is optional. */}
const shownAssets=computed(()=>onlyStars.value?favorites.value.filter(f=>f.kind===assetKind.value&&[f.name,displayModel(f.name),f.hash_hex].some(t=>t.toLowerCase().includes(assetQuery.value.toLowerCase()))):assetResults.value)
const starred=(item:RedLookupEntry)=>favorites.value.some(i=>i.name===item.name&&i.kind===item.kind)
function star(item:RedLookupEntry){
  favorites.value=starred(item)?favorites.value.filter(i=>i.name!==item.name||i.kind!==item.kind):[item,...favorites.value].slice(0,300)
  try{localStorage.setItem(key,JSON.stringify(favorites.value))}catch{emit('toast','Favorites are available for this session only.')}
}
function addAsset(item:RedLookupEntry){
  if(item.kind!==assetKind.value||!/^[\w-]{1,80}$/.test(item.name))return
  if(replaced.value.length){
    if(pendingReplacement.value!==item.name){pendingReplacement.value=item.name;return}
    snapshotMapHistory()
    const rows=replaced.value
    for(const row of rows){
      if(row.label===displayModel(replace.value))row.label=displayModel(item.name)
      if(role.value==='blip')row.sprite=item.name
      else row.model=item.name
    }
    emit('toast','Updated '+rows.length+' placements. Use map undo to revert.')
    replace.value=''
    return
  }
  if(!anchor.value||!Number.isFinite(rotation.value))return
  snapshotMapHistory()
  const point=createPlacement(anchor.value,role.value,item.name,rotation.value)
  mapFeatures.value.push(point)
  mapStudioState.selectedId=point.id
  mapStudioState.focusRequestId++
  mapStudioState.placementRequest++
}
let request=0
async function fetchAssets() {
  const id=++request
  assetLoading.value = true;
  try {
    const found = await backend.searchRedLookup(
      assetQuery.value.trim().replace(/\s+/g,'_'),
      assetKind.value,
      undefined,
      60
    );
    if(request!==id)return
    assetResults.value=found
    assetFailed.value = false;
    failedThumbs.value.clear();
  } catch {
    if(request!==id)return
    assetResults.value = [];
    assetFailed.value = true;
  } finally {
    if(request===id)assetLoading.value = false;
  }
}

let assetTimer: number | undefined;
watch([assetKind, assetQuery], () => {
  ++request
  assetResults.value=[]
  assetLoading.value=true
  window.clearTimeout(assetTimer);
  assetTimer = window.setTimeout(fetchAssets, 140);
});

onMounted(fetchAssets);

function buildSpawnSnippet(item: RedLookupEntry): string {
  if (item.kind === 'ped') {
    return [
      `-- Spawn RedM Ped: ${item.name} (${item.hash_hex})`,
      `local model = \`${item.name}\``,
      'RequestModel(model)',
      'local start = GetGameTimer()',
      'while not HasModelLoaded(model) and GetGameTimer() - start < 8000 do Wait(10) end',
      "if not HasModelLoaded(model) then SetModelAsNoLongerNeeded(model) return print('Model unavailable') end",
      'local coords = GetEntityCoords(PlayerPedId())',
      'local ped = CreatePed(model, coords.x + 1.5, coords.y, coords.z, 0.0, true, false, false, false)',
      'Citizen.InvokeNative(0x283978A15512B2FE, ped, true) -- Required in RedM, or the ped stays invisible',
      'SetModelAsNoLongerNeeded(model)',
    ].join('\n');
  }
  if (item.kind === 'vehicle') {
    return [
      `-- Spawn RedM Vehicle/Wagon: ${item.name} (${item.hash_hex})`,
      `local model = \`${item.name}\``,
      'RequestModel(model)',
      'local start = GetGameTimer()',
      'while not HasModelLoaded(model) and GetGameTimer() - start < 8000 do Wait(10) end',
      "if not HasModelLoaded(model) then SetModelAsNoLongerNeeded(model) return print('Model unavailable') end",
      'local coords = GetEntityCoords(PlayerPedId())',
      'local veh = CreateVehicle(model, coords.x + 3.0, coords.y, coords.z, GetEntityHeading(PlayerPedId()), true, false)',
      'SetModelAsNoLongerNeeded(model)',
    ].join('\n');
  }
  if (item.kind === 'blip') {
    return [
      `-- Create RedM Blip: ${item.name} (${item.hash_hex})`,
      'local coords = GetEntityCoords(PlayerPedId())',
      'local blip = Citizen.InvokeNative(0x554D9D53F696D002, 1664425300, coords.x, coords.y, coords.z)',
      `SetBlipSprite(blip, \`${item.name}\`, true)`,
    ].join('\n');
  }
  return [
    `-- Spawn RedM Prop/Object: ${item.name} (${item.hash_hex})`,
    `local model = \`${item.name}\``,
    'RequestModel(model)',
    'local start = GetGameTimer()',
      'while not HasModelLoaded(model) and GetGameTimer() - start < 8000 do Wait(10) end',
      "if not HasModelLoaded(model) then SetModelAsNoLongerNeeded(model) return print('Model unavailable') end",
    'local coords = GetEntityCoords(PlayerPedId())',
    'local obj = CreateObject(model, coords.x + 1.2, coords.y, coords.z, true, false, false)',
    'PlaceObjectOnGroundProperly(obj)',
    'SetModelAsNoLongerNeeded(model)',
  ].join('\n');
}

function assetImageUrl(item: RedLookupEntry): string | null {
  if (!item.image) return null;
  if (item.image.startsWith('http')) return item.image;
  return `https://redlookup.com${item.image.startsWith('/') ? '' : '/'}${item.image}`;
}

/** The picture to show, or null when there is none or it failed to load. */
function thumbUrl(item: RedLookupEntry): string | null {
  if (failedThumbs.value.has(item.id)) return null;
  return assetImageUrl(item);
}

async function copyText(txt: string, what: string) {
  try {
    await navigator.clipboard.writeText(txt);
    emit('toast', `Copied ${what}.`);
  } catch {
    emit('toast', 'Could not copy to the clipboard.');
  }
}

// Plain names for the keys in the prompt picker, keyed by control hash and checked against the bundled
// RedLookup control data. The exact control name and hash stay in the generated code.
const CONTROL_LABELS: Record<string, string> = {
  '0x760A9C6F': 'Interact',
  '0xCEFD9220': 'Enter',
  '0xD9D0E1C0': 'Jump',
  '0xE30CD707': 'Reload',
  '0xB2F377E8': 'Melee attack',
  '0x4CC0E2FE': 'Open satchel',
  '0xF3830D8E': 'Open journal',
  '0x8CC9CD42': 'Next menu tab',
};
function controlLabel(c: { key: string; name: string; hash: string }): string {
  const key = c.key === 'SPACE' ? 'Space' : c.key;
  return `${key}: ${CONTROL_LABELS[c.hash] ?? c.name}`;
}

const PROMPT_STYLE_LABELS: Record<'native' | 'bcc' | 'kibook', string> = {
  native: 'no library',
  bcc: 'bcc-utils',
  kibook: 'uiprompt',
};
const promptStyleLabel = computed(() => PROMPT_STYLE_LABELS[promptStyle.value]);
const canOpenMenu=computed(()=>includeNui.value&&(interaction.value?isMenu(interaction.value.recipe):nuiDesignWidgets.value.length>0))
const eventNames=computed(()=>flowNodes.value.filter(n=>n.kind==='trigger_local'&&(includeFlowSql.value||'source' in n)).map(n=>n.config.localEvent))
const trying=ref('')
const narrowCode=ref(false)
const inputResult=ref<{id:string;message:string;ok:boolean}>()
let rehearsal=0
watch(filesSignature,()=>{
  rehearsal++
  trying.value=''
  inputResult.value=undefined
},{flush:'sync'})
function choose(p:PromptItem,e:Event){
  connectPrompt(p,(e.target as HTMLSelectElement).value as PromptAction,interaction.value)
}
function keyMode(p:PromptItem,e:Event){
  p.mode=(e.target as HTMLSelectElement).value==='hold'?'hold':'tap'
  if(p.mode==='hold'&&p.holdMs<100)p.holdMs=1000
}
function actionHint(p:PromptItem) {
  if(p.action==='display')return 'Shows the key and label only. Choose an action to make something happen.'
  if(p.action==='menu')return 'Opens the player menu.'
  if(p.action==='job'&&!p.event?.trim())return 'Picks up a parcel here. Use the main job prompt to deliver it.'
  const event=promptEvent(p,promptResource.value)
  return eventNames.value.includes(event)?'Connected to a local event in Logic.':'No listener found in Logic. Link this event there or handle it in your own Lua.'
}
async function tryInput(p:PromptItem){
  const token=++rehearsal
  trying.value=p.id
  inputResult.value=undefined
  try{
    const build=assembledFiles.value
    const trials=promptTrials(p,mapFeatures.value,build,promptStyle.value,interaction.value)
    const checks=await checkPrompt(trials,build.res,(res,task)=>backend.simulateResource(res,task))
    if(token!==rehearsal)return
    const result=p.action==='menu'?'The menu opened.':p.action==='job'&&!p.event?.trim()?'The client sent one job request.':p.action==='display'?'No action was sent.':'The client sent one local event.'
    inputResult.value={id:p.id,ok:true,message:checks.length+' client checks passed. '+result+' Other keys and press types did not trigger it.'+(p.locationId?' It stayed off at a distance.':'')}
  }catch(error){
    if(token===rehearsal)inputResult.value={id:p.id,ok:false,message:friendlyError(error)}
  }finally{if(token===rehearsal)trying.value=''}
}
</script>

<template>
  <div class="ra-shell">
    <!-- Top Mode Switcher -->
    <header v-if="!embedded" class="ra-header">
      <div class="ra-brand">
        <Package :size="15" class="ra-ico" aria-hidden="true" />
        <span class="ra-title">Resource Studio</span>
      </div>
      <div class="ra-tabs">
        <button type="button" :class="{ active: studioMode === 'assembler' }" :aria-pressed="studioMode === 'assembler'" @click="studioMode = 'assembler'">
          <Sparkles :size="12" aria-hidden="true" /> Overview
        </button>
        <button type="button" :class="{ active: studioMode === 'prompts' }" :aria-pressed="studioMode === 'prompts'" @click="studioMode = 'prompts'">
          <Keyboard :size="12" aria-hidden="true" /> Prompts
        </button>
        <button type="button" :class="{ active: studioMode === 'assets' }" :aria-pressed="studioMode === 'assets'" @click="studioMode = 'assets'">
          <Database :size="12" aria-hidden="true" /> Assets
        </button>
      </div>
    </header>

    <!-- MODE 1: OVERVIEW -->
    <div v-if="studioMode === 'assembler'" class="ra-assembler">
      <aside class="ra-config">
        <div v-if="!embedded" class="cfg-sec">
          <h3>About this resource</h3>
          <label class="cfg-field">
            <span>Folder name</span>
            <input v-model="resourceName" type="text" placeholder="my_resource" />
          </label>
          <label class="cfg-field">
            <span>Framework</span>
            <select v-model="framework">
              <option value="feather">Feather</option>
              <option value="vorp">VORP</option>
              <option value="bcc">BCC</option>
              <option value="rsg">RSG</option>
              <option value="standalone">Standalone</option>
            </select>
          </label>
          <label class="cfg-field">
            <span>Author</span>
            <input v-model="author" type="text" />
          </label>
        </div>

        <div class="cfg-sec">
          <h3>Include in {{ resourceName }}</h3>
          <label class="studio-link-card" :class="{ on: includeMap }">
            <input v-model="includeMap" type="checkbox" />
            <MapPin :size="15" class="card-ico map" aria-hidden="true" />
            <div>
              <strong>Map &amp; Zones</strong>
              <span>{{ mapFeatures.length }} blips and zones</span>
            </div>
            <CheckCircle2 v-if="includeMap" :size="14" class="chk" aria-hidden="true" />
          </label>

          <label class="studio-link-card" :class="{ on: includeFlowSql }">
            <input v-model="includeFlowSql" type="checkbox" />
            <Workflow :size="15" class="card-ico flow" aria-hidden="true" />
            <div>
              <strong>Logic &amp; Database</strong>
              <span>{{ flowNodes.length }} steps · {{ sqlTables.length }} tables ({{ dbDriver }})</span>
            </div>
            <CheckCircle2 v-if="includeFlowSql" :size="14" class="chk" aria-hidden="true" />
          </label>

          <label class="studio-link-card" :class="{ on: includeNui }">
            <input v-model="includeNui" type="checkbox" />
            <PanelsTopLeft :size="15" class="card-ico nui" aria-hidden="true" />
            <div>
              <strong>Interface</strong>
              <span>{{ nuiDesignWidgets.length }} elements and the Lua that drives them</span>
            </div>
            <CheckCircle2 v-if="includeNui" :size="14" class="chk" aria-hidden="true" />
          </label>

          <label class="studio-link-card" :class="{ on: includePrompts }">
            <input v-model="includePrompts" type="checkbox" />
            <Keyboard :size="15" class="card-ico flow" aria-hidden="true" />
            <div>
              <strong>Prompts</strong>
              <span>{{ promptItems.length }} prompts · {{ promptStyleLabel }}</span>
            </div>
            <CheckCircle2 v-if="includePrompts" :size="14" class="chk" aria-hidden="true" />
          </label>
        </div>

        <div class="cfg-cta">
          <button
            v-if="!embedded"
            type="button"
            class="big-btn primary"
            :disabled="exporting"
            :aria-busy="exporting"
            @click="embedded ? emit('save-resource') : exportFullResourceToWorkspace()"
          >
            <FolderPlus :size="14" aria-hidden="true" />
            <span>{{ embedded ? `Save ${resourceName}` : exporting ? 'Creating…' : workspaceRoot ? 'Create Resource Files' : 'Open Files in Tabs' }}</span>
          </button>
          <div class="cta-row">
            <button v-if="!embedded" type="button" class="big-btn" @click="openAllAsTabs">
              <FileCode2 :size="13" aria-hidden="true" /> Open All Files
            </button>
            <button
              type="button"
              class="big-btn"
              title="Runs this resource's client script in the simulator. No game needed."
              @click="emit('simulate-code', { name: `${assembledFiles.res}/client/main.lua`, content: assembledFiles.clientLua })"
            >
              <Play :size="13" aria-hidden="true" /> Run in Simulator
            </button>
          </div>
        </div>
      </aside>

      <section class="ra-preview">
        <div class="prev-tabs">
          <button
            v-for="pf in PREVIEW_FILES"
            :key="pf.key"
            type="button"
            :class="{ active: previewFileKey === pf.key }"
            :aria-pressed="previewFileKey === pf.key"
            @click="previewFileKey = pf.key"
          >
            {{ pf.label }}
          </button>
          <button type="button" class="copy-prev-btn" :title="`Copy ${previewFileLabel}`" @click="copyText(activePreviewCode, previewFileLabel)">
            <Copy :size="12" aria-hidden="true" /> Copy
          </button>
        </div>
        <pre class="prev-code" tabindex="0" :aria-label="`Preview of ${previewFileLabel}`"><code>{{ activePreviewCode }}</code></pre>
      </section>
    </div>

    <!-- MODE 2: PROMPTS -->
    <div v-else-if="studioMode === 'prompts'" class="ra-prompts" :class="{'view-prompt-lua':narrowCode}">
      <div class="pr-left">
        <div class="pr-stage">
          <div class="pr-stage-label">Prompt preview · all locations</div>
          <div class="rdr2-hud">
            <div class="rdr2-group-title">{{ interaction?.title || promptGroupTitle }}</div>
            <div class="rdr2-prompt-row">
              <div v-for="p in promptItems" :key="p.id" class="rdr2-prompt-item">
                <span class="rdr2-key" :class="{ hold: p.mode === 'hold' }">{{ p.keyHint }}</span>
                <span class="rdr2-lbl">{{ p.label }}</span>
              </div>
            </div>
          </div>
        </div>

        <div class="pr-controls">
          <div class="pr-row-top">
            <label class="cfg-field" style="flex: 1">
              <span>{{ interaction?'Group title away from the activity':'Title shown above the prompts' }}</span>
              <input v-model="promptGroupTitle" type="text" />
            </label>
            <label class="cfg-field">
              <span>Write the code with</span>
              <select v-model="promptStyle">
                <option value="native">No library (game natives)</option>
                <option value="bcc">bcc-utils</option>
                <option value="kibook">uiprompt (kibook)</option>
              </select>
            </label>
            <button type="button" class="big-btn primary" style="align-self: flex-end" @click="addPromptRow">
              <Plus :size="13" aria-hidden="true" /> Add Prompt
            </button>
          </div>

          <button type="button" class="big-btn pr-switch" @click="narrowCode=true">Show prompt Lua</button>
          <p class="pr-description">Test the generated client with simulated key presses. {{ promptStyle==='native'?'': 'This uses a stand-in for '+promptStyleLabel+'.' }} {{ interaction?'Edit the main prompt in Guided.':'' }}</p>
          <ul v-if="promptIssues.length" class="pr-alerts" aria-live="polite">
            <li v-for="message in [...new Set(promptIssues)]" :key="message">{{ message }}</li>
          </ul>
          <datalist id="studio-local-events"><option v-for="name in eventNames" :key="name" :value="name" /></datalist>
          <div class="pr-list">
            <div v-for="(p, idx) in customPrompts" :key="p.id" class="pr-item-row">
              <input
                v-model="p.label"
                type="text"
                class="pr-lbl-in"
                placeholder="What the prompt says"
                :aria-label="`Text for prompt ${idx + 1}`"
              />
              <select
                :value="p.controlHash"
                :aria-label="`Key for prompt ${idx + 1}`"
                @change="updatePromptControl(p, ($event.target as HTMLSelectElement).value)"
              >
                <option v-for="c in RDR3_CONTROLS" :key="c.hash" :value="c.hash" :title="`${c.name} (${c.hash})`">
                  {{ controlLabel(c) }}
                </option>
              </select>
              <select :value="p.mode" @change="keyMode(p,$event)" :aria-label="`How to press the key for prompt ${idx + 1}`">
                <option value="hold">Hold</option>
                <option value="tap">Tap</option>
              </select>
              <label v-if="p.mode==='hold'&&promptStyle!=='kibook'">Hold (ms)
                <input v-model.number="p.holdMs" type="number" min="100" max="30000" step="50" />
              </label>
              <span v-else-if="p.mode==='hold'">Library timing</span>
              <label>Action<select :value="p.action||'event'" @change="choose(p,$event)">
                <option value="menu" :disabled="!canOpenMenu">Open menu{{ canOpenMenu?'':' (add a menu first)' }}</option>
                <option value="job" :disabled="interaction?.recipe!=='delivery'">Start job{{ interaction?.recipe==='delivery'?'':' (needs a delivery)' }}</option>
                <option value="event">Custom event</option>
                <option value="display">Display only</option>
              </select></label>
              <label>Location<select v-model="p.locationId" :disabled="followsActivity(p,interaction)&&p.locationId===interaction?.locationId">
                <option :value="undefined">Everywhere</option>
                <option v-for="place in mapFeatures.filter(f=>f.kind==='blip')" :key="place.id" :value="place.id">{{ place.label }}</option>
              </select></label>
              <label v-if="!p.action||p.action==='event'||p.action==='job'&&p.event">
                Local event<input v-model="p.event" list="studio-local-events" :placeholder="promptResource+':prompt:'+p.id" />
              </label>
              <button
                v-if="customPrompts.length"
                type="button"
                class="pr-del"
                title="Remove prompt"
                :aria-label="`Remove prompt ${p.label || idx + 1}`"
                @click="promptItems.splice(promptItems.findIndex(row=>row.id===p.id),1)"
              >
                <Trash2 :size="13" aria-hidden="true" />
              </button>
              <p class="pr-description">{{ p.mode==='tap'?'Tap':promptStyle==='kibook'?'Hold':'Hold for '+(p.holdMs/1000)+' s' }} {{ p.keyHint }} · {{ actionHint(p) }}</p>
              <button type="button" class="big-btn" :aria-label="'Test prompt '+p.label" :disabled="!!trying||promptIssues.length>0||!includePrompts" @click="tryInput(p)">
                <Play :size="13" aria-hidden="true" /> {{ trying===p.id?'Testing…':'Test prompt' }}
              </button>
              <p v-if="inputResult?.id===p.id" role="status" class="pr-description" :class="{'pr-alerts':!inputResult.ok}">{{ inputResult.message }}</p>
            </div>
          </div>
        </div>
      </div>

      <div class="pr-right">
        <div class="prev-tabs">
          <span class="pr-code-title">Code for these prompts</span>
          <button type="button" class="big-btn pr-switch" @click="narrowCode=false">Back to prompts</button>
          <div style="margin-left: auto; display: flex; gap: 6px">
            <button type="button" class="copy-prev-btn" :disabled="!generatedPromptLua||promptIssues.length>0" @click="copyText(generatedPromptLua, 'the prompt code')">
              <Copy :size="12" aria-hidden="true" /> Copy
            </button>
            <button
              type="button"
              class="copy-prev-btn accent"
              title="Adds this code to the file you are editing, at the cursor"
              :disabled="!generatedPromptLua||promptIssues.length>0"
              @click="emit('insert-code', generatedPromptLua)"
            >
              <CornerDownLeft :size="12" aria-hidden="true" /> Insert in Editor
            </button>
          </div>
        </div>
        <pre class="prev-code" tabindex="0" aria-label="Code for these prompts"><code>{{ generatedPromptLua || 'Add an extra prompt to see the Lua here.' }}</code></pre>
      </div>
    </div>

    <!-- MODE 3: ASSETS -->
    <div v-else class="ra-assets">
      <div class="as-bar">
        <div class="as-pills">
          <button type="button" :class="{ active: assetKind === 'ped' }" :aria-pressed="assetKind === 'ped'" @click="assetKind = 'ped'">Peds &amp; Horses</button>
          <button type="button" :class="{ active: assetKind === 'vehicle' }" :aria-pressed="assetKind === 'vehicle'" @click="assetKind = 'vehicle'">Wagons &amp; Boats</button>
          <button type="button" :class="{ active: assetKind === 'object' }" :aria-pressed="assetKind === 'object'" @click="assetKind = 'object'">Props &amp; Objects</button>
          <button type="button" :class="{ active: assetKind === 'blip' }" :aria-pressed="assetKind === 'blip'" @click="assetKind = 'blip'">Map Blips</button>
        </div>
        <div class="as-search">
          <Search :size="13" aria-hidden="true" />
          <input
            v-model="assetQuery"
            type="text"
            aria-label="Search assets"
            placeholder="Search by name or hash, for example: arabian"
          />
        </div>
      </div>

      <section class="as-placement" aria-label="Placement">
        <button type="button" :aria-pressed="onlyStars" @click="onlyStars=!onlyStars">★ Favorites</button>
        <label v-if="places.length">Place at<select v-model="origin"><option v-for="a in places" :key="a.id" :value="a.id">{{ a.label }}</option></select></label>
        <label v-if="anchor">Facing (°)<input v-model.number="rotation" type="number" min="0" max="360" /></label>
        <label v-if="matching.length">Replace across locations<select v-model="replace"><option value="">Place a new asset</option>
          <option v-for="n in [...new Set(matching.map(a=>a.model||a.sprite))]" :key="n">{{ n }}</option>
        </select></label>
        <span v-if="replaced.length">Replacing {{ replaced.map(a=>a.label).join(', ') }}. Choose a model and confirm.</span>
        <span v-else-if="!places.length">Add a location on the map to place assets.</span>
        <span v-else>Local scenery follows its location. Check streaming and cleanup on the map.</span>
      </section>
      <div v-if="assetLoading && !onlyStars && assetResults.length === 0" class="as-grid" role="status" aria-busy="true" aria-label="Loading assets">
        <div v-for="n in 8" :key="n" class="as-card">
          <div class="as-thumb skeleton" style="border-radius: 0"></div>
          <div class="as-meta">
            <div class="skeleton skeleton-line w-80"></div>
            <div class="skeleton skeleton-line w-40"></div>
          </div>
        </div>
      </div>
      <div v-else-if="assetFailed&&!onlyStars" class="as-empty" role="status">
        <Search :size="22" aria-hidden="true" />
        <strong>Could not search RedLookup data</strong>
        <span>Reload the data in Settings → RedLookup Data, then try again.</span>
      </div>
      <div v-else-if="shownAssets.length === 0" class="as-empty" role="status">
        <Search :size="22" aria-hidden="true" />
        <strong>No {{ ASSET_KIND_WORDS[assetKind] }} found{{ assetQuery ? ` for “${assetQuery}”` : '' }}</strong>
        <span>{{ onlyStars?'Star assets to keep them here.':'Try a shorter name or a hash. Reload the data in Settings → RedLookup Data if the list stays empty.' }}</span>
      </div>
      <div v-else class="as-grid">
        <div v-for="item in shownAssets" :key="item.id" class="as-card">
          <div class="as-thumb">
            <img
              v-if="thumbUrl(item)"
              :src="thumbUrl(item)!"
              :alt="item.name"
              loading="lazy"
              @error="failedThumbs.add(item.id)"
            />
            <div v-else class="as-thumb-empty">
              <ImageOff :size="20" aria-hidden="true" />
              <span>{{ item.image ? 'Picture not available' : 'No picture' }}</span>
            </div>
            <span class="as-kind-tag">{{ item.kind }}</span>
          </div>
          <div class="as-meta">
            <strong>{{ displayModel(item.name) }}</strong>
            <span class="as-name" :title="item.name">{{ item.name }}</span>
            <span class="as-hash">{{ item.hash_hex }}</span>
          </div>
          <div class="as-actions">
            <button type="button" :aria-label="'Favorite '+item.name" :aria-pressed="starred(item)" @click="star(item)">{{ starred(item)?'★':'☆' }}</button>
            <button type="button" class="acc" :disabled="!anchor&&!replaced.length" @click="addAsset(item)">{{ replaced.length?(pendingReplacement===item.name?'Confirm replacement':'Replace '+replaced.length):'Place here' }}</button>
            <button type="button" :aria-label="`Copy Name · ${item.name}`" @click="copyText(item.name, item.name)">
              <Copy :size="11" aria-hidden="true" /> Copy Name
            </button>
            <button
              type="button"
              class="acc"
              title="Adds the code to the file you are editing, at the cursor"
              :aria-label="`Insert ${item.kind === 'blip' ? 'blip' : 'spawn'} code for ${item.name}`"
              @click="emit('insert-code', buildSpawnSnippet(item))"
            >
              <CornerDownLeft :size="11" aria-hidden="true" /> {{ item.kind === 'blip' ? 'Insert Blip Code' : 'Insert Spawn Code' }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.ra-shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--bg-0);
  color: var(--text-1);
}
.ra-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 8px 14px;
  background: var(--bg-1);
  border-bottom: 1px solid var(--border);
}
.ra-brand { display: flex; align-items: center; gap: 8px; }
.ra-ico { color: var(--accent); }
.ra-title { font-size: 13px; font-weight: 700; }
.ra-tabs { display: flex; gap: 6px; }
.ra-tabs button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 11px;
  border-radius: 7px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-2);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.ra-tabs button.active {
  background: rgba(235, 111, 108, 0.16);
  border-color: rgba(235, 111, 108, 0.45);
  color: var(--accent);
}
/* One visible focus ring for every control in this tab. */
.ra-shell button:focus-visible,
.ra-shell input:focus-visible,
.ra-shell select:focus-visible,
.ra-shell pre:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.ra-shell pre:focus-visible { outline-offset: -2px; }

.ra-assembler {
  flex: 1;
  min-height: 0;
  display: flex;
}
.ra-config {
  width: 360px;
  flex-shrink: 0;
  border-right: 1px solid var(--border);
  background: var(--bg-1);
  padding: 14px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.cfg-sec h3 {
  margin: 0 0 8px;
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--text-3);
}
.cfg-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-bottom: 9px;
}
.cfg-field span { font-size: 11px; color: var(--text-2); }
.cfg-field input, .cfg-field select {
  background: var(--bg-0);
  border: 1px solid var(--border);
  border-radius: 6px;
  color: var(--text-1);
  padding: 6px 8px;
  font-size: 12px;
}
.studio-link-card {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 10px;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  margin-bottom: 7px;
  cursor: pointer;
}
.studio-link-card.on {
  border-color: rgba(235, 111, 108, 0.4);
  background: rgba(235, 111, 108, 0.06);
}
.studio-link-card strong { display: block; font-size: 12px; }
.studio-link-card span { display: block; font-size: 10.5px; color: var(--text-3); }
.card-ico.map { color: #34d399; }
.card-ico.flow { color: #d4a24c; }
.card-ico.nui { color: #60a5fa; }
.chk { margin-left: auto; color: #34d399; }

.cfg-cta { display: flex; flex-direction: column; gap: 7px; margin-top: auto; }
.cta-row { display: flex; gap: 6px; }
.big-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 8px 12px;
  border-radius: 7px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  flex: 1;
}
.big-btn.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--on-acc);
}
.ra-preview {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.prev-tabs {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 6px 10px;
  background: var(--bg-1);
  border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
}
.prev-tabs button {
  padding: 4px 9px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text-2);
  font-family: var(--font-mono);
  font-size: 11px;
  cursor: pointer;
}
.prev-tabs button.active {
  background: var(--bg-2);
  border-color: var(--border-strong);
  color: var(--text-1);
}
.copy-prev-btn {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  border: 1px solid var(--border) !important;
  background: var(--bg-2) !important;
  color: var(--text-1) !important;
}
.copy-prev-btn.accent {
  background: var(--accent) !important;
  border-color: var(--accent) !important;
  color: var(--on-acc) !important;
}
.prev-code {
  flex: 1;
  margin: 0;
  padding: 14px;
  overflow: auto;
  background: #100d0d;
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 1.55;
  color: #e8ddd8;
}

/* Prompt Builder */
.ra-prompts {
  container: prompts / inline-size;
  min-width: 0;
  flex: 1;
  min-height: 0;
  display: flex;
}
.pr-left {
  width: 52%;
  min-width: 0;
  border-right: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  overflow-y: auto;
}
.pr-right {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.pr-stage {
  position: relative;
  height: 220px;
  background: radial-gradient(circle at 30% 25%, #3c261c, #171110 75%);
  border-bottom: 1px solid var(--border);
  padding: 14px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.pr-stage-label { font-size: 12px; color: #e6d7c7; text-transform: uppercase; letter-spacing: 0.06em; }
.rdr2-hud {
  align-self: flex-end;
  background: linear-gradient(90deg, rgba(12, 9, 8, 0.1), rgba(12, 9, 8, 0.88) 25%);
  padding: 12px 18px 12px 28px;
  border-right: 3px solid #d4a24c;
  text-align: right;
}
.rdr2-group-title {
  font-family: 'IM Fell English', Georgia, serif;
  font-size: 19px;
  color: #f6ead6;
  letter-spacing: 0.03em;
  margin-bottom: 8px;
  text-shadow: 0 2px 6px rgba(0, 0, 0, 0.8);
}
.rdr2-prompt-row { display: flex; gap: 16px; justify-content: flex-end; flex-wrap: wrap; }
.rdr2-prompt-item { display: inline-flex; align-items: center; gap: 8px; }
.rdr2-key {
  min-width: 26px;
  height: 26px;
  padding: 0 6px;
  border-radius: 4px;
  background: #f3e8d2;
  color: #16110e;
  font-weight: 800;
  font-size: 12px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 0 0 2px rgba(243, 232, 210, 0.25);
}
.rdr2-key.hold {
  border-radius: 999px;
  box-shadow: 0 0 0 2px #d4a24c;
}
.rdr2-lbl { font-size: 14px; color: #f6ead6; font-weight: 500; text-shadow: 0 1px 4px rgba(0, 0, 0, 0.9); }

.pr-controls { padding: 14px; display: flex; flex-direction: column; gap: 10px; }
.pr-row-top { display: flex; flex-wrap:wrap; gap: 8px; align-items: flex-end; }
.pr-row-top .cfg-field { min-width:min(170px,100%); max-width:100%; }
.pr-row-top .cfg-field :is(select,input) { width:100%; min-width:0 }
.pr-description,.pr-alerts{ flex-basis:100%; font-size:13px; line-height:1.45; margin:0; color:var(--text-2); overflow-wrap:anywhere }
.pr-alerts,.pr-description.pr-alerts{ color:var(--text-1); padding:6px 8px 6px 20px; border-left:3px solid var(--accent); }
.pr-alerts li{margin-left:6px}
.pr-item-row button:disabled,.pr-right button:disabled{opacity:.6;cursor:default}
.pr-switch{display:none}
.pr-right .prev-tabs{flex-wrap:wrap}
@container prompts (max-width: 770px) {
  .pr-left{width:100%; border:0}
  .ra-prompts:not(.view-prompt-lua) .pr-right,.view-prompt-lua .pr-left,.pr-code-title{display:none}
  .pr-switch{display:flex}
}
.pr-list { display: flex; flex-direction: column; gap: 6px; }
.pr-item-row { display: flex; flex-wrap:wrap; gap: 6px; align-items: center; border-bottom:1px solid var(--line);padding:10px 0 }
.pr-item-row label{font-size:12px;color:var(--text-2);display:grid;gap:4px;min-width:0;max-width:100%}
.pr-item-row :is(input,select){max-width:100%}
.pr-item-row input, .pr-item-row select {
  background: var(--bg-1);
  border: 1px solid var(--border);
  border-radius: 6px;
  color: var(--text-1);
  padding: 6px 8px;
  font-size: 11.5px;
}
.pr-lbl-in { width: 150px; }
.pr-del {
  background: transparent;
  border: 1px solid var(--border);
  border-radius: 6px;
  color: var(--text-3);
  padding: 6px;
  cursor: pointer;
}
.pr-del:hover { color: #ff7a7a; border-color: #ff7a7a; }
.pr-code-title { font-size: 11.5px; font-weight: 700; color: var(--text-2); }

/* Visual Asset Browser */
.ra-assets {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.as-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  background: var(--bg-1);
  border-bottom: 1px solid var(--border);
}
.as-pills { display: flex; gap: 6px; }
.as-pills button {
  padding: 5px 11px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-2);
  font-size: 11.5px;
  font-weight: 600;
  cursor: pointer;
}
.as-pills button.active {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--on-acc);
}
.as-search {
  display: flex;
  align-items: center;
  gap: 7px;
  background: var(--bg-0);
  border: 1px solid var(--border);
  border-radius: 7px;
  padding: 5px 10px;
  width: 340px;
  color: var(--text-3);
}
.as-search input {
  flex: 1;
  background: transparent;
  border: none;
  color: var(--text-1);
  font-size: 12px;
}
/* The ring goes on the whole search box, not the bare input inside it. */
.ra-shell .as-search input:focus-visible { outline: none; }
.as-search:focus-within { outline: 2px solid var(--acc); outline-offset: 1px; }
.as-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 40px;
  color: var(--muted);
  text-align: center;
}
.as-empty strong { color: var(--text); font-size: 14px; }
.as-empty span { max-width: 380px; font-size: 12px; line-height: 1.5; }
.as-placement{display:flex;align-items:center;gap:8px;flex-wrap:wrap;padding:8px 14px;color:var(--text2);font-size:12px;max-height:35%;overflow:auto}
.as-placement :is(button,input,select){background:var(--chip);border:1px solid var(--line2);border-radius:5px;color:var(--text);padding:6px;font:inherit;max-width:190px}
.as-placement label{display:flex;align-items:center;gap:6px}
.as-placement input{width:80px}
.as-placement button[aria-pressed=true],.as-actions button[aria-pressed=true]{color:var(--acc);border-color:var(--acc)}
.as-placement button{cursor:pointer}
.as-actions button:disabled{opacity:.6;cursor:default}
.as-grid {
  flex: 1;
  overflow-y: auto;
  padding: 14px;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
  gap: 10px;
  align-content: start;
}
.as-card {
  background: var(--bg-1);
  border: 1px solid var(--border);
  border-radius: 9px;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.as-thumb {
  position: relative;
  height: 112px;
  background: radial-gradient(circle at center, #292020, #141010);
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.as-thumb img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}
.as-thumb-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  color: var(--text-3);
  font-size: 10.5px;
}
.as-kind-tag {
  position: absolute;
  top: 6px;
  right: 6px;
  font-size: 9.5px;
  text-transform: uppercase;
  padding: 2px 6px;
  border-radius: 4px;
  background: rgba(15, 12, 12, 0.8);
  color: var(--gold);
  font-family: var(--font-mono);
}
.as-meta { padding: 8px 10px 4px; }
.as-name {
  display: block;
  font-size: 12px;
  font-family: var(--font-mono);
  overflow-wrap:anywhere;
}
.as-hash { font-size: 10.5px; font-family: var(--font-mono); color: var(--text-3); }
.as-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  padding: 6px 10px 9px;
}
.as-actions button {
  flex: 1 1 auto;
  white-space: nowrap;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 4px 7px;
  border-radius: 5px;
  border: 1px solid var(--border);
  background: var(--bg-2);
  color: var(--text-1);
  font-size: 10.5px;
  cursor: pointer;
}
.as-actions button.acc {
  background: rgba(235, 111, 108, 0.16);
  border-color: rgba(235, 111, 108, 0.4);
  color: var(--accent);
}
</style>
