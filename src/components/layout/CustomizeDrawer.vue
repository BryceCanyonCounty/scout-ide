<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { X, RefreshCw, Sparkles } from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import { ACCENT_SWATCHES, prefs } from '@/composables/usePreferences';
import { backend, type RedLookupStats } from '@/composables/useBackend';

const props = defineProps<{
  open: boolean;
  stats: RedLookupStats | null;
  workspaceRoot: string | null;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'stats-updated', stats: RedLookupStats): void;
  (e: 'toast', msg: string): void;
}>();

function onKeydown(ev: KeyboardEvent) {
  if (props.open && ev.key === 'Escape') {
    emit('close');
  }
}
onMounted(() => window.addEventListener('keydown', onKeydown));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown));

const syncing = ref(false);
const generatingStubs = ref(false);
const customDataDir = ref(props.stats?.source_dir ?? 'C:\\Users\\blood\\Development\\redlookup\\public\\data');

async function resyncDb() {
  syncing.value = true;
  try {
    const next = await backend.syncRedLookupData(customDataDir.value);
    emit('stats-updated', next);
    emit('toast', `Scout synced ${next.total.toLocaleString()} RedLookup entries into local SQLite FTS5!`);
  } catch (err) {
    emit('toast', `Sync failed: ${String(err)}`);
  } finally {
    syncing.value = false;
  }
}

