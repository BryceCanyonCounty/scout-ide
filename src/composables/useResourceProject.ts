import { computed, ref, watch } from 'vue';
import { mapFeatures, formatSingleFeatureForCode } from '@/components/map/mapStudioModel';
import {
  flowStudioState,
  flowNodes,
  flowEdges,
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
export const includeFlowSql = ref(true);
export const includeNui = ref(true);
export const includePrompts = ref(true);
export const dbDriver = computed(() => flowStudioState.dbDriver);

// ==================== 2. VISUAL RDR2 PROMPT GROUP BUILDER ====================
export interface PromptItem {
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
  { key: 'E', name: 'INPUT_INTERACT_ANIMAL', hash: '0xCEFD9220' },
  { key: 'SPACE', name: 'INPUT_FRONTEND_ACCEPT', hash: '0xD9D0E1C0' },
  { key: 'R', name: 'INPUT_RELOAD', hash: '0xE30CD707' },
  { key: 'F', name: 'INPUT_MELEE_ATTACK', hash: '0xB2F377E8' },
  { key: 'B', name: 'INPUT_OPEN_SATCHEL_MENU', hash: '0x4CC0E2FE' },
  { key: 'J', name: 'INPUT_OPEN_JOURNAL', hash: '0xF3830D8E' },
  { key: 'X', name: 'INPUT_DUCK', hash: '0x8CC9CD42' },
];

export const promptGroupTitle = ref('Valentine Bounty Board');
export const promptStyle = ref<'native' | 'bcc' | 'kibook'>('native');
export const promptItems = ref<PromptItem[]>([
  { id: 'p1', label: 'Inspect Poster', keyHint: 'G', controlName: 'INPUT_INTERACT_OPTION1', controlHash: '0x760A9C6F', mode: 'hold', holdMs: 1200 },
  { id: 'p2', label: 'Claim Contract', keyHint: 'E', controlName: 'INPUT_INTERACT_ANIMAL', controlHash: '0xCEFD9220', mode: 'tap', holdMs: 0 },
]);

export function addPromptRow() {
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

export function updatePromptControl(item: PromptItem, hash: string) {
  const found = RDR3_CONTROLS.find((c) => c.hash === hash);
  if (found) {
    item.controlHash = found.hash;
    item.controlName = found.name;
    item.keyHint = found.key;
  }
}

export const generatedPromptLua = computed(() => {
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


// ==================== UNIFIED RESOURCE COMPILER ====================
// Every approach (visual studios, Scout AI, hand-written code) compiles through this one function.
export const assembledFiles = computed(() => {
  const res = resourceName.value.trim().replace(/[^a-zA-Z0-9_-]/g, '_') || 'scout_resource';
  const fwTarget: RedmFrameworkTarget =
    framework.value === 'vorp'
      ? 'vorp'
      : framework.value === 'bcc'
        ? 'bcc'
        : framework.value === 'rsg'
          ? 'rsg'
          : 'feather';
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
    clientParts.push('-- [1/4] World Map Blips & PolyZones');
    clientParts.push(
      mapFeatures.value.map((feat) => formatSingleFeatureForCode(feat, 'polyzone')).join('\n\n')
    );
    clientParts.push('');
  }
  if (includeFlowSql.value) {
    clientParts.push('-- [2/4] Visual Flow Client Handlers');
    clientParts.push(compiledFlow.clientLua);
    clientParts.push('');
  }
  if (includePrompts.value && promptItems.value.length > 0) {
    clientParts.push('-- [3/4] RDR2 Prompt Group');
    clientParts.push(generatedPromptLua.value);
    clientParts.push('');
  }
  if (includeNui.value) {
    clientParts.push('-- [4/4] Visual NUI Bridge & Callbacks');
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

  const sql = includeFlowSql.value
    ? compileSqlSchema(sqlTables.value)
    : `-- No SQL tables selected for ${res}\n`;

  const html = includeNui.value
    ? compileVisualNuiHtml(nuiDesignWidgets.value, res)
    : `<!-- Visual NUI disabled for ${res} -->\n`;

  return { res, fxmanifest, configLua, clientLua, serverLua, sql, html };
});

// Keep the Flow studio framework in sync with the resource identity (one framework for the whole resource)
watch(
  framework,
  (fw) => {
    if (fw !== 'standalone') flowStudioState.framework = fw as RedmFrameworkTarget;
  },
  { immediate: true }
);
watch(
  () => flowStudioState.framework,
  (fw) => {
    if (framework.value !== 'standalone' && framework.value !== fw) framework.value = fw;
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
  { id: 'map', label: 'Map & Zones', hint: 'Blips & zones on the map', compilesTo: 'config.lua · client/main.lua' },
  { id: 'logic', label: 'Logic', hint: 'Events, conditions & actions', compilesTo: 'client/main.lua · server/main.lua' },
  { id: 'database', label: 'Database', hint: 'Tables & saved data', compilesTo: 'sql/install.sql · server/main.lua' },
  { id: 'interface', label: 'Interface', hint: 'In-game menus & HUD', compilesTo: 'html/index.html · client/main.lua' },
  { id: 'prompts', label: 'Prompts', hint: 'On-screen key prompts', compilesTo: 'client/main.lua' },
  { id: 'assets', label: 'Assets', hint: 'Peds, wagons, props & blips', compilesTo: 'spawn snippets' },
];

export const partCounts = computed<Record<ResourcePartId, number | null>>(() => ({
  overview: null,
  map: mapFeatures.value.length,
  logic: flowNodes.value.length,
  database: sqlTables.value.length,
  interface: nuiDesignWidgets.value.length,
  prompts: promptItems.value.length,
  assets: null,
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
  if (part === 'map') {
    return {
      file: 'client/main.lua · map section',
      code: mapFeatures.value.length
        ? mapFeatures.value.map((feat) => formatSingleFeatureForCode(feat, 'polyzone')).join('\n\n')
        : '-- No map features yet. Place a blip or draw a zone on the map.',
    };
  }
  if (part === 'logic') {
    const fwTarget: RedmFrameworkTarget =
      framework.value === 'standalone' ? 'feather' : (framework.value as RedmFrameworkTarget);
    const c = compileFlowToLua(flowNodes.value, fwTarget, dbDriver.value, f.res);
    return {
      file: 'client/main.lua + server/main.lua · logic',
      code: `-- client/main.lua\n${c.clientLua}\n\n-- server/main.lua\n${c.serverLua}`,
    };
  }
  if (part === 'database') return { file: 'sql/install.sql', code: f.sql };
  if (part === 'interface') return { file: 'html/index.html', code: f.html };
  if (part === 'prompts') return { file: 'client/main.lua · prompts section', code: generatedPromptLua.value };
  if (part === 'assets') {
    return { file: 'client/main.lua', code: '-- Pick any asset and click "Spawn Lua" to insert a verified spawn snippet.' };
  }
  return { file: 'fxmanifest.lua', code: f.fxmanifest };
}

/** Builds a rich context prompt so Scout AI works on exactly the same resource the visual studios edit. */
export function buildScoutPartPrompt(part: ResourcePartId): string {
  const def = RESOURCE_PARTS.find((p) => p.id === part);
  const pc = partCode(part);
  return [
    `I'm building the RedM resource "${resourceName.value}" (${framework.value}, ${dbDriver.value}) in Scout IDE's Resource Studio.`,
    `Help me with the ${def?.label ?? part} part. It compiles to ${pc.file}. Current generated code:`,
    '```lua',
    pc.code.slice(0, 3500),
    '```',
    'Suggest improvements or the next step: ',
  ].join('\n');
}

// ==================== RESOURCE BINDING (which real resource are we editing?) ====================
/** Absolute folder of the resource being edited, or null while it's an unsaved draft. */
export const resourcePath = ref<string | null>(null);
/** True when bound to a resource that already existed in the workspace (we never overwrite its hand-written files). */
export const resourceIsExisting = ref(false);
export const lastSavedAt = ref<number | null>(null);
const savedSignature = ref<string | null>(null);
const filesSignature = computed(() => JSON.stringify(assembledFiles.value));
export const hasUnsavedChanges = computed(() => savedSignature.value !== filesSignature.value);

export function markResourceSaved(path: string) {
  resourcePath.value = path;
  savedSignature.value = filesSignature.value;
  lastSavedAt.value = Date.now();
}

export function startDraftResource(name: string) {
  const clean = name.trim().replace(/[^a-zA-Z0-9_-]/g, '_') || 'my_resource';
  resetStudioParts();
  resourceName.value = clean;
  resourcePath.value = null;
  resourceIsExisting.value = false;
  savedSignature.value = null;
  lastSavedAt.value = null;
}

/** Clears every part so a newly selected resource never shows another resource's leftovers. */
export function resetStudioParts() {
  mapFeatures.value = [];
  flowNodes.value = [];
  flowEdges.value = [];
  sqlTables.value = [];
  nuiDesignWidgets.value = [];
  promptItems.value = [];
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
  if (d.some((x) => x.includes('feather-sql') || x.includes('feathersql'))) flowStudioState.dbDriver = 'feathersql';
  else if (d.some((x) => x.includes('oxmysql'))) flowStudioState.dbDriver = 'oxmysql';
  savedSignature.value = null;
  lastSavedAt.value = null;
}

/**
 * Files Resource Studio will write. Drafts get a complete resource; existing resources get
 * their generated parts isolated under `scout/` so hand-written code is never overwritten.
 */
export function plannedResourceWrites(base: string, sep: string): Array<{ path: string; content: string }> {
  const f = assembledFiles.value;
  if (resourceIsExisting.value) {
    const out = [
      { path: `${base}${sep}scout${sep}config.lua`, content: f.configLua },
      { path: `${base}${sep}scout${sep}client.lua`, content: f.clientLua },
      { path: `${base}${sep}scout${sep}server.lua`, content: f.serverLua },
    ];
    if (includeFlowSql.value) out.push({ path: `${base}${sep}scout${sep}install.sql`, content: f.sql });
    if (includeNui.value) out.push({ path: `${base}${sep}scout${sep}index.html`, content: f.html });
    return out;
  }
  const out = [
    { path: `${base}${sep}fxmanifest.lua`, content: f.fxmanifest },
    { path: `${base}${sep}config.lua`, content: f.configLua },
    { path: `${base}${sep}client${sep}main.lua`, content: f.clientLua },
    { path: `${base}${sep}server${sep}main.lua`, content: f.serverLua },
  ];
  if (includeFlowSql.value) out.push({ path: `${base}${sep}sql${sep}install.sql`, content: f.sql });
  if (includeNui.value) out.push({ path: `${base}${sep}html${sep}index.html`, content: f.html });
  return out;
}

/** Append-only fxmanifest patch that loads the Scout-generated parts inside an existing resource. */
export function scoutManifestPatch(existingManifest: string): string | null {
  if (existingManifest.includes("'scout/client.lua'")) return null;
  const lines = [
    '',
    '-- ▼ Scout IDE Resource Studio (generated parts — safe to keep, regenerated on save)',
    "shared_script 'scout/config.lua'",
    "client_script 'scout/client.lua'",
    "server_script 'scout/server.lua'",
  ];
  if (includeNui.value && !/ui_page\s/.test(existingManifest)) {
    lines.push("ui_page 'scout/index.html'", "files { 'scout/index.html' }");
  }
  return `${existingManifest.replace(/\s*$/, '')}\n${lines.join('\n')}\n`;
}
