<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import { installLocalModel, slmInstall } from '@/composables/useAgentConfig'
import type { SlmStatus } from '@/composables/useBackend'
import pinned from '../../../src-tauri/local-model.json'

const props = defineProps<{
  status: SlmStatus
  measuredRelease?: string
  locked: boolean
}>()

const active = computed(() => props.status.release?.studio_active)
const cached = computed(() => props.status.release?.studio_cached)
const downloadSize = (pinned.model.size / 1e9).toFixed(1)
const outcome = shallowRef('')

async function switchVersion(previous: boolean) {
  if (props.locked) return
  outcome.value = ''
  const ok = await installLocalModel(previous ? 'previous' : 'studio_v5')
  if (!ok) {
    if (!slmInstall.error) outcome.value = 'Cancelled. Your original model is still available.'
    return
  }
  outcome.value = previous
    ? 'Previous file restored. Studio v5 is still on this PC.'
    : 'Studio v5 selected. Scout checks the file again before starting.'
}
</script>

<template>
  <div v-if="status.release?.issue" role="alert">{{ status.release.issue }}</div>
  <div
    v-else-if="active || (status.model_present && !measuredRelease)"
    class="versions"
    role="group"
    aria-label="Installed model version"
  >
    <strong>{{ pinned.release }} {{ active ? 'selected' : 'available' }}</strong>
    <template v-if="active">
      <p v-if="!status.model_present" role="alert">The Studio v5 file is missing. Reinstall it or select another file.</p>
      <p v-else>Scout verifies this version at startup. File details lets you compare it with the recorded tests.</p>
      <button v-if="status.release?.can_revert" type="button" :disabled="locked" @click="switchVersion(true)">
        Restore previous model
      </button>
    </template>
    <template v-else>
      <p>
        <template v-if="cached">Use the saved copy after checking its checksum.</template>
        <template v-else>Download {{ downloadSize }} GB from Hugging Face. Allow 4 GB of free disk space.</template>
        Your current file stays in place. Restore it here at any time.
      </p>
      <button type="button" :disabled="locked" @click="switchVersion(false)">
        {{ cached ? 'Use saved Studio v5' : 'Download and use Studio v5' }}
      </button>
    </template>
    <p v-if="status.running && (!active || status.release?.can_revert)">Stop the model before switching versions.</p>
    <p v-if="outcome" role="status">{{ outcome }}</p>
  </div>
</template>

<style scoped>
.versions { display: grid; justify-items: start; gap: 7px; padding-block: 8px; }
.versions p { margin: 0; color: var(--text-secondary, inherit); line-height: 1.5; }
.versions button {
  border: 1px solid currentColor;
  border-radius: 5px;
  color: inherit;
  background: transparent;
  padding: 6px 10px;
  cursor: pointer;
  font: inherit;
}
.versions button:hover:enabled { background: color-mix(in srgb, currentColor 10%, transparent); }
.versions button:disabled { opacity: 0.6; cursor: default; }
</style>
