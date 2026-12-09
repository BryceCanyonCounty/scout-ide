<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import {
  Package,
  MapPin,
  Workflow,
  MonitorPlay,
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
  KeyRound,
} from 'lucide-vue-next';
import { mapFeatures, formatSingleFeatureForCode } from '@/components/map/mapStudioModel';
import {
  flowStudioState,
  flowNodes,
  sqlTables,
  compileFlowToLua,
  compileSqlSchema,
  compileServerDbLua,
  type RedmFrameworkTarget,
} from '@/components/flow/flowModel';
import {
  nuiDesignWidgets,
  compileVisualNuiHtml,
  compileVisualNuiLuaBridge,
} from '@/components/nui/nuiDesignerModel';
import { backend, type RedLookupEntry } from '@/composables/useBackend';

const props = defineProps<{
  workspaceRoot: string | null;
}>();

const emit = defineEmits<{
  (e: 'open-generated-file', payload: { path: string; name: string; content: string; context: string }): void;
  (e: 'insert-code', code: string): void;
  (e: 'simulate-code', payload: { name: string; content: string }): void;
  (e: 'workspace-changed'): void;
  (e: 'toast', msg: string): void;
}>();

type StudioMode = 'assembler' | 'prompts' | 'assets';
const studioMode = ref<StudioMode>('assembler');

// ==================== 1. UNIFIED 1-CLICK RESOURCE ASSEMBLER ====================
const resourceName = ref('scout_frontier_job');
const author = ref('RedLookup Dev');
const description = ref('Assembled end-to-end with Scout IDE (Map + Flow/SQL + Visual NUI)');
const framework = ref<'vorp' | 'feather' | 'bcc' | 'rsg' | 'standalone'>('vorp');
const includeMap = ref(true);
const includeFlowSql = ref(true);
const includeNui = ref(true);
const previewFileKey = ref<'fxmanifest' | 'config' | 'client' | 'server' | 'sql' | 'html'>('fxmanifest');
const exporting = ref(false);

const dbDriver = computed(() => flowStudioState.dbDriver);

