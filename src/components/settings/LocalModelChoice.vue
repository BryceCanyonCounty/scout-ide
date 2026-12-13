<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import ModelRelease from './ModelRelease.vue'
import { FileSearch, Undo2 } from 'lucide-vue-next'
import {
  agentConfig,
  chooseLocalModel,
  inspectInstalledModel,
  cancelModelOperation,
  modelProgressLabel,
  localModelProgress,
  localModelStarting,
  choosingLocalModel,
  localModelBusy,
  localModelName,
  slmInstall,
  slmStatus,
} from '@/composables/useAgentConfig'
import { friendlyError, isTauriRuntime, type SlmStatus } from '@/composables/useBackend'
import { measuredResults, localExecution, publishedModelName } from '@/core/agent/modelIdentity'

const custom = computed(() => slmStatus.value?.custom)
const snapshot = ref<SlmStatus | null>(null)
const recorded = ref('')
watch(
  () =>
    [
      slmStatus.value?.model_path,
      custom.value,
      slmStatus.value?.model_present,
      slmStatus.value?.running,
      slmInstall.running,
    ].join('|'),
  () => {
    snapshot.value = null
    recorded.value = ''
  }
)
const measured = computed(() =>
  custom.value || slmStatus.value?.running ? slmStatus.value : snapshot.value
)
const results = computed(() => measuredResults(measured.value))
const releaseName = computed(() => publishedModelName(measured.value))
const resultName = computed(() => {
  if (releaseName.value) return releaseName.value
  if (results.value?.label === 'Installed') return 'the previous Scout 1 release'
  if (results.value?.label === 'Base') return 'the base model'
  return results.value?.label
})
const tools = [
  { id: 'focused', name: 'Focused tools' },
  { id: 'all', name: 'All tools' },
] as const
const tally = (s: { passed: number; total: number }) => `${s.passed}/${s.total}`
const note = ref('')
const error = ref('')
const locked = computed(() => localModelBusy.value || slmInstall.running || !!slmStatus.value?.running)
const disabled = computed(() => locked.value || !slmStatus.value?.llama_server_present || !isTauriRuntime())
const fileName = computed(() => slmStatus.value?.model_path?.split(/[\\/]/).pop())
const size = computed(() =>
  measured.value?.model_bytes ? new Intl.NumberFormat().format(measured.value.model_bytes) + ' bytes' : ''
)
async function inspect() {
  note.value = ''
  error.value = ''
  snapshot.value = null
  try {
    const file = await inspectInstalledModel()
    if (!file || custom.value || file.model_path !== slmStatus.value?.model_path || slmStatus.value?.running)
      return
    snapshot.value = file
    recorded.value = new Date().toLocaleTimeString()
    note.value = results.value ? 'Found matching test results.' : 'No recorded test results match these bytes.'
  } catch (err) {
    if (/cancelled/i.test(friendlyError(err))) note.value = 'File check cancelled.'
    else error.value = friendlyError(err)
  }
}
async function cancel() {
  try {
    await cancelModelOperation()
  } catch (err) {
    error.value = friendlyError(err)
  }
}
async function choose(reset = false) {
  error.value = ''
  note.value = ''
  try {
    if (await chooseLocalModel(reset)) {
      note.value = reset
        ? 'Back to the default model.'
        : 'Selected for this session. Start it here or send Scout a message.'
      if (agentConfig.mode !== 'slm')
        note.value = 'Your chats still use the cloud model. Select Local Model above to switch.'
    }
  } catch (err) {
    if (/cancelled/i.test(friendlyError(err)))
      note.value = 'File check cancelled. The previous selection is unchanged.'
    else error.value = friendlyError(err) + ' The previous selection is unchanged.'
  }
}
</script>

