<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { X, Check, FolderPlus } from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import { backend, friendlyError, type ScaffoldResult } from '@/composables/useBackend';

const props = defineProps<{
  open: boolean;
  workspaceRoot: string | null;
  /** A server folder: new scripts go in its resources/[local] folder. */
  isServer?: boolean;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'created', result: ScaffoldResult): void;
  (e: 'toast', msg: string): void;
}>();

const name = ref('my-frontier-script');

/** The folder the new script will be created in, the same rule the backend uses. */
const targetFolder = computed(() => {
  const root = props.workspaceRoot;
  if (!root) return null;
  const sep = root.includes('\\') ? '\\' : '/';
  const clean = name.value.trim().toLowerCase().replace(/[^a-z0-9_-]/g, '-') || 'my-script';
  const base = root.replace(/[\\/]+$/, '');
  return props.isServer ? [base, 'resources', '[local]', clean].join(sep) : [base, clean].join(sep);
});
const framework = ref('feather');
const template = ref('interactive');
const creating = ref(false);
const errorMsg = ref<string | null>(null);
const dialogEl = ref<HTMLElement | null>(null);
const nameInput = ref<HTMLInputElement | null>(null);
// What had the keyboard before the dialog opened, so it can be handed back on close.
let returnFocusTo: HTMLElement | null = null;

// Feather stays first: it is the default framework.
const frameworks = [
  { id: 'feather', label: 'Feather', desc: 'For servers running Feather. Uses feather-core and feather-menu.' },
  { id: 'vorp', label: 'VORP Core', desc: 'For servers running VORP. Uses vorp_core and vorp_inventory.' },
  { id: 'bcc', label: 'BCC Scripts + VORP', desc: 'For BCC scripts on VORP. Uses bcc-utils and feather-menu.' },
  { id: 'rsg', label: 'RSG-Core', desc: 'For servers running RSG. Uses rsg-core and rsg-inventory.' },
  { id: 'redem', label: 'RedEM:RP (2023)', desc: 'For servers running RedEM:RP. Uses redem_roleplay.' },
  { id: 'jo_libs', label: 'jo_libs', desc: 'One script that works on VORP, RSG, RedEM and QBR servers.' },
  { id: 'standalone', label: 'Standalone', desc: 'No framework needed. Plain Lua and game natives.' },
];

const templates = [
  { id: 'interactive', label: 'Prompt and Map Blip', desc: 'A spot players walk up to and press a key.' },
  { id: 'nui', label: 'Menu or HUD', desc: 'An on-screen interface, with its web files.' },
  { id: 'economy', label: 'Job or Shop', desc: 'Money and items checked by the server, with a database.' },
  { id: 'stream', label: 'Map or Props', desc: 'Custom map pieces and objects.' },
];

async function createResource() {
  if (creating.value) return;
  if (!props.workspaceRoot) {
    errorMsg.value = 'Open your server folder first, so Scout knows where to create the resource.';
    return;
  }
  const cleanName = name.value.trim();
  if (!cleanName) {
    errorMsg.value = 'Give the resource a name first.';
    nameInput.value?.focus();
    return;
  }
  errorMsg.value = null;
  creating.value = true;
  try {
    const res = await backend.scaffoldResource(props.workspaceRoot, cleanName, framework.value, template.value);
    emit('created', res);
    emit('close');
  } catch (err) {
    errorMsg.value = `Could not create ${cleanName}. ${friendlyError(err)}`;
  } finally {
    creating.value = false;
  }
}

watch(
  () => props.open,
  async (isOpen) => {
    if (isOpen) {
      returnFocusTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      errorMsg.value = null;
      await nextTick();
      // Start in the name box with the sample name selected, ready to type over.
      nameInput.value?.focus();
      nameInput.value?.select();
    } else {
      const el = returnFocusTo;
      returnFocusTo = null;
      if (el?.isConnected) el.focus({ preventScroll: true });
    }
  }
);

/** Tab and Shift+Tab stay inside the dialog while it is open. */
function keepTabInside(ev: KeyboardEvent) {
  const stops = Array.from(
    dialogEl.value?.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href]') ?? []
  ).filter((el) => el.tabIndex >= 0 && !el.hasAttribute('disabled'));
  ev.preventDefault();
  if (!stops.length) return;
  const at = stops.indexOf(document.activeElement as HTMLElement);
  const next = ev.shiftKey ? (at <= 0 ? stops.length - 1 : at - 1) : at === stops.length - 1 ? 0 : at + 1;
  stops[next].focus();
}

function onDialogKeydown(ev: KeyboardEvent) {
  if (ev.key === 'Escape') {
    ev.preventDefault();
    ev.stopPropagation();
    emit('close');
  } else if (ev.key === 'Tab') {
    keepTabInside(ev);
  }
}