const assembledFiles = computed(() => {
  const res = resourceName.value.trim().replace(/[^a-zA-Z0-9_-]/g, '_') || 'scout_resource';
  const fwTarget: RedmFrameworkTarget =
    framework.value === 'feather'
      ? 'feather'
      : framework.value === 'bcc'
        ? 'bcc'
        : framework.value === 'rsg'
          ? 'rsg'
          : 'vorp';
  const compiledFlow = compileFlowToLua(flowNodes.value, fwTarget, dbDriver.value, res);
  const fwDep =
    framework.value === 'vorp'
      ? "    'vorp_core',"
      : framework.value === 'feather'
        ? "    'feather-core',"
        : framework.value === 'bcc'
          ? "    'bcc-utils',"
          : framework.value === 'rsg'
            ? "    'rsg-core',"
            : null;
  const dbDep =
    includeFlowSql.value
      ? dbDriver.value === 'feathersql'
        ? "    'feather-sql',"
        : "    'oxmysql',"
      : null;

  const deps = [dbDep, fwDep].filter(Boolean).join('\n');

  const fxmanifest = [
    "fx_version 'cerulean'",
    "rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'",
    "game 'rdr3'",
    "lua54 'yes'",
    '',
    `author '${author.value}'`,
    `description '${description.value}'`,
    "version '1.0.0'",
    '',
    'shared_scripts {',
    "    'config.lua',",
    '}',
    '',
    'client_scripts {',
    "    'client/main.lua',",
    '}',
    '',
    'server_scripts {',
    ...(includeFlowSql.value && dbDriver.value === 'oxmysql' ? ["    '@oxmysql/lib/MySQL.lua',"] : []),
    "    'server/main.lua',",
    '}',
    ...(includeNui.value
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

  const configLua = [
    'Config = {}',
    `Config.ResourceName = '${res}'`,
    `Config.Framework = '${framework.value}'`,
    `Config.DatabaseDriver = '${dbDriver.value}'`,
    'Config.Debug = false',
    '',
    `-- Map features synced from RDR3 World Map (${mapFeatures.value.length} items)`,
    'Config.Locations = {',
    ...mapFeatures.value.map((f) => {
      if (f.kind === 'blip') {
        return `    { type = 'blip', label = '${f.label.replace(/'/g, "\\'")}', sprite = '${f.sprite}', coords = vector3(${f.x.toFixed(2)}, ${f.y.toFixed(2)}, ${f.z.toFixed(2)}), heading = ${f.heading.toFixed(1)} },`;
      }
      if (f.kind === 'circle') {
        return `    { type = 'circle', name = '${f.name.replace(/'/g, "\\'")}', coords = vector3(${f.x.toFixed(2)}, ${f.y.toFixed(2)}, ${f.z.toFixed(2)}), radius = ${f.radius.toFixed(1)} },`;
      }
      if (f.kind === 'box') {
        return `    { type = 'box', name = '${f.name.replace(/'/g, "\\'")}', coords = vector3(${f.x.toFixed(2)}, ${f.y.toFixed(2)}, ${f.z.toFixed(2)}), length = ${f.length.toFixed(1)}, width = ${f.width.toFixed(1)}, heading = ${f.heading.toFixed(1)} },`;
      }
      const pts = f.points.map((p) => `vector2(${p.x.toFixed(2)}, ${p.y.toFixed(2)})`).join(', ');
      return `    { type = 'polyzone', name = '${f.name.replace(/'/g, "\\'")}', points = { ${pts} }, minZ = ${f.minZ}, maxZ = ${f.maxZ} },`;
    }),
    '}',
    '',
  ].join('\n');

  const clientParts: string[] = [
    `-- ${res} — Client Runtime (Assembled by Scout IDE)`,
    '-- Verified Lua 5.4 · Adaptive 0.00ms Resmon · Full onResourceStop Cleanup',
    '',
  ];
  if (includeMap.value && mapFeatures.value.length > 0) {
    clientParts.push('-- [1/3] World Map Blips & PolyZones');
    clientParts.push(
      mapFeatures.value.map((feat) => formatSingleFeatureForCode(feat, 'polyzone')).join('\n\n')
    );
    clientParts.push('');
  }
  if (includeFlowSql.value) {
    clientParts.push('-- [2/3] Visual Flow Client Handlers');
    clientParts.push(compiledFlow.clientLua);
    clientParts.push('');
  }
  if (includeNui.value) {
    clientParts.push('-- [3/3] Visual NUI Bridge & Callbacks');
    clientParts.push(compileVisualNuiLuaBridge(nuiDesignWidgets.value, res));
  }
  const clientLua = clientParts.join('\n');

  const serverLua = includeFlowSql.value
    ? `${compiledFlow.serverLua}\n\n-- Database Repository Helpers (${dbDriver.value})\n${compileServerDbLua(sqlTables.value, dbDriver.value)}`
    : [
        `-- ${res} — Server Runtime (Assembled by Scout IDE)`,
        framework.value === 'vorp'
          ? 'local Core = exports.vorp_core:GetCore()'
          : framework.value === 'feather'
            ? "local FeatherCore = exports['feather-core'].initiate()"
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

  const sql = includeFlowSql.value
    ? compileSqlSchema(sqlTables.value)
    : `-- No SQL tables selected for ${res}\n`;

  const html = includeNui.value
    ? compileVisualNuiHtml(nuiDesignWidgets.value, res)
    : `<!-- Visual NUI disabled for ${res} -->\n`;

  return { res, fxmanifest, configLua, clientLua, serverLua, sql, html };
});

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
    emit('toast', 'No folder open — opened all 6 assembled files as tabs!');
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

    for (const [path, content] of writes) {
      await backend.createFile(path, content);
    }
    emit('workspace-changed');
    emit('open-generated-file', {
      path: `${base}${sep}fxmanifest.lua`,
      name: 'fxmanifest.lua',
      content: f.fxmanifest,
      context: 'manifest',
    });
    emit('toast', `Exported complete RedM resource '${f.res}' (${writes.length} files) to workspace!`);
  } catch (err) {
    emit('toast', `Export failed: ${String(err)}`);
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
  emit('toast', `Opened assembled '${f.res}' files in editor tabs!`);
}

// ==================== 2. VISUAL RDR2 PROMPT GROUP BUILDER ====================
interface PromptItem {
  id: string;
  label: string;
  keyHint: string;
  controlName: string;
  controlHash: string;
  mode: 'hold' | 'tap';
  holdMs: number;
}

const RDR3_CONTROLS = [
  { key: 'G', name: 'INPUT_INTERACT_OPTION1', hash: '0x760A9C6F' },
  { key: 'E', name: 'INPUT_INTERACT_ANIMAL', hash: '0xCEFD9220' },
  { key: 'SPACE', name: 'INPUT_FRONTEND_ACCEPT', hash: '0xD9D0E1C0' },
  { key: 'R', name: 'INPUT_RELOAD', hash: '0xE30CD707' },
  { key: 'F', name: 'INPUT_MELEE_ATTACK', hash: '0xB2F377E8' },
  { key: 'B', name: 'INPUT_OPEN_SATCHEL_MENU', hash: '0x4CC0E2FE' },
  { key: 'J', name: 'INPUT_OPEN_JOURNAL', hash: '0xF3830D8E' },
  { key: 'X', name: 'INPUT_DUCK', hash: '0x8CC9CD42' },
];

const promptGroupTitle = ref('Valentine Bounty Board');
const promptStyle = ref<'native' | 'bcc' | 'kibook'>('native');
const promptItems = ref<PromptItem[]>([
  { id: 'p1', label: 'Inspect Poster', keyHint: 'G', controlName: 'INPUT_INTERACT_OPTION1', controlHash: '0x760A9C6F', mode: 'hold', holdMs: 1200 },
  { id: 'p2', label: 'Claim Contract', keyHint: 'E', controlName: 'INPUT_INTERACT_ANIMAL', controlHash: '0xCEFD9220', mode: 'tap', holdMs: 0 },
]);

function addPromptRow() {
  const pick = RDR3_CONTROLS[promptItems.value.length % RDR3_CONTROLS.length];
  promptItems.value.push({
    id: `p-${Date.now()}`,
    label: 'New Action',
    keyHint: pick.key,
    controlName: pick.name,
    controlHash: pick.hash,
    mode: 'hold',
    holdMs: 1000,
  });
}

function updatePromptControl(item: PromptItem, hash: string) {
  const found = RDR3_CONTROLS.find((c) => c.hash === hash);
  if (found) {
    item.controlHash = found.hash;
    item.controlName = found.name;
    item.keyHint = found.key;
  }
}

const generatedPromptLua = computed(() => {
  const title = promptGroupTitle.value.replace(/'/g, "\\'");
  if (promptStyle.value === 'bcc') {
    const lines = [
      `-- RDR2 Prompt Group: ${promptGroupTitle.value} (bcc-utils)`,
      "local BccUtils = exports['bcc-utils'].initiate()",
      `local PromptGroup = BccUtils.Prompts:SetupPromptGroup()`,
      '',
    ];
    promptItems.value.forEach((p, i) => {
      lines.push(
        `local prompt_${i + 1} = PromptGroup:RegisterPrompt('${p.label.replace(/'/g, "\\'")}', ${p.controlHash}, 1, 1, true, '${p.mode === 'hold' ? 'hold' : 'click'}', { timedeventhash = 'MEDIUM_TIMED_EVENT' })`
      );
    });
    lines.push(
      '',
      'CreateThread(function()',
      '    while true do',
      '        Wait(0)',
      `        PromptGroup:ShowGroup('${title}')`,
      ...promptItems.value.map(
        (p, i) =>
          `        if prompt_${i + 1}:HasCompleted() then\n            TriggerEvent('scout:prompt:${i + 1}', '${p.label.replace(/'/g, "\\'")}')\n        end`
      ),
      '    end',
      'end)',
      '',
      "AddEventHandler('onResourceStop', function(res)",
      '    if res ~= GetCurrentResourceName() then return end',
      ...promptItems.value.map((_, i) => `    if prompt_${i + 1} then prompt_${i + 1}:DeletePrompt() end`),
      'end)'
    );
    return lines.join('\n');
  }

  if (promptStyle.value === 'kibook') {
    return [
      `-- RDR2 Prompt Group: ${promptGroupTitle.value} (kibook uiprompt)`,
      `local promptGroup = UipromptGroup:new('${title}')`,
      ...promptItems.value.map(
        (p, i) =>
          `local p${i + 1} = Uiprompt:new(${p.controlHash}, '${p.label.replace(/'/g, "\\'")}', promptGroup)\n${
            p.mode === 'hold' ? `p${i + 1}:setHoldMode(true)` : `p${i + 1}:setStandardMode(true)`
          }`
      ),
      '',
      'promptGroup:setOnHoldModeJustCompleted(function(group, prompt)',
      "    print('Prompt completed:', prompt:getText())",
      'end)',
      'UipromptManager:startEventThread()',
    ].join('\n');
  }

  // Native RDR3 UiPrompt Lua 5.4
  const lines = [
    `-- Native RDR3 Prompt Group: ${promptGroupTitle.value}`,
    'local PromptGroupId = GetRandomIntInRange(0, 0xffffff)',
    'local CreatedPrompts = {}',
    '',
    'local function RegisterScoutPrompt(label, controlHash, isHold)',
    '    local p = Citizen.InvokeNative(0x04F97DE45A519419) -- UiPromptRegisterBegin',
    '    Citizen.InvokeNative(0xB5352B7494A08258, p, controlHash) -- UiPromptSetControlAction',
    "    local str = CreateVarString(10, 'LITERAL_STRING', label)",
    '    Citizen.InvokeNative(0x5DD02A8318420DD7, p, str) -- UiPromptSetText',
    '    Citizen.InvokeNative(0x8A0FB4D03A630D21, p, true) -- UiPromptSetEnabled',
    '    Citizen.InvokeNative(0x71215ACCFDE075EE, p, true) -- UiPromptSetVisible',
    '    if isHold then',
    '        Citizen.InvokeNative(0x94073D5CA3F16B7B, p, 1200) -- UiPromptSetHoldMode',
    '    else',
    '        Citizen.InvokeNative(0xCC6656799977741B, p, true) -- UiPromptSetStandardMode',
    '    end',
    '    Citizen.InvokeNative(0x2F11D3A254169EA4, p, PromptGroupId, 0) -- UiPromptSetGroup',
    '    Citizen.InvokeNative(0xF7AA2696A22AD8B9, p) -- UiPromptRegisterEnd',
    '    CreatedPrompts[#CreatedPrompts + 1] = p',
    '    return p',
    'end',
    '',
    'CreateThread(function()',
    ...promptItems.value.map(
      (p, i) => `    local p${i + 1} = RegisterScoutPrompt('${p.label.replace(/'/g, "\\'")}', ${p.controlHash}, ${p.mode === 'hold'})`
    ),
    "    local groupLabel = CreateVarString(10, 'LITERAL_STRING', '" + title + "')",
    '    while true do',
    '        Wait(0)',
    '        Citizen.InvokeNative(0xC65A45D4453C2627, PromptGroupId, groupLabel, 1) -- UiPromptSetActiveGroupThisFrame',
    ...promptItems.value.map(
      (_, i) =>
        `        if Citizen.InvokeNative(0xE0F65F0640EF0617, p${i + 1}) then\n            print('Triggered prompt ${i + 1}')\n        end`
    ),
    '    end',
    'end)',
    '',
    "AddEventHandler('onResourceStop', function(res)",
    '    if res ~= GetCurrentResourceName() then return end',
    '    for _, p in ipairs(CreatedPrompts) do',
    '        Citizen.InvokeNative(0x00EDE88D4D13CF59, p) -- UiPromptDelete',
    '    end',
    'end)',
  ];
  return lines.join('\n');
});

// ==================== 3. VISUAL PED / VEHICLE / OBJECT / BLIP BROWSER ====================
const assetKind = ref<'ped' | 'vehicle' | 'object' | 'blip'>('ped');
const assetQuery = ref('');
const assetResults = ref<RedLookupEntry[]>([]);
const assetLoading = ref(false);

async function fetchAssets() {
  assetLoading.value = true;
  try {
    assetResults.value = await backend.searchRedLookup(
      assetQuery.value.trim(),
      assetKind.value,
      undefined,
      60
    );
  } catch {
    assetResults.value = [];
  } finally {
    assetLoading.value = false;
  }
}

let assetTimer: number | undefined;
watch([assetKind, assetQuery], () => {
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
      'while not HasModelLoaded(model) do Wait(10) end',
      'local coords = GetEntityCoords(PlayerPedId())',
      'local ped = CreatePed(model, coords.x + 1.5, coords.y, coords.z, 0.0, true, false, false, false)',
      'Citizen.InvokeNative(0x283978A15512B2FE, ped, true) -- Mandatory RDR3 visibility fix!',
      'SetModelAsNoLongerNeeded(model)',
    ].join('\n');
  }
  if (item.kind === 'vehicle') {
    return [
      `-- Spawn RedM Vehicle/Wagon: ${item.name} (${item.hash_hex})`,
      `local model = \`${item.name}\``,
      'RequestModel(model)',
      'while not HasModelLoaded(model) do Wait(10) end',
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
    'while not HasModelLoaded(model) do Wait(10) end',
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

async function copyText(txt: string, label: string) {
  try {
    await navigator.clipboard.writeText(txt);
    emit('toast', `Copied ${label}`);
  } catch {
    emit('toast', 'Copy failed');
  }
}
</script>

<template>
  <div class="ra-shell">
    <!-- Top Mode Switcher -->
    <header class="ra-header">
      <div class="ra-brand">
        <Package :size="15" class="ra-ico" />
        <span class="ra-title">No-Code RedM Resource Studio</span>
      </div>
      <div class="ra-tabs">
        <button :class="{ active: studioMode === 'assembler' }" @click="studioMode = 'assembler'">
          <Sparkles :size="12" /> 1-Click Full Resource
        </button>
        <button :class="{ active: studioMode === 'prompts' }" @click="studioMode = 'prompts'">
          <KeyRound :size="12" /> RDR2 Prompt Builder
        </button>
        <button :class="{ active: studioMode === 'assets' }" @click="studioMode = 'assets'">
          <Database :size="12" /> Visual Asset Browser (29,967)
        </button>
      </div>
    </header>

    <!-- MODE 1: UNIFIED 1-CLICK RESOURCE ASSEMBLER -->
    <div v-if="studioMode === 'assembler'" class="ra-assembler">
      <aside class="ra-config">
        <div class="cfg-sec">
          <h3>Resource Identity</h3>
          <label class="cfg-field">
            <span>Resource Folder Name</span>
            <input v-model="resourceName" type="text" placeholder="scout_frontier_job" />
          </label>
          <label class="cfg-field">
            <span>Target Framework</span>
            <select v-model="framework">
              <option value="vorp">VORP Core (exports.vorp_core:GetCore)</option>
              <option value="feather">Feather Framework (feather-core)</option>
              <option value="bcc">BCC Scripts (bcc-utils)</option>
              <option value="rsg">RSG-Core (rsg-core)</option>
              <option value="standalone">Standalone RedM Lua 5.4</option>
            </select>
          </label>
          <label class="cfg-field">
            <span>Author</span>
            <input v-model="author" type="text" />
          </label>
        </div>

        <div class="cfg-sec">
          <h3>Live Studio Inputs Wired Automatically</h3>
          <label class="studio-link-card" :class="{ on: includeMap }">
            <input v-model="includeMap" type="checkbox" />
            <MapPin :size="15" class="card-ico map" />
            <div>
              <strong>RDR3 World Map Studio</strong>
              <span>{{ mapFeatures.length }} PolyZones, Circle/Box Zones &amp; Blips</span>
            </div>
            <CheckCircle2 v-if="includeMap" :size="14" class="chk" />
          </label>

          <label class="studio-link-card" :class="{ on: includeFlowSql }">
            <input v-model="includeFlowSql" type="checkbox" />
            <Workflow :size="15" class="card-ico flow" />
            <div>
              <strong>Visual Flow &amp; SQL Studio</strong>
              <span>{{ flowNodes.length }} nodes · {{ sqlTables.length }} tables ({{ dbDriver }})</span>
            </div>
            <CheckCircle2 v-if="includeFlowSql" :size="14" class="chk" />
          </label>

          <label class="studio-link-card" :class="{ on: includeNui }">
            <input v-model="includeNui" type="checkbox" />
            <MonitorPlay :size="15" class="card-ico nui" />
            <div>
              <strong>Visual NUI Designer</strong>
              <span>{{ nuiDesignWidgets.length }} UI widgets + Lua NUI bridge</span>
            </div>
            <CheckCircle2 v-if="includeNui" :size="14" class="chk" />
          </label>
        </div>

        <div class="cfg-cta">
          <button class="big-btn primary" :disabled="exporting" @click="exportFullResourceToWorkspace">
            <FolderPlus :size="14" />
            <span>{{ workspaceRoot ? '1-Click Export Complete Resource' : '1-Click Assemble into Tabs' }}</span>
          </button>
          <div class="cta-row">
            <button class="big-btn" @click="openAllAsTabs">
              <FileCode2 :size="13" /> Open All Files
            </button>
            <button
              class="big-btn"
              @click="emit('simulate-code', { name: `${assembledFiles.res}/client/main.lua`, content: assembledFiles.clientLua })"
            >
              <Play :size="13" /> Simulate Client
            </button>
          </div>
        </div>
      </aside>

      <section class="ra-preview">
        <div class="prev-tabs">
          <button :class="{ active: previewFileKey === 'fxmanifest' }" @click="previewFileKey = 'fxmanifest'">fxmanifest.lua</button>
          <button :class="{ active: previewFileKey === 'config' }" @click="previewFileKey = 'config'">config.lua</button>
          <button :class="{ active: previewFileKey === 'client' }" @click="previewFileKey = 'client'">client/main.lua</button>
          <button :class="{ active: previewFileKey === 'server' }" @click="previewFileKey = 'server'">server/main.lua</button>
          <button :class="{ active: previewFileKey === 'sql' }" @click="previewFileKey = 'sql'">sql/install.sql</button>
          <button :class="{ active: previewFileKey === 'html' }" @click="previewFileKey = 'html'">html/index.html</button>
          <button class="copy-prev-btn" @click="copyText(activePreviewCode, previewFileKey)">
            <Copy :size="12" /> Copy
          </button>
        </div>
        <pre class="prev-code"><code>{{ activePreviewCode }}</code></pre>
      </section>
    </div>

    <!-- MODE 2: VISUAL RDR2 PROMPT GROUP BUILDER -->
    <div v-else-if="studioMode === 'prompts'" class="ra-prompts">
      <div class="pr-left">
        <div class="pr-stage">
          <div class="pr-stage-label">Authentic RDR2 Bottom-Right HUD Preview</div>
          <div class="rdr2-hud">
            <div class="rdr2-group-title">{{ promptGroupTitle }}</div>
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
              <span>Prompt Group Title</span>
              <input v-model="promptGroupTitle" type="text" />
            </label>
            <label class="cfg-field">
              <span>Code Style</span>
              <select v-model="promptStyle">
                <option value="native">Native RDR3 UiPrompt</option>
                <option value="bcc">bcc-utils Prompts</option>
                <option value="kibook">kibook uiprompt</option>
              </select>
            </label>
            <button class="big-btn primary" style="align-self: flex-end" @click="addPromptRow">
              <Plus :size="13" /> Add Prompt
            </button>
          </div>

          <div class="pr-list">
            <div v-for="(p, idx) in promptItems" :key="p.id" class="pr-item-row">
              <input v-model="p.label" type="text" class="pr-lbl-in" placeholder="Action Label" />
              <select :value="p.controlHash" @change="updatePromptControl(p, ($event.target as HTMLSelectElement).value)">
                <option v-for="c in RDR3_CONTROLS" :key="c.hash" :value="c.hash">
                  [{{ c.key }}] {{ c.name }} ({{ c.hash }})
                </option>
              </select>
              <select v-model="p.mode">
                <option value="hold">Hold</option>
                <option value="tap">Tap</option>
              </select>
              <button v-if="promptItems.length > 1" class="pr-del" @click="promptItems.splice(idx, 1)">
                <Trash2 :size="13" />
              </button>
            </div>
          </div>
        </div>
      </div>

      <div class="pr-right">
        <div class="prev-tabs">
          <span class="pr-code-title">Generated RDR3 Prompt Lua 5.4</span>
          <div style="margin-left: auto; display: flex; gap: 6px">
            <button class="copy-prev-btn" @click="copyText(generatedPromptLua, 'Prompt Lua')">
              <Copy :size="12" /> Copy
            </button>
            <button class="copy-prev-btn accent" @click="emit('insert-code', generatedPromptLua)">
              <CornerDownLeft :size="12" /> Insert in Editor
            </button>
          </div>
        </div>
        <pre class="prev-code"><code>{{ generatedPromptLua }}</code></pre>
      </div>
    </div>

    <!-- MODE 3: VISUAL PED / VEHICLE / OBJECT / BLIP THUMBNAIL BROWSER -->
    <div v-else class="ra-assets">
      <div class="as-bar">
        <div class="as-pills">
          <button :class="{ active: assetKind === 'ped' }" @click="assetKind = 'ped'">Peds &amp; Horses</button>
          <button :class="{ active: assetKind === 'vehicle' }" @click="assetKind = 'vehicle'">Wagons &amp; Boats</button>
          <button :class="{ active: assetKind === 'object' }" @click="assetKind = 'object'">Props &amp; Objects</button>
          <button :class="{ active: assetKind === 'blip' }" @click="assetKind = 'blip'">Map Blips</button>
        </div>
        <div class="as-search">
          <Search :size="13" />
          <input v-model="assetQuery" type="text" placeholder="Search model name or 0x hash (e.g. arabian, wagon, saloon)…" />
        </div>
      </div>

      <div class="as-grid">
        <div v-for="item in assetResults" :key="item.id" class="as-card">
          <div class="as-thumb">
            <img
              v-if="assetImageUrl(item)"
              :src="assetImageUrl(item)!"
              :alt="item.name"
              loading="lazy"
              @error="($event.target as HTMLImageElement).style.display = 'none'"
            />
            <span class="as-kind-tag">{{ item.kind }}</span>
          </div>
          <div class="as-meta">
            <strong class="as-name" :title="item.name">{{ item.name }}</strong>
            <span class="as-hash">{{ item.hash_hex }}</span>
          </div>
          <div class="as-actions">
            <button @click="copyText(item.name, item.name)"><Copy :size="11" /> Name</button>
            <button class="acc" @click="emit('insert-code', buildSpawnSnippet(item))">
              <CornerDownLeft :size="11" /> Spawn Lua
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
  outline: none;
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
  color: #140f0f;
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
  color: #140f0f !important;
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
  flex: 1;
  min-height: 0;
  display: flex;
}
.pr-left {
  width: 52%;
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
.pr-stage-label { font-size: 10.5px; color: rgba(255, 240, 225, 0.55); text-transform: uppercase; letter-spacing: 0.06em; }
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
.pr-row-top { display: flex; gap: 8px; align-items: flex-end; }
.pr-list { display: flex; flex-direction: column; gap: 6px; }
.pr-item-row { display: flex; gap: 6px; align-items: center; }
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
  color: #140f0f;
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
  outline: none;
}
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
  font-size: 11.5px;
  font-family: var(--font-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.as-hash { font-size: 10.5px; font-family: var(--font-mono); color: var(--text-3); }
.as-actions {
  display: flex;
  gap: 5px;
  padding: 6px 10px 9px;
}
.as-actions button {
  flex: 1;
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