<template>
  <div class="local-choice" role="group" aria-label="Local model file">
    <div v-if="slmStatus && (slmStatus.model_present || custom)" class="file">
      <strong>{{ releaseName ?? localModelName }}</strong>
      <span v-if="fileName">{{ fileName }}</span>
      <p v-if="!slmStatus?.model_present" role="alert">
        This file is unavailable. Choose a new file or return to the default.
      </p>
      <p v-else-if="!slmStatus.llama_server_present" role="alert">
        The runtime is missing. Return to the default to install it.
      </p>
      <p v-else>{{ localExecution(slmStatus) }}</p>
      <details v-if="slmStatus.model_path">
        <summary>File details</summary>
        <code>{{ slmStatus.model_path }}</code>
        <span v-if="size">{{ size }}</span>
        <template v-if="!custom && slmStatus.model_present && isTauriRuntime()">
          <div class="actions">
            <button type="button" :disabled="locked" @click="inspect">
              {{ snapshot ? 'Recheck installed file' : 'Check installed file' }}
            </button>
          </div>
          <p v-if="slmStatus.running">Stop the model to check the installed file.</p>
          <p v-else-if="snapshot">File checked at {{ recorded }}. Recheck if the file changes.</p>
          <p v-else>Match this file to recorded tests by reading its checksum locally.</p>
        </template>
        <code v-if="measured?.model_sha256">SHA-256 {{ measured.model_sha256 }}</code>
        <p v-if="results">Matches {{ resultName }}. Review edits and test them on a copy.</p>
        <p v-else-if="custom || snapshot">
          Unknown build. The checksum identifies the file. Its behavior has not been evaluated here.
        </p>
      </details>
      <details v-if="results" :key="results.label" class="results">
        <summary>Recorded test results</summary>
        <p>
          Each task ran twice on sample projects. These scores apply to this file and the tested Scout version.
        </p>
        <table>
          <caption>
            Attempts that passed
          </caption>
          <thead>
            <tr>
              <th scope="col">Setup</th>
              <th scope="col">Lua</th>
              <th scope="col">Plan</th>
              <th scope="col">Build</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="tool in tools" :key="tool.id">
              <th scope="row">{{ tool.name }}</th>
              <td>{{ tally(results[tool.id].code) }}</td>
              <td>{{ tally(results[tool.id].plan) }}</td>
              <td>{{ tally(results[tool.id].build) }}</td>
            </tr>
          </tbody>
        </table>
        <p>
          Lua checks what the code does. Plan checks manifest questions. Build checks proposed file changes.
        </p>
        <p>
          Without tools, {{ tally(results.direct) }} Lua attempts passed. Two additional Lua sets with focused
          tools scored {{ tally(results.field) }} and {{ tally(results.workshop) }}.
        </p>
        <p>No live game was involved. A passing edit can still come with an incorrect explanation.</p>
      </details>
    </div>
    <ModelRelease
      v-if="slmStatus?.release && !custom && isTauriRuntime()"
      :status="slmStatus"
      :measured-release="releaseName"
      :locked="locked"
    />
    <details class="advanced" :open="!!custom">
      <summary>{{ custom ? 'Session model' : 'Try another local model' }}</summary>
      <p>
        Choose a trusted GGUF file for this session. Scout checks it again before starting. Your installed files
        stay in place.
      </p>
      <p v-if="slmStatus?.running">Stop the model before changing files.</p>
      <p v-else-if="!isTauriRuntime()">Open the desktop app to select a file.</p>
      <p v-else-if="!slmStatus?.llama_server_present">Install the local runtime first.</p>
      <div class="actions">
        <button type="button" :disabled="disabled" @click="choose()">
          <FileSearch :size="14" aria-hidden="true" /> Choose GGUF
        </button>
        <button v-if="custom" type="button" :disabled="locked" @click="choose(true)">
          <Undo2 :size="14" aria-hidden="true" /> Use default model
        </button>
      </div>
    </details>
    <p v-if="error" role="alert">{{ error }}</p>
    <div v-if="localModelProgress" class="verification">
      <span>{{ modelProgressLabel }}</span>
      <progress
        v-if="localModelProgress.total && localModelProgress.done < localModelProgress.total"
        :max="localModelProgress.total"
        :value="localModelProgress.done"
        aria-label="Model file verification"
      />
      <button type="button" @click="cancel">
        {{ localModelProgress.launching ? 'Cancel startup' : 'Cancel file check' }}
      </button>
    </div>
    <p v-else-if="choosingLocalModel || (note && !slmStatus?.running && !localModelStarting)" role="status">
      {{ choosingLocalModel ? 'Waiting for the local file…' : note }}
    </p>
  </div>
</template>

<style scoped>
.verification {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 6px;
  align-items: center;
}
.verification button {
  grid-area: 1 / 2 / 3 / 3;
}
.verification progress {
  width: 100%;
  max-width: 100%;
  accent-color: var(--acc);
}
.local-choice,
.file,
.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
}
.local-choice,
.file {
  flex-direction: column;
  flex-wrap: nowrap;
  font-size: 12.5px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}
.file {
  background: var(--subtle);
  border: 1px solid var(--line2);
  padding: 12px;
  border-radius: 9px;
  gap: 2px;
}
details,
.actions {
  margin-top: 6px;
}
summary {
  cursor: pointer;
  font-weight: 600;
  width: fit-content;
}
.results table {
  width: 100%;
  border-collapse: collapse;
  font-variant-numeric: tabular-nums;
  text-align: right;
}
.results th,
.results td {
  border-bottom: 1px solid var(--line2);
  padding: 4px 2px;
}
.results th:first-child,
.results caption {
  text-align: left;
}
.results caption {
  color: var(--muted);
}
.results p,
.advanced p {
  margin: 6px 0;
}
p,
.file span {
  margin: 0;
  color: var(--muted);
}
code {
  font-family: var(--mono);
  display: block;
  user-select: text;
  margin: 6px 0;
}
[role='alert'] {
  color: var(--warn);
}
button {
  align-items: center;
  display: inline-flex;
  gap: 6px;
  font-weight: 600;
  font-size: 12px;
  padding: 7px 12px;
  border-radius: 8px;
  background: var(--subtle);
  color: var(--text);
  border: 1px solid var(--line2);
  cursor: pointer;
}
button:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}
button:hover:enabled {
  border-color: var(--acc);
}
</style>
