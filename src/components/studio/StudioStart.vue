<script setup lang="ts">
import { computed, ref } from 'vue'
import { ArrowUpRight, MapPin, Workflow, Code2, Plus } from 'lucide-vue-next'
import { recipes, type Recipe } from '@/core/studio/interaction'
import type { ResourceInfo } from '@/composables/useBackend'
import {
  resourceName,
  resourcePath,
  resourceIsExisting,
  scanCoverage as scan,
  framework,
  startActivity,
  addActivity,
  type ResourcePartId,
} from '@/composables/useResourceProject'
import { mapFeatures } from '@/components/map/mapStudioModel'
import { flowNodes } from '@/components/flow/flowModel'
import RecoverCatalog from './RecoverCatalog.vue'
import './activity.css'
const props = defineProps<{
  resources: ResourceInfo[]
  developer: boolean
  confirmDiscard?: () => Promise<boolean> | boolean
}>()
const emit = defineEmits<{
  navigate: [part: ResourcePartId]
  classic: []
  practice: []
  ask: []
  scan: [r: ResourceInfo]
}>()
const selected = ref<Recipe>('shop')
const owner = computed(() => props.resources.find((r) => r.path === resourcePath.value))
const failure = ref('')
const partial = computed(
  () =>
    scan.value.skipped.length || scan.value.skippedByLimit.length || scan.value.indexLimit || scan.value.failure
)
async function begin(copy: boolean) {
  failure.value = ''
  try {
    if (copy) {
      if (props.confirmDiscard && !(await props.confirmDiscard())) return
      startActivity(resourceName.value + '-practice', selected.value, 'standalone')
    } else addActivity(selected.value)
  } catch (e) {
    failure.value = e instanceof Error ? e.message : String(e)
  }
}
</script>
<template>
  <div class="activity-studio">
    <article>
      <header class="section-heading">
        <div>
          <small class="eyeline"
            >{{ resourceIsExisting ? 'Imported script' : 'Design' }} · {{ framework }}</small
          >
          <h2>{{ resourceName }}</h2>
        </div>
        <button type="button" @click="emit('classic')"><Code2 :size="15" /> Inspect files</button>
      </header>
      <p class="intro">
        {{
          resourcePath
            ? 'Choose what to change. You can review every file before saving.'
            : 'Choose a starting point. You can change the details before saving.'
        }}
      </p>
      <div class="activity-actions">
        <button type="button" @click="emit('navigate', 'map')">
          <MapPin :size="15" />Places · {{ mapFeatures.length }}
        </button>
        <button type="button" @click="emit('navigate', 'logic')">
          <Workflow :size="15" />Logic · {{ flowNodes.length }}
        </button>
        <button type="button" @click="emit('ask')">Ask Scout <ArrowUpRight :size="14" /></button>
      </div>
      <section v-if="resourcePath" class="scan">
        <h3 aria-live="polite">{{ scan.active ? 'Inspecting your script…' : 'What Scout found' }}</h3>
        <p v-if="scan.designIssue" role="alert" class="issue">
          {{ scan.designIssue }} Generated files are protected until you reopen the script.
        </p>
        <p v-if="scan.failure" role="alert" class="issue">{{ scan.failure }}</p>
        <p>
          {{ scan.inspected.length }} of {{ scan.total }} source Lua files inspected ·
          {{
            scan.prompts
              ? scan.prompts +
                (scan.prompts === 1 ? ' prompt registration in code' : ' prompt registrations in code')
              : 'No prompt registrations recognized in scanned files'
          }}.
        </p>
        <p v-if="scan.sqlTotal">{{ scan.sql.length }} of {{ scan.sqlTotal }} source SQL files inspected.</p>
        <p v-if="partial && !scan.active" class="issue">
          Partial scan. Some files may be missing from the editors.
          <span v-if="scan.skippedByLimit.length"
            >The quick scan skipped {{ scan.skippedByLimit.length }}
            {{ scan.skippedByLimit.length === 1 ? 'file' : 'files' }}.</span
          >
          <span v-if="scan.skipped.length"
            >Scout could not read {{ scan.skipped.length }}
            {{ scan.skipped.length === 1 ? 'file' : 'files' }}.</span
          >
          <span v-if="scan.indexLimit"
            >The file index reached its limit. Open a smaller folder to check the rest.</span
          >
        </p>
        <button
          v-if="owner && (partial || scan.designIssue) && !scan.active"
          type="button"
          @click="emit('scan', owner)"
        >
          Scan all indexed files
        </button>
        <p>
          Source fields with fixed values can be edited in place. Expressions stay read only. New generated
          files stay in their own folder.
        </p>
        <button type="button" @click="emit('practice')">Make a practice copy…</button>
        <details :open="developer">
          <summary>Source files and ownership</summary>
          <code v-for="path in scan.inspected" :key="path">{{ path }}</code>
          <code v-for="path in scan.sql" :key="path">{{ path }}</code>
          <code v-if="scan.menu">Menu · {{ scan.menu }}</code>
          <code v-for="path in scan.skipped" :key="path">Unreadable · {{ path }}</code>
          <code v-for="path in scan.skippedByLimit" :key="path">Skipped · {{ path }}</code>
          <button
            v-if="owner && !partial && !scan.active && !scan.designIssue"
            type="button"
            @click="emit('scan', owner)"
          >
            Scan all indexed files
          </button>
        </details>
      </section>
      <RecoverCatalog :confirm-discard="props.confirmDiscard" />
      <h3 class="start-title">Build a connected activity</h3>
      <div class="recipes" role="group" aria-label="Starter activities">
        <button
          v-for="r in recipes"
          :key="r.id"
          type="button"
          :aria-pressed="selected === r.id"
          @click="selected = r.id"
        >
          <strong>{{ r.label }}</strong
          ><span>{{ r.description }}</span>
        </button>
      </div>
      <div class="activity-actions">
        <button type="button" class="primary" @click="begin(false)">
          <Plus :size="14" />Add to this script
        </button>
        <button type="button" @click="begin(true)">Start a new practice script</button>
      </div>
      <p>Practice uses a separate wallet and bag. Saving does not enable the script on your server.</p>
      <p v-if="failure" role="alert" class="issue">{{ failure }}</p>
    </article>
  </div>
</template>
<style scoped>
.scan,
.start-title {
  margin-top: 22px;
}
.recipes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(190px, 100%), 1fr));
  gap: 10px;
  margin: 14px 0;
}
.recipes button {
  align-items: flex-start;
  text-align: left;
  justify-content: flex-start;
  white-space: normal;
  flex-direction: column;
  padding: 15px;
  background: var(--surface);
}
.recipes span {
  color: var(--text2);
  font-weight: 400;
  line-height: 1.45;
}
</style>
