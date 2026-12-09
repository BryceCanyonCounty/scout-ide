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
import {
  resourceName,
  author,
  description,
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
  addPromptRow,
  updatePromptControl,
  generatedPromptLua,
  assembledFiles,
} from '@/composables/useResourceProject';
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

async function fetchAssets() {
  assetLoading.value = true;
  try {
    assetResults.value = await backend.searchRedLookup(
      assetQuery.value.trim(),
      assetKind.value,
      undefined,
      60
    );
    assetFailed.value = false;
    failedThumbs.value.clear();
  } catch {
    assetResults.value = [];
    assetFailed.value = true;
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
      'Citizen.InvokeNative(0x283978A15512B2FE, ped, true) -- Required in RedM, or the ped stays invisible',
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
    <div v-else-if="studioMode === 'prompts'" class="ra-prompts">
      <div class="pr-left">
        <div class="pr-stage">
          <div class="pr-stage-label">How it looks in game</div>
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
              <span>Title shown above the prompts</span>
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

          <div class="pr-list">
            <div v-for="(p, idx) in promptItems" :key="p.id" class="pr-item-row">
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
              <select v-model="p.mode" :aria-label="`How to press the key for prompt ${idx + 1}`">
                <option value="hold">Hold</option>
                <option value="tap">Tap</option>
              </select>
              <button
                v-if="promptItems.length > 1"
                type="button"
                class="pr-del"
                title="Remove prompt"
                :aria-label="`Remove prompt ${p.label || idx + 1}`"
                @click="promptItems.splice(idx, 1)"
              >
                <Trash2 :size="13" aria-hidden="true" />
              </button>
            </div>
          </div>
        </div>
      </div>

      <div class="pr-right">
        <div class="prev-tabs">
          <span class="pr-code-title">Code for these prompts</span>
          <div style="margin-left: auto; display: flex; gap: 6px">
            <button type="button" class="copy-prev-btn" @click="copyText(generatedPromptLua, 'the prompt code')">
              <Copy :size="12" aria-hidden="true" /> Copy
            </button>
            <button
              type="button"
              class="copy-prev-btn accent"
              title="Adds this code to the file you are editing, at the cursor"
              @click="emit('insert-code', generatedPromptLua)"
            >
              <CornerDownLeft :size="12" aria-hidden="true" /> Insert in Editor
            </button>
          </div>
        </div>
        <pre class="prev-code" tabindex="0" aria-label="Code for these prompts"><code>{{ generatedPromptLua }}</code></pre>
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

      <div v-if="assetLoading && assetResults.length === 0" class="as-grid" role="status" aria-busy="true" aria-label="Loading assets">
        <div v-for="n in 8" :key="n" class="as-card">
          <div class="as-thumb skeleton" style="border-radius: 0"></div>
          <div class="as-meta">
            <div class="skeleton skeleton-line w-80"></div>
            <div class="skeleton skeleton-line w-40"></div>
          </div>
        </div>
      </div>
      <div v-else-if="assetFailed" class="as-empty" role="status">
        <Search :size="22" aria-hidden="true" />
        <strong>Could not search RedLookup data</strong>
        <span>Reload the data in Settings → RedLookup Data, then try again.</span>
      </div>
      <div v-else-if="assetResults.length === 0" class="as-empty" role="status">
        <Search :size="22" aria-hidden="true" />
        <strong>No {{ ASSET_KIND_WORDS[assetKind] }} found{{ assetQuery ? ` for “${assetQuery}”` : '' }}</strong>
        <span>Try a shorter name or a hash. If nothing ever shows here, reload the data in Settings → RedLookup Data.</span>
      </div>
      <div v-else class="as-grid">
        <div v-for="item in assetResults" :key="item.id" class="as-card">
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
            <strong class="as-name" :title="item.name">{{ item.name }}</strong>
            <span class="as-hash">{{ item.hash_hex }}</span>
          </div>
          <div class="as-actions">
            <button type="button" :aria-label="`Copy the name ${item.name}`" @click="copyText(item.name, item.name)">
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
  font-size: 11.5px;
  font-family: var(--font-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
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
