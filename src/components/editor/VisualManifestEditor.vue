<script setup lang="ts">
import { computed, ref } from 'vue';
import { ShieldCheck, AlertTriangle, Plus, X, FileCode2, Sparkles } from 'lucide-vue-next';

const props = defineProps<{
  modelValue: string;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', next: string): void;
  (e: 'switch-to-code'): void;
}>();

const RDR3_WARNING_LINE =
  "rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'";

const COMMON_DEPS = [
  '/onesync',
  'oxmysql',
  'feather-core',
  'feather-menu',
  'vorp_core',
  'vorp_inventory',
  'bcc-utils',
  'rsg-core',
  'redem_roleplay',
  'jo_libs',
  'ox_lib',
];

const newDep = ref('');

function matchField(key: string): string {
  const re = new RegExp(`^\\s*${key}\\s+['"]([^'"]*)['"]`, 'm');
  return props.modelValue.match(re)?.[1] ?? '';
}

function setField(key: string, val: string) {
  const re = new RegExp(`(^\\s*${key}\\s+)['"][^'"]*['"]`, 'm');
  if (re.test(props.modelValue)) {
    emit('update:modelValue', props.modelValue.replace(re, `$1'${val}'`));
  } else {
    emit('update:modelValue', `${key} '${val}'\n${props.modelValue}`);
  }
}

