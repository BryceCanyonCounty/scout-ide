<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { appUpdate } from '@/composables/useAppUpdate'
import { isTauriRuntime, type RedLookupStats, type SlmStatus } from '@/composables/useBackend'
import { supportReport } from '@/core/supportReport'

const props = defineProps<{ model?: SlmStatus | null; stats: RedLookupStats | null }>()
const message = ref('')
const report = computed(() =>
  supportReport(appUpdate.currentVersion, appUpdate.status, props.model, props.stats, isTauriRuntime())
)
watch(report, () => { message.value = '' })
async function copy() {
  const shown = report.value
  try {
    await navigator.clipboard.writeText(shown)
    message.value = shown === report.value ? 'Copied. Paste it into your report when ready.' : 'Copied the earlier snapshot.'
  } catch {
    message.value = 'Select the text above and press Ctrl+C to copy it.'
  }
}
</script>

<template>
  <section aria-label="Beta support">
    <h3>Report a problem</h3>
    <p>
      Review these five lines before copying. Nothing is sent automatically.
      In the Scout IDE issue tracker, add the steps you took and what happened.
      Keep code, logs, paths, keys and player details private.
    </p>
    <pre tabindex="0" aria-label="Support report preview">{{ report }}</pre>
    <button type="button" class="btn-ghost" @click="copy">Copy support report</button>
    <span role="status">{{ message }}</span>
  </section>
</template>

<style scoped>
h3 { margin: 0; font-size: 14px; }
p, span { color: var(--text2); line-height: 1.5; }
pre { background: var(--code); padding: 12px; border: 1px solid var(--line); border-radius: 6px; white-space: pre-wrap; }
span { margin-inline-start: 8px; }
</style>