// Safety net for the rare case where the keyboard is not inside the dialog.
function onWindowKeydown(ev: KeyboardEvent) {
  if (props.open && ev.key === 'Escape') emit('close');
}
onMounted(() => window.addEventListener('keydown', onWindowKeydown));
onBeforeUnmount(() => window.removeEventListener('keydown', onWindowKeydown));
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="modal-backdrop" @mousedown.self="emit('close')">
      <div
        ref="dialogEl"
        class="wizard"
        role="dialog"
        aria-modal="true"
        aria-labelledby="wiz-title"
        aria-describedby="wiz-subtitle"
        tabindex="-1"
        @keydown="onDialogKeydown"
      >
        <header class="wiz-head">
          <div class="wiz-brand">
            <Scout :size="28" mood="idle" />
            <div>
              <h2 id="wiz-title">New RedM resource</h2>
              <span id="wiz-subtitle" class="muted">Scout creates the folder and starter files for you.</span>
            </div>
          </div>
          <button type="button" class="icon-btn" title="Close" aria-label="Close" @click="emit('close')">
            <X :size="16" />
          </button>
        </header>

        <div class="wiz-body">
          <div class="field">
            <label class="field-label" for="wiz-name">Resource name</label>
            <input
              id="wiz-name"
              ref="nameInput"
              v-model="name"
              type="text"
              autocomplete="off"
              spellcheck="false"
              placeholder="For example: valentine-saloon"
            />
          </div>

          <div class="field" role="group" aria-labelledby="wiz-framework-label">
            <span id="wiz-framework-label" class="field-label">Framework</span>
            <div class="choice-grid">
              <button
                v-for="fw in frameworks"
                :key="fw.id"
                type="button"
                class="choice-card"
                :class="{ active: framework === fw.id }"
                :aria-pressed="framework === fw.id"
                @click="framework = fw.id"
              >
                <span class="choice-title">
                  {{ fw.label }}
                  <Check v-if="framework === fw.id" :size="13" class="choice-check" aria-hidden="true" />
                </span>
                <span class="choice-desc">{{ fw.desc }}</span>
              </button>
            </div>
          </div>

          <div class="field" role="group" aria-labelledby="wiz-template-label">
            <span id="wiz-template-label" class="field-label">What to start with</span>
            <div class="choice-grid two">
              <button
                v-for="tpl in templates"
                :key="tpl.id"
                type="button"
                class="choice-card"
                :class="{ active: template === tpl.id }"
                :aria-pressed="template === tpl.id"
                @click="template = tpl.id"
              >
                <span class="choice-title">
                  {{ tpl.label }}
                  <Check v-if="template === tpl.id" :size="13" class="choice-check" aria-hidden="true" />
                </span>
                <span class="choice-desc">{{ tpl.desc }}</span>
              </button>
            </div>
          </div>

          <div v-if="errorMsg" class="err-box" role="alert">{{ errorMsg }}</div>
        </div>

        <footer class="wiz-foot">
          <span class="muted target" :title="targetFolder ?? undefined">
            <template v-if="targetFolder">Will be created in <span class="mono">{{ targetFolder }}</span></template>
            <template v-else>No folder open yet. Open your server folder first.</template>
          </span>
          <div class="foot-btns">
            <button type="button" class="btn-ghost" @click="emit('close')">Cancel</button>
            <button
              type="button"
              class="btn-primary"
              :aria-disabled="creating ? 'true' : undefined"
              :aria-busy="creating"
              @click="createResource"
            >
              <FolderPlus :size="14" aria-hidden="true" />
              {{ creating ? 'Creating…' : 'Create & Open Resource' }}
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
.icon-btn:focus-visible,
.choice-card:focus-visible,
.btn-primary:focus-visible,
.btn-ghost:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}

.wiz-body {
  padding: 16px 18px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.field { display: flex; flex-direction: column; gap: 6px; }
.field-label {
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
}
.field input:focus { border-color: var(--acc); }
.field input:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}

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
.choice-title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-size: 12.5px;
  font-weight: 600;
}
.choice-check { flex-shrink: 0; color: var(--acc); }
.choice-desc { font-size: 11px; color: var(--muted); line-height: 1.35; }
.err-box {
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--err-bg);
  border: 1px solid var(--err-line);
  color: var(--err);
  font-size: 12px;
  line-height: 1.45;
  overflow-wrap: anywhere;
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
.target {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.foot-btns { display: flex; gap: 8px; flex-shrink: 0; }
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
.btn-primary[aria-disabled='true'] {
  opacity: 0.6;
  cursor: progress;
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