const fxVersion = computed(() => matchField('fx_version') || 'cerulean');
const game = computed(() => matchField('game') || 'rdr3');
const author = computed(() => matchField('author'));
const description = computed(() => matchField('description'));
const version = computed(() => matchField('version'));
const uiPage = computed(() => matchField('ui_page'));
const hasRdr3Warning = computed(() => /^\s*rdr3_warning\s+['"]/m.test(props.modelValue));
const hasLua54 = computed(() => /^\s*lua54\s+['"]yes['"]/m.test(props.modelValue));

function parseBlockList(blockName: string): string[] {
  const re = new RegExp(`${blockName}\\s*\\{([\\s\\S]*?)\\}`, 'm');
  const m = props.modelValue.match(re);
  if (!m) return [];
  const items: string[] = [];
  const strRe = /['"]([^'"]+)['"]/g;
  let sm: RegExpExecArray | null;
  while ((sm = strRe.exec(m[1])) !== null) {
    items.push(sm[1]);
  }
  return items;
}

const dependencies = computed(() => parseBlockList('dependencies'));
const sharedScripts = computed(() => parseBlockList('shared_scripts'));
const clientScripts = computed(() => parseBlockList('client_scripts'));
const serverScripts = computed(() => parseBlockList('server_scripts'));

function toggleRdr3Warning() {
  if (hasRdr3Warning.value) {
    emit('update:modelValue', props.modelValue.replace(/^\s*rdr3_warning\s+['"][^'"]*['"]\r?\n?/m, ''));
  } else if (/^\s*game\s+['"][^'"]*['"]/m.test(props.modelValue)) {
    emit(
      'update:modelValue',
      props.modelValue.replace(/(^\s*game\s+['"][^'"]*['"][^\n]*\n?)/m, `$1${RDR3_WARNING_LINE}\n`)
    );
  } else {
    emit('update:modelValue', `${RDR3_WARNING_LINE}\n${props.modelValue}`);
  }
}

function toggleLua54() {
  if (hasLua54.value) {
    emit('update:modelValue', props.modelValue.replace(/^\s*lua54\s+['"]yes['"]\r?\n?/m, ''));
  } else {
    emit('update:modelValue', `${props.modelValue.trimEnd()}\n\nlua54 'yes'\n`);
  }
}

function writeDependencies(nextDeps: string[]) {
  const block = nextDeps.length
    ? `dependencies {\n${nextDeps.map((d) => `    '${d}',`).join('\n')}\n}`
    : '';
  const re = /dependencies\s*\{[\s\S]*?\}/m;
  if (re.test(props.modelValue)) {
    emit('update:modelValue', props.modelValue.replace(re, block));
  } else if (block) {
    emit('update:modelValue', `${props.modelValue.trimEnd()}\n\n${block}\n`);
  }
}

function addDependency(dep: string) {
  const clean = dep.trim();
  if (!clean || dependencies.value.includes(clean)) return;
  writeDependencies([...dependencies.value, clean]);
  newDep.value = '';
}

function removeDependency(dep: string) {
  writeDependencies(dependencies.value.filter((d) => d !== dep));
}
</script>

<template>
  <div class="vm-shell">
    <div class="vm-container">
      <header class="vm-head">
        <div>
          <div class="vm-kicker"><Sparkles :size="12" /> Visual RedM Manifest Inspector</div>
          <h2>fxmanifest.lua</h2>
          <p>Changes sync cleanly to your live <code>fxmanifest.lua</code> buffer in real time.</p>
        </div>
        <button class="btn-code" @click="emit('switch-to-code')">
          <FileCode2 :size="13" /> Edit Raw Lua
        </button>
      </header>

      <!-- Health Banner -->
      <div class="health-banner" :class="{ ok: hasRdr3Warning && hasLua54 }">
        <ShieldCheck v-if="hasRdr3Warning && hasLua54" :size="16" />
        <AlertTriangle v-else :size="16" />
        <span>
          {{
            hasRdr3Warning && hasLua54
              ? 'RedM RDR3 manifest is healthy — prerelease warning & Lua 5.4 runtime enabled.'
              : 'Action recommended: enable both rdr3_warning and Lua 5.4 for RedM compatibility & compile-time backtick hashes.'
          }}
        </span>
      </div>

      <!-- Core Runtime Flags -->
      <section class="vm-card">
        <h3>Runtime &amp; Game Target</h3>
        <div class="vm-grid2">
          <div class="field">
            <label>fx_version</label>
            <div class="seg">
              <button :class="{ active: fxVersion === 'cerulean' }" @click="setField('fx_version', 'cerulean')">cerulean</button>
              <button :class="{ active: fxVersion === 'adamant' }" @click="setField('fx_version', 'adamant')">adamant</button>
            </div>
          </div>
          <div class="field">
            <label>game</label>
            <div class="seg">
              <button :class="{ active: game === 'rdr3' }" @click="setField('game', 'rdr3')">rdr3 (RedM)</button>
              <button :class="{ active: game === 'gta5' }" @click="setField('game', 'gta5')">gta5 (FiveM)</button>
            </div>
          </div>
        </div>

        <div class="toggle-row">
          <div>
            <strong>RedM Prerelease Warning (<code>rdr3_warning</code>)</strong>
            <div class="sub">Required by RedM client/server or resource fails to load.</div>
          </div>
          <label class="switch">
            <input type="checkbox" :checked="hasRdr3Warning" @change="toggleRdr3Warning" />
            <span class="slider"></span>
          </label>
        </div>

        <div class="toggle-row">
          <div>
            <strong>Lua 5.4 Runtime (<code>lua54 'yes'</code>)</strong>
            <div class="sub">Enables compile-time backtick hashes (<code>`a_c_horse_arabian_white`</code>) &amp; faster GC.</div>
          </div>
          <label class="switch">
            <input type="checkbox" :checked="hasLua54" @change="toggleLua54" />
            <span class="slider"></span>
          </label>
        </div>
      </section>

      <!-- Resource Metadata -->
      <section class="vm-card">
        <h3>Metadata &amp; NUI</h3>
        <div class="vm-grid3">
          <div class="field">
            <label>Author</label>
            <input :value="author" class="input" placeholder="Your studio / name" @change="setField('author', ($event.target as HTMLInputElement).value)" />
          </div>
          <div class="field">
            <label>Version</label>
            <input :value="version" class="input" placeholder="1.0.0" @change="setField('version', ($event.target as HTMLInputElement).value)" />
          </div>
          <div class="field">
            <label>ui_page (NUI)</label>
            <input :value="uiPage" class="input" placeholder="web/index.html" @change="setField('ui_page', ($event.target as HTMLInputElement).value)" />
          </div>
        </div>
        <div class="field">
          <label>Description</label>
          <input :value="description" class="input" placeholder="Short resource summary" @change="setField('description', ($event.target as HTMLInputElement).value)" />
        </div>
      </section>

      <!-- Visual Dependencies -->
      <section class="vm-card">
        <h3>Dependencies ({{ dependencies.length }})</h3>
        <div class="dep-tags">
          <span v-for="d in dependencies" :key="d" class="dep-pill">
            <span>{{ d }}</span>
            <button @click="removeDependency(d)"><X :size="11" /></button>
          </span>
          <span v-if="dependencies.length === 0" class="sub">No dependencies declared yet.</span>
        </div>

        <div class="dep-quick">
          <button
            v-for="cand in COMMON_DEPS.filter((c) => !dependencies.includes(c))"
            :key="cand"
            class="quick-chip"
            @click="addDependency(cand)"
          >
            <Plus :size="10" /> {{ cand }}
          </button>
        </div>

        <div class="dep-add">
          <input
            v-model="newDep"
            class="input"
            placeholder="Add custom resource dependency…"
            @keydown.enter="addDependency(newDep)"
          />
          <button class="btn-add" @click="addDependency(newDep)">Add</button>
        </div>
      </section>

      <!-- Script Load Map -->
      <section class="vm-card">
        <h3>Script Execution Map</h3>
        <div class="script-cols">
          <div class="script-col">
            <span class="col-tag shared">Shared ({{ sharedScripts.length }})</span>
            <div v-for="s in sharedScripts" :key="s" class="script-item mono">{{ s }}</div>
            <div v-if="!sharedScripts.length" class="sub">None</div>
          </div>
          <div class="script-col">
            <span class="col-tag client">Client ({{ clientScripts.length }})</span>
            <div v-for="s in clientScripts" :key="s" class="script-item mono">{{ s }}</div>
            <div v-if="!clientScripts.length" class="sub">None</div>
          </div>
          <div class="script-col">
            <span class="col-tag server">Server ({{ serverScripts.length }})</span>
            <div v-for="s in serverScripts" :key="s" class="script-item mono">{{ s }}</div>
            <div v-if="!serverScripts.length" class="sub">None</div>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.vm-shell {
  height: 100%;
  overflow-y: auto;
  background: var(--bg);
  padding: 24px 28px 44px;
}
.vm-container {
  max-width: 780px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.vm-head {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 12px;
}
.vm-kicker {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 11px;
  font-weight: 600;
  color: var(--acc);
  margin-bottom: 3px;
}
.vm-head h2 {
  margin: 0 0 3px;
  font-family: var(--mono);
  font-size: 18px;
}
.vm-head p {
  margin: 0;
  font-size: 12.5px;
  color: var(--muted);
}
.btn-code {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 12px;
  border-radius: 8px;
  background: var(--surface);
  border: 1px solid var(--line2);
  color: var(--text);
  font-size: 12px;
  cursor: pointer;
}
.btn-code:hover { border-color: var(--acc-border); }

.health-banner {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  border-radius: 10px;
  font-size: 12.5px;
  background: var(--warn-bg);
  border: 1px solid var(--warn-line);
  color: var(--warn);
}
.health-banner.ok {
  background: var(--ok-bg);
  border-color: var(--ok-line);
  color: var(--ok);
}

.vm-card {
  padding: 16px 18px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.vm-card h3 { margin: 0; font-size: 13.5px; font-weight: 600; }
.vm-grid2 { display: grid; grid-template-columns: repeat(2, 1fr); gap: 12px; }
.vm-grid3 { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }
.field { display: flex; flex-direction: column; gap: 5px; }
.field label {
  font-size: 10.5px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--faint);
}
.input {
  width: 100%;
  padding: 7px 10px;
  border-radius: 7px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--text);
  font-family: var(--mono);
  font-size: 12px;
  outline: none;
}
.input:focus { border-color: var(--acc); }
.seg {
  display: flex;
  gap: 3px;
  padding: 3px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line);
}
.seg button {
  flex: 1;
  padding: 5px 8px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  cursor: pointer;
}
.seg button.active { background: var(--acc-soft); color: var(--acc); font-weight: 600; }

.toggle-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--line);
  font-size: 12.5px;
}
.sub { font-size: 11.5px; color: var(--muted); margin-top: 2px; }

.switch { position: relative; width: 34px; height: 19px; flex-shrink: 0; }
.switch input { opacity: 0; width: 0; height: 0; }
.slider {
  position: absolute; inset: 0; border-radius: 999px;
  background: var(--code); border: 1px solid var(--line2); cursor: pointer;
}
.slider::before {
  content: ''; position: absolute; width: 13px; height: 13px; left: 2px; top: 2px;
  border-radius: 50%; background: var(--muted); transition: transform 150ms, background 150ms;
}
.switch input:checked + .slider { background: var(--acc-soft); border-color: var(--acc); }
.switch input:checked + .slider::before { transform: translateX(15px); background: var(--acc); }

.dep-tags, .dep-quick { display: flex; flex-wrap: wrap; gap: 6px; }
.dep-pill {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 3px 8px; border-radius: 999px;
  background: var(--acc-soft); border: 1px solid var(--acc-border);
  color: var(--acc); font-family: var(--mono); font-size: 11.5px;
}
.dep-pill button { border: none; background: transparent; color: inherit; cursor: pointer; padding: 0; display: inline-flex; }
.quick-chip {
  display: inline-flex; align-items: center; gap: 4px;
  padding: 3px 8px; border-radius: 6px;
  background: var(--subtle); border: 1px dashed var(--line2);
  color: var(--muted); font-family: var(--mono); font-size: 11px; cursor: pointer;
}
.quick-chip:hover { border-color: var(--acc-border); color: var(--text); }
.dep-add { display: flex; gap: 6px; }
.btn-add {
  padding: 6px 14px; border-radius: 7px; border: none;
  background: var(--acc); color: var(--on-acc); font-size: 12px; font-weight: 600; cursor: pointer;
}

.script-cols { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }
.script-col {
  padding: 10px; border-radius: 8px; background: var(--subtle); border: 1px solid var(--line);
  display: flex; flex-direction: column; gap: 5px;
}
.col-tag { font-size: 10.5px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.05em; }
.col-tag.shared { color: var(--warn); }
.col-tag.client { color: var(--info); }
.col-tag.server { color: var(--ok); }
.script-item { font-size: 11.5px; color: var(--text2); padding: 2px 0; }
.mono { font-family: var(--mono); }
</style>
