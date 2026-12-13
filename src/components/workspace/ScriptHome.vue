<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  ArrowRight,
  BookOpenText,
  FileCode2,
  FolderOpen,
  Plus,
  PencilLine,
  SearchCheck,
  Map as MapIcon,
  Workflow,
  Database,
  PanelsTopLeft,
  Keyboard,
  Boxes,
} from 'lucide-vue-next'
import Scout from '@/components/scout/Scout.vue'
import { RESOURCE_PARTS, type ResourcePartId } from '@/composables/useResourceProject'
import type { ResourceInfo } from '@/composables/useBackend'
import type { RecentWorkspace } from '@/composables/useWorkspaces'
const props = defineProps<{
  resources: ResourceInfo[]
  selected?: string | null
  workspace?: string | null
  recent: RecentWorkspace[]
  frameworks: string[]
  draft?: string | null
}>()
const emit = defineEmits<{
  create: []
  change: [resource: ResourceInfo]
  fix: [resource: ResourceInfo]
  open: []
  recent: [path: string]
  example: []
  scratch: []
  manifest: []
  lookup: []
  studio: [part: ResourcePartId]
}>()
const selectedPath = ref('')
watch(
  [() => props.selected, () => props.resources],
  () => {
    if (!props.resources.some((r) => r.path === selectedPath.value))
      selectedPath.value = props.selected || props.resources[0]?.path || ''
  },
  { immediate: true }
)
const selected = computed(() => props.resources.find((r) => r.path === selectedPath.value))
const recentFolders = computed(() => props.recent.filter((r) => r.path !== props.workspace).slice(0, 3))
const icons: Partial<Record<ResourcePartId, unknown>> = {
  map: MapIcon,
  logic: Workflow,
  database: Database,
  interface: PanelsTopLeft,
  prompts: Keyboard,
  assets: Boxes,
}
const parts = RESOURCE_PARTS.filter((p) => p.id !== 'overview')
const pending = ref<'change' | 'fix' | null>(null)
function go(action: 'change' | 'fix') {
  if (selected.value) {
    if (action === 'change') emit('change', selected.value)
    else emit('fix', selected.value)
  } else {
    pending.value = action
    emit('open')
  }
}
watch(selected, (value) => {
  if (value && pending.value && props.resources.length === 1) go(pending.value)
  pending.value = null
})
</script>
<template>
  <section class="home" aria-label="Start working">
    <div class="page">
      <header>
        <Scout :size="50" mood="idle" />
        <div>
          <h1>What would you like to do?</h1>
          <p>
            {{
              workspace
                ? frameworks.length
                  ? frameworks.join(' · ')
                  : 'No framework detected in this folder.'
                : 'Try a practice project or open a RedM folder.'
            }}
          </p>
        </div>
      </header>
      <div v-if="draft" class="project">
        <strong>Unsaved · {{ draft }}</strong
        ><button @click="emit('studio', 'overview')">Continue draft <ArrowRight :size="14" /></button>
      </div>
      <div v-if="workspace" class="project">
        <label v-if="resources.length"
          >Current script
          <select v-model="selectedPath" :title="selected?.path">
            <option v-for="r in resources" :key="r.path" :value="r.path">{{ r.name }}</option>
          </select>
        </label>
        <p v-else>No scripts found here.</p>
        <button :title="workspace" @click="emit('open')"><FolderOpen :size="15" /> Switch folder</button>
      </div>
      <div class="tasks">
        <button @click="emit('create')">
          <Plus /><span><strong>Create something</strong>Start a shop, job, or player interaction.</span
          ><ArrowRight />
        </button>
        <button @click="go('change')">
          <PencilLine /><span
            ><strong>Change a script</strong
            >{{
              selected
                ? 'Edit ' + selected.name + ' in Studio.'
                : 'Open a folder to edit places, menus and rules.'
            }}</span
          ><ArrowRight />
        </button>
        <button @click="go('fix')">
          <SearchCheck /><span
            ><strong>Fix a problem</strong
            >{{
              selected
                ? 'Run ' + selected.name + ' and inspect the first error.'
                : 'Choose a script to run in the simulator.'
            }}</span
          ><ArrowRight />
        </button>
      </div>
      <div class="shortcuts">
        <button v-if="!workspace" @click="emit('open')"><FolderOpen :size="15" /> Open folder</button>
        <button @click="emit('example')"><FileCode2 :size="15" /> Practice with Lua</button>
        <button @click="emit('lookup')"><BookOpenText :size="15" /> RedLookup</button>
      </div>
      <section v-if="recentFolders.length" class="recent">
        <h2>Recent projects</h2>
        <button v-for="w in recentFolders" :key="w.path" :title="w.path" @click="emit('recent', w.path)">
          <FolderOpen :size="14" /> <strong>{{ w.name }}</strong> <span>{{ w.path }}</span>
        </button>
      </section>
      <details>
        <summary>Editor shortcuts</summary>
        <div class="shortcuts">
          <button v-for="part in parts" :key="part.id" :title="part.hint" @click="emit('studio', part.id)">
            <component :is="icons[part.id]" :size="14" /> {{ part.label }}
          </button>
          <button @click="emit('scratch')">New scratch file</button>
          <button @click="emit('manifest')">New fxmanifest.lua</button>
        </div>
      </details>
    </div>
  </section>