async function generateStubs() {
  if (!props.workspaceRoot) {
    emit('toast', 'Open a RedM workspace first to generate .scout/rdr3_natives.lua');
    return;
  }
  generatingStubs.value = true;
  try {
    const msg = await backend.generateLuaLsDefs(props.workspaceRoot);
    emit('toast', msg);
  } catch (err) {
    emit('toast', `Stub gen failed: ${String(err)}`);
  } finally {
    generatingStubs.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="drawer-backdrop" @mousedown.self="emit('close')">
      <aside class="drawer">
        <div class="drawer-head">
          <div class="brand-mini">
            <Scout :size="28" mood="idle" />
            <div>
              <div class="drawer-title">Customize Scout IDE</div>
              <div class="muted">Scout · Our little red lookout</div>
            </div>
          </div>
          <button class="icon-btn" aria-label="Close customize drawer" title="Close (Esc)" @click="emit('close')">
            <X :size="16" />
          </button>
        </div>

        <div class="drawer-body">
          <section class="group">
            <label class="label">Theme</label>
            <div class="seg">
              <button :class="{ active: prefs.theme === 'dark' }" @click="prefs.theme = 'dark'">Saloon Dark</button>
              <button :class="{ active: prefs.theme === 'light' }" @click="prefs.theme = 'light'">Parchment Light</button>
            </div>
          </section>

          <section class="group">
            <label class="label">Accent</label>
            <div class="swatches">
              <button
                v-for="s in ACCENT_SWATCHES"
                :key="s.id"
                class="swatch"
                :class="{ active: prefs.accent === s.id }"
                :title="s.label"
                @click="prefs.accent = s.id"
              >
                <span class="dot" :style="{ background: s.hex }"></span>
                <span>{{ s.label }}</span>
              </button>
            </div>
          </section>

          <section class="group">
            <label class="label">Scout Mascot</label>
            <div class="seg">
              <button :class="{ active: prefs.scoutVisibility === 'lively' }" @click="prefs.scoutVisibility = 'lively'">Lively</button>
              <button :class="{ active: prefs.scoutVisibility === 'logo' }" @click="prefs.scoutVisibility = 'logo'">Logo only</button>
              <button :class="{ active: prefs.scoutVisibility === 'hidden' }" @click="prefs.scoutVisibility = 'hidden'">Hidden</button>
            </div>
          </section>

          <section class="group">
            <label class="label">Density &amp; Motion</label>
            <div class="seg-row">
              <div class="seg">
                <button :class="{ active: prefs.density === 'comfortable' }" @click="prefs.density = 'comfortable'">Comfortable</button>
                <button :class="{ active: prefs.density === 'compact' }" @click="prefs.density = 'compact'">Compact</button>
              </div>
              <div class="seg">
                <button :class="{ active: prefs.motion === 'playful' }" @click="prefs.motion = 'playful'">Playful</button>
                <button :class="{ active: prefs.motion === 'off' }" @click="prefs.motion = 'off'">Off</button>
              </div>
            </div>
          </section>

          <section class="group">
            <label class="label">RedLookup Code Preferences</label>
            <div class="sub-label">Default Snippet Language</div>
            <div class="seg">
              <button :class="{ active: prefs.snippetLang === 'lua' }" @click="prefs.snippetLang = 'lua'">Lua</button>
              <button :class="{ active: prefs.snippetLang === 'invoke' }" @click="prefs.snippetLang = 'invoke'">InvokeNative</button>
              <button :class="{ active: prefs.snippetLang === 'js' }" @click="prefs.snippetLang = 'js'">JS</button>
              <button :class="{ active: prefs.snippetLang === 'cs' }" @click="prefs.snippetLang = 'cs'">C#</button>
            </div>
            <div class="sub-label">Hash Shown First</div>
            <div class="seg">
              <button :class="{ active: prefs.hashFormat === 'hex' }" @click="prefs.hashFormat = 'hex'">Hex</button>
              <button :class="{ active: prefs.hashFormat === 'signed' }" @click="prefs.hashFormat = 'signed'">Signed</button>
              <button :class="{ active: prefs.hashFormat === 'unsigned' }" @click="prefs.hashFormat = 'unsigned'">Unsigned</button>
            </div>
            <div class="sub-label">Native Casing</div>
            <div class="seg">
              <button :class="{ active: prefs.nativeCase === 'pascal' }" @click="prefs.nativeCase = 'pascal'">CreateObject</button>
              <button :class="{ active: prefs.nativeCase === 'screaming' }" @click="prefs.nativeCase = 'screaming'">CREATE_OBJECT</button>
            </div>
            <div class="sub-label">Auto-Format on Save (Ctrl+S)</div>
            <div class="seg">
              <button :class="{ active: prefs.formatOnSave }" @click="prefs.formatOnSave = true">Enabled</button>
              <button :class="{ active: !prefs.formatOnSave }" @click="prefs.formatOnSave = false">Manual (Shift+Alt+F)</button>
            </div>
          </section>

          <section class="group db-card">
            <label class="label">Local RedLookup SQLite FTS5 Engine</label>
            <div v-if="stats" class="stats-grid">
              <div><span class="mono">{{ stats.total.toLocaleString() }}</span><span class="muted">Total</span></div>
              <div><span class="mono">{{ stats.natives.toLocaleString() }}</span><span class="muted">Natives</span></div>
              <div><span class="mono">{{ stats.objects.toLocaleString() }}</span><span class="muted">Objects</span></div>
              <div><span class="mono">{{ stats.peds.toLocaleString() }}</span><span class="muted">Peds</span></div>
              <div><span class="mono">{{ stats.controls.toLocaleString() }}</span><span class="muted">Controls</span></div>
              <div><span class="mono">{{ stats.blips.toLocaleString() }}</span><span class="muted">Blips</span></div>
            </div>
            <input v-model="customDataDir" class="path-input" placeholder="Path to redlookup/public/data" />
            <div class="db-actions">
              <button class="btn-ghost" :disabled="syncing" @click="resyncDb">
                <RefreshCw :size="13" :class="{ spin: syncing }" />
                {{ syncing ? 'Indexing…' : 'Sync RedLookup Data' }}
              </button>
              <button class="btn-primary" :disabled="generatingStubs" @click="generateStubs">
                <Sparkles :size="13" />
                {{ generatingStubs ? 'Writing…' : 'Generate LuaLS Stubs' }}
              </button>
            </div>
          </section>
        </div>
      </aside>
    </div>
  </Teleport>
</template>

<style scoped>
.drawer-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.52);
  display: flex;
  justify-content: flex-end;
  z-index: 1000;
}
.drawer {
  width: min(400px, 92vw);
  height: 100%;
  background: var(--surface);
  border-left: 1px solid var(--line2);
  display: flex;
  flex-direction: column;
  box-shadow: var(--shadow);
}
.drawer-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 14px 16px;
  border-bottom: 1px solid var(--line);
  background: var(--bar);
}
.brand-mini {
  display: flex;
  align-items: center;
  gap: 10px;
}
.drawer-title {
  font-family: var(--slab);
  font-size: 15px;
  letter-spacing: 0.02em;
}
.muted { color: var(--muted); font-size: 11.5px; }
.mono { font-family: var(--mono); font-weight: 600; font-size: 13px; }
.icon-btn {
  background: transparent;
  border: none;
  color: var(--muted);
  cursor: pointer;
  padding: 5px;
  border-radius: 6px;
}
.icon-btn:hover { background: var(--chip); color: var(--text); }
.drawer-body {
  flex: 1;
  overflow-y: auto;
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 18px;
}
.group { display: flex; flex-direction: column; gap: 8px; }
.label {
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--faint);
}
.sub-label { font-size: 11.5px; color: var(--muted); margin-top: 4px; }
.seg {
  display: flex;
  gap: 4px;
  padding: 3px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.seg button {
  flex: 1;
  border: none;
  background: transparent;
  color: var(--muted);
  padding: 6px 8px;
  border-radius: 6px;
  font-size: 12px;
  cursor: pointer;
}
.seg button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
}
.seg-row { display: flex; flex-direction: column; gap: 6px; }
.swatches {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.swatch {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  border-radius: 999px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--text2);
  font-size: 12px;
  cursor: pointer;
}
.swatch.active {
  border-color: var(--acc);
  background: var(--acc-soft);
  color: var(--text);
}
.dot { width: 10px; height: 10px; border-radius: 50%; }
.db-card {
  padding: 12px;
  border-radius: 10px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.stats-grid {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 8px;
}
.stats-grid > div {
  display: flex;
  flex-direction: column;
  padding: 6px 8px;
  border-radius: 6px;
  background: var(--surface);
  border: 1px solid var(--line);
}
.path-input {
  width: 100%;
  padding: 7px 9px;
  border-radius: 6px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--text);
  font-family: var(--mono);
  font-size: 11px;
}
.db-actions { display: flex; flex-direction: column; gap: 6px; }
.btn-primary, .btn-ghost {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 7px 10px;
  border-radius: 8px;
  font-size: 12px;
  cursor: pointer;
}
.btn-primary {
  background: var(--acc);
  color: var(--on-acc);
  border: none;
  font-weight: 600;
}
.btn-ghost {
  background: var(--chip);
  color: var(--text);
  border: 1px solid var(--line2);
}
.spin { animation: spin 1s linear infinite; }
@keyframes spin { from { transform: rotate(0); } to { transform: rotate(360deg); } }
</style>
