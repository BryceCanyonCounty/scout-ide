<script setup lang="ts">
import { computed, ref } from 'vue';
import { ShieldCheck, AlertTriangle, Plus, X, FileCode2, SlidersHorizontal } from 'lucide-vue-next';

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

/** `key 'value'` on one line, in either quote style, with backslash escapes inside the value. */
function fieldPattern(key: string): RegExp {
  return new RegExp(`(^\\s*${key}\\s+)(['"])((?:\\\\.|(?!\\2)[^\\\\\\r\\n])*)\\2`, 'm');
}

function matchField(key: string): string {
  const raw = props.modelValue.match(fieldPattern(key))?.[3] ?? '';
  return raw.replace(/\\(['"\\])/g, '$1');
}

/** Text as a Lua string that stays valid when it holds quotes or backslashes. */
function luaQuote(val: string): string {
  const clean = val.replace(/[\r\n]+/g, ' ');
  const escaped = clean.replace(/\\/g, '\\\\');
  if (clean.includes("'") && !clean.includes('"')) return `"${escaped}"`;
  return `'${escaped.replace(/'/g, "\\'")}'`;
}

function setField(key: string, val: string) {
  const re = fieldPattern(key);
  const quoted = luaQuote(val);
  if (re.test(props.modelValue)) {
    // A function, so a "$" the user typed is never read as a replacement pattern.
    emit('update:modelValue', props.modelValue.replace(re, (_all, lead: string) => `${lead}${quoted}`));
  } else {
    emit('update:modelValue', `${key} ${quoted}\n${props.modelValue}`);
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
    emit('update:modelValue', props.modelValue.replace(re, () => block));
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
          <div class="vm-kicker"><SlidersHorizontal :size="12" aria-hidden="true" /> Resource settings</div>
          <h2>fxmanifest.lua</h2>
          <p>Changes here update <code>fxmanifest.lua</code> as you make them.</p>
        </div>
        <button type="button" class="btn-code" @click="emit('switch-to-code')">
          <FileCode2 :size="13" aria-hidden="true" /> Edit as Code
        </button>
      </header>

      <!-- Health Banner -->
      <div class="health-banner" :class="{ ok: hasRdr3Warning && hasLua54 }" role="status">
        <ShieldCheck v-if="hasRdr3Warning && hasLua54" :size="16" aria-hidden="true" />
        <AlertTriangle v-else :size="16" aria-hidden="true" />
        <span>
          {{
            hasRdr3Warning && hasLua54
              ? 'This resource is set up correctly for RedM.'
              : 'Turn on both switches below so this resource loads on RedM.'
          }}
        </span>
      </div>

      <!-- Core Runtime Flags -->
      <section class="vm-card">
        <h3>Game</h3>
        <div class="vm-grid2">
          <div class="field" role="group" aria-labelledby="vm-fxversion-label">
            <span id="vm-fxversion-label" class="field-label">fx_version</span>
            <div class="seg">
              <button
                type="button"
                :class="{ active: fxVersion === 'cerulean' }"
                :aria-pressed="fxVersion === 'cerulean'"
                @click="setField('fx_version', 'cerulean')"
              >
                cerulean
              </button>
              <button
                type="button"
                :class="{ active: fxVersion === 'adamant' }"
                :aria-pressed="fxVersion === 'adamant'"
                @click="setField('fx_version', 'adamant')"
              >
                adamant
              </button>
            </div>
          </div>
          <div class="field" role="group" aria-labelledby="vm-game-label">
            <span id="vm-game-label" class="field-label">game</span>
            <div class="seg">
              <button
                type="button"
                :class="{ active: game === 'rdr3' }"
                :aria-pressed="game === 'rdr3'"
                @click="setField('game', 'rdr3')"
              >
                RedM (rdr3)
              </button>
              <button
                type="button"
                :class="{ active: game === 'gta5' }"
                :aria-pressed="game === 'gta5'"
                @click="setField('game', 'gta5')"
              >
                FiveM (gta5)
              </button>
            </div>
          </div>
        </div>

        <div class="toggle-row">
          <div>
            <strong id="vm-warning-label">RedM warning line (<code>rdr3_warning</code>)</strong>
            <div id="vm-warning-help" class="sub">RedM will not load the resource without this line.</div>
          </div>
          <label class="switch">
            <input
              type="checkbox"
              role="switch"
              aria-labelledby="vm-warning-label"
              aria-describedby="vm-warning-help"
              :checked="hasRdr3Warning"
              @change="toggleRdr3Warning"
            />
            <span class="slider"></span>
          </label>
        </div>

        <div class="toggle-row">
          <div>
            <strong id="vm-lua54-label">Lua 5.4 (<code>lua54 'yes'</code>)</strong>
            <div id="vm-lua54-help" class="sub">
              Lets you write model names in backticks, like <code>`a_c_horse_arabian_white`</code>.
            </div>
          </div>
          <label class="switch">
            <input
              type="checkbox"
              role="switch"
              aria-labelledby="vm-lua54-label"
              aria-describedby="vm-lua54-help"
              :checked="hasLua54"
              @change="toggleLua54"
            />
            <span class="slider"></span>
          </label>
        </div>
      </section>

      <!-- Resource Metadata -->
      <section class="vm-card">
        <h3>About</h3>
        <div class="vm-grid3">
          <div class="field">
            <label class="field-label" for="vm-author">Author</label>
            <input id="vm-author" :value="author" class="input" placeholder="Your name or team" @change="setField('author', ($event.target as HTMLInputElement).value)" />
          </div>
          <div class="field">
            <label class="field-label" for="vm-version">Version</label>
            <input id="vm-version" :value="version" class="input" placeholder="1.0.0" @change="setField('version', ($event.target as HTMLInputElement).value)" />
          </div>
          <div class="field">
            <label class="field-label" for="vm-uipage" title="Written to fxmanifest.lua as ui_page">Interface page</label>
            <input id="vm-uipage" :value="uiPage" class="input" placeholder="web/index.html" @change="setField('ui_page', ($event.target as HTMLInputElement).value)" />
          </div>
        </div>
        <div class="field">
          <label class="field-label" for="vm-description">Description</label>
          <input id="vm-description" :value="description" class="input" placeholder="What this resource does" @change="setField('description', ($event.target as HTMLInputElement).value)" />
        </div>
      </section>

      <!-- Visual Dependencies -->
      <section class="vm-card">
        <h3>Dependencies ({{ dependencies.length }})</h3>
        <div class="dep-tags">
          <span v-for="d in dependencies" :key="d" class="dep-pill">
            <span>{{ d }}</span>
            <button type="button" :title="`Remove ${d}`" :aria-label="`Remove ${d}`" @click="removeDependency(d)">
              <X :size="11" aria-hidden="true" />
            </button>
          </span>
          <span v-if="dependencies.length === 0" class="sub">
            None yet. Add the resources that must start before this one.
          </span>
        </div>

        <div class="dep-quick">
          <button
            v-for="cand in COMMON_DEPS.filter((c) => !dependencies.includes(c))"
            :key="cand"
            type="button"
            class="quick-chip"
            :title="`Add ${cand}`"
            :aria-label="`Add ${cand}`"
            @click="addDependency(cand)"
          >
            <Plus :size="10" aria-hidden="true" /> {{ cand }}
          </button>
        </div>

        <div class="dep-add">
          <input
            v-model="newDep"
            class="input"
            aria-label="Name of another resource to add"
            placeholder="Type another resource's name"
            @keydown.enter="addDependency(newDep)"
          />
          <button type="button" class="btn-add" @click="addDependency(newDep)">Add</button>
        </div>
      </section>

      <!-- Script Load Map -->
      <section class="vm-card">
        <h3>Scripts this resource loads</h3>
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
.field-label {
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
}
.input:focus { border-color: var(--acc); }
.input:focus-visible,
.seg button:focus-visible,
.btn-code:focus-visible,
.btn-add:focus-visible,
.quick-chip:focus-visible,
.dep-pill button:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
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
.seg button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 700;
  box-shadow: inset 0 0 0 1px var(--acc-border);
}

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
/* The real checkbox is hidden, so the track shows where the keyboard is. */
.switch input:focus-visible + .slider {
  outline: 2px solid var(--acc);
  outline-offset: 2px;
}

.dep-tags, .dep-quick { display: flex; flex-wrap: wrap; gap: 6px; }
.dep-pill {
  display: inline-flex; align-items: center; gap: 5px;
  padding: 3px 8px; border-radius: 999px;
  background: var(--acc-soft); border: 1px solid var(--acc-border);
  color: var(--acc); font-family: var(--mono); font-size: 11.5px;
}
.dep-pill button { border: none; border-radius: 50%; background: transparent; color: inherit; cursor: pointer; padding: 0; display: inline-flex; }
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