</template>
<style scoped>
.home {
  height: 100%;
  overflow: auto;
  container-type: inline-size;
  display: flex;
  background: var(--code);
  padding: clamp(16px, 3vw, 44px);
}
.page {
  margin: auto;
  display: grid;
  max-width: 710px;
  width: 100%;
  min-width: 0;
  gap: 16px;
  line-height: 1.45;
  color: var(--text);
}
header,
.project,
label,
.shortcuts,
button {
  display: flex;
  align-items: center;
  gap: 10px;
}
header {
  gap: 16px;
  margin-block-end: 6px;
}
h1,
h2,
p {
  margin: 0;
}
h1 {
  font-size: clamp(21px, 4.7cqw, 30px);
  font-weight: 650;
  letter-spacing: -0.035em;
}
p,
.page {
  font-size: 13px;
}
p,
.recent span {
  color: var(--text2);
}
button {
  border: none;
  border-radius: 7px;
  background: none;
  color: var(--text2);
  cursor: pointer;
  padding: 7px 9px;
  font-size: inherit;
  text-align: left;
  white-space: normal;
}
button:hover {
  background: var(--chip);
  color: var(--text);
}
.project {
  flex-wrap: wrap;
  justify-content: space-between;
  border-top: 1px solid var(--line);
  padding-top: 12px;
}
.project label {
  flex-wrap: wrap;
  max-width: 100%;
}
select {
  max-width: min(240px, 95cqw);
  min-height: 33px;
  color: var(--text);
  background: var(--surface);
  border: 1px solid var(--line2);
  padding: 4px 8px;
  border-radius: 6px;
}
.tasks {
  display: grid;
  gap: 0;
  border-block: 1px solid var(--line);
}
.tasks button {
  padding: 16px 10px;
  gap: 17px;
  border-radius: 0;
  background: transparent;
  transition: background 0.15s;
  overflow-wrap: anywhere;
}
.tasks button + button {
  border-top: 1px solid var(--line);
}
.tasks button:hover {
  background: var(--surface);
}
.tasks strong {
  display: block;
  color: var(--text);
  font-size: 16px;
  margin-bottom: 2px;
  font-weight: 620;
}
.tasks svg {
  flex: none;
  color: var(--acc);
  width: 21px;
}
.tasks svg:last-child {
  margin-left: auto;
  width: 16px;
}
.shortcuts {
  flex-wrap: wrap;
  gap: 6px;
}
.shortcuts button {
  font-size: 12px;
  background: var(--subtle);
}
.shortcuts button:hover {
  background: var(--chip);
}
.recent button {
  width: 100%;
  min-width: 0;
}
.recent span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.recent svg,
.recent strong {
  flex: none;
}
.recent strong {
  max-width: 45%;
  overflow-wrap: anywhere;
}
h2,
summary {
  font-size: 12px;
  font-weight: 600;
  color: var(--text2);
  padding: 5px 0;
}
summary {
  cursor: pointer;
}
@container (max-width:420px) {
  .tasks button {
    gap: 10px;
    padding: 11px 4px;
  }
  .tasks strong {
    font-size: 14px;
  }
  .page {
    gap: 11px;
    font-size: 12px;
  }
  header {
    gap: 10px;
  }
  .tasks svg:last-child {
    display: none;
  }
}
</style>
