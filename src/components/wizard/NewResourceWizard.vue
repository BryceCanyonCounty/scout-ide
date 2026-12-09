<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { X, Sparkles, FolderPlus } from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import { backend, type ScaffoldResult } from '@/composables/useBackend';

const props = defineProps<{
  open: boolean;
  workspaceRoot: string | null;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'created', result: ScaffoldResult): void;
  (e: 'toast', msg: string): void;
}>();

const name = ref('my-frontier-script');
const framework = ref('feather');
const template = ref('interactive');
const creating = ref(false);
const errorMsg = ref<string | null>(null);

const frameworks = [
  { id: 'feather', label: 'Feather Framework', desc: 'Strict result contracts, feather-core & feather-menu' },
  { id: 'vorp', label: 'VORP Core', desc: 'Modern exports.vorp_core:GetCore() + vorp_inventory' },
  { id: 'bcc', label: 'BCC Scripts + VORP', desc: 'bcc-utils Prompts/RPC + feather-menu + VORP' },
  { id: 'rsg', label: 'RSG-Core', desc: 'QBCore-idiomatic RedM core + rsg-inventory' },
  { id: 'redem', label: 'RedEM:RP (2023)', desc: 'Modern exports["redem_roleplay"]:RedEM()' },
  { id: 'jo_libs', label: 'jo_libs Bridge', desc: 'Write once, run on VORP/RSG/RedEM/QBR' },
  { id: 'standalone', label: 'Standalone RedM', desc: 'Pure Lua 5.4 + RDR3 natives, zero framework lock-in' },
];

const templates = [
  { id: 'interactive', label: 'Interactive Prompt & Blip', desc: '0.00ms adaptive loop + UiPrompt + clean HMR teardown' },
  { id: 'nui', label: 'Live-HMR NUI Menu / HUD', desc: 'Includes web/index.html, CSS, JS + NUI Sandbox ready' },
  { id: 'economy', label: 'Server-Authoritative Job / Shop', desc: 'Validated NetEvents, oxmysql ready, escrow_ignore' },
  { id: 'stream', label: 'Map / Prop Stream Resource', desc: 'stream/ folder + this_is_a_map + DLC_ITYP_REQUEST' },
];

async function createResource() {
  if (!props.workspaceRoot) {
    errorMsg.value = 'Open a RedM server or project folder first so Scout knows where to create the resource.';
    return;
  }
  errorMsg.value = null;
  creating.value = true;
  try {
    const res = await backend.scaffoldResource(props.workspaceRoot, name.value, framework.value, template.value);
    emit('created', res);
    emit('close');
  } catch (err) {
    errorMsg.value = String(err);
  } finally {
    creating.value = false;
  }
}

function onKeydown(ev: KeyboardEvent) {
  if (props.open && ev.key === 'Escape') emit('close');
}
onMounted(() => window.addEventListener('keydown', onKeydown));
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown));
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="modal-backdrop" @mousedown.self="emit('close')">
      <div class="wizard">
        <header class="wiz-head">
          <div class="wiz-brand">
            <Scout :size="28" mood="idle" />
            <div>
              <h2>New RedM Resource</h2>
              <span class="muted">Zero-boilerplate Lua 5.4 + rdr3_warning + HMR-safe teardown</span>
            </div>
          </div>
          <button class="icon-btn" aria-label="Close wizard" @click="emit('close')">
            <X :size="16" />
          </button>
        </header>

        <div class="wiz-body">
          <div class="field">
            <label>Resource Name</label>
            <input v-model="name" placeholder="e.g. bcc-stables or valentine-saloon" />
          </div>

          <div class="field">
            <label>Framework Profile</label>
            <div class="choice-grid">
              <button
                v-for="fw in frameworks"
                :key="fw.id"
                class="choice-card"
                :class="{ active: framework === fw.id }"
                @click="framework = fw.id"
              >
                <span class="choice-title">{{ fw.label }}</span>
                <span class="choice-desc">{{ fw.desc }}</span>
              </button>
            </div>
          </div>

          <div class="field">
            <label>Starter Template</label>
            <div class="choice-grid two">
              <button
                v-for="tpl in templates"
                :key="tpl.id"
                class="choice-card"
                :class="{ active: template === tpl.id }"
                @click="template = tpl.id"
              >
                <span class="choice-title">{{ tpl.label }}</span>
                <span class="choice-desc">{{ tpl.desc }}</span>
              </button>
            </div>
          </div>

          <div v-if="errorMsg" class="err-box">{{ errorMsg }}</div>
        </div>

        <footer class="wiz-foot">
          <span class="muted mono">
            {{ workspaceRoot ? `Target: ${workspaceRoot}` : 'No workspace open yet' }}
          </span>
          <div class="foot-btns">
            <button class="btn-ghost" @click="emit('close')">Cancel</button>
            <button class="btn-primary" :disabled="creating" @click="createResource">
              <FolderPlus :size="14" />
              {{ creating ? 'Scaffolding…' : 'Create & Open Resource' }}
            </button>
          </div>
        </footer>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.62);
  backdrop-filter: blur(4px);
  display: grid;
  place-items: center;
  z-index: 1100;
}
.wizard {
  width: min(740px, 94vw);
  max-height: 86vh;
  background: var(--surface);
  border: 1px solid var(--line2);
  border-radius: 14px;
  box-shadow: var(--shadow);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.wiz-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 14px 18px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
}
.wiz-brand { display: flex; align-items: center; gap: 10px; }
.wiz-brand h2 { margin: 0; font-family: var(--slab); font-size: 16px; }
.muted { color: var(--muted); font-size: 11.5px; }
.mono { font-family: var(--mono); }
.icon-btn { background: transparent; border: none; color: var(--muted); cursor: pointer; padding: 4px; border-radius: 6px; }
.icon-btn:hover { background: var(--chip); color: var(--text); }

.wiz-body {
  padding: 16px 18px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.field { display: flex; flex-direction: column; gap: 6px; }
.field label {
  font-size: 11px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--faint);
}
.field input {
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--code);
  border: 1px solid var(--line2);
  color: var(--text);
  font-family: var(--mono);
  font-size: 13px;
  outline: none;
}
.field input:focus { border-color: var(--acc); }

.choice-grid {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 8px;
}
.choice-grid.two {
  grid-template-columns: repeat(2, 1fr);
}
.choice-card {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 9px 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--text);
  cursor: pointer;
  text-align: left;
}
.choice-card:hover { border-color: var(--acc-border); }
.choice-card.active {
  background: var(--acc-soft);
  border-color: var(--acc);
}
.choice-title { font-size: 12.5px; font-weight: 600; }
.choice-desc { font-size: 11px; color: var(--muted); line-height: 1.35; }
.err-box {
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--err-bg);
  border: 1px solid var(--err-line);
  color: var(--err);
  font-size: 12px;
}
.wiz-foot {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 10px;
  padding: 12px 18px;
  background: var(--bar);
  border-top: 1px solid var(--line);
}
.foot-btns { display: flex; gap: 8px; }
.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  background: var(--acc);
  color: var(--on-acc);
  border: none;
  border-radius: 8px;
  padding: 7px 14px;
  font-weight: 600;
  font-size: 12px;
  cursor: pointer;
}
.btn-ghost {
  background: var(--chip);
  color: var(--text);
  border: 1px solid var(--line2);
  border-radius: 8px;
  padding: 7px 12px;
  font-size: 12px;
  cursor: pointer;
}
</style>
