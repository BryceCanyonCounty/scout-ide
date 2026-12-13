<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { FileWarning } from 'lucide-vue-next'
import { backend } from '@/composables/useBackend'
import { interaction, managedStudioFiles, textFingerprint } from '@/composables/useResourceProject'

const props = defineProps<{
  root: string
  diskRevision?: number
  saving?: boolean
  diskTab: (path: string) => { content: string; savedContent: string } | undefined
}>()
defineEmits<{ open: [path: string] }>()

const files = computed(() => {
  const prefix = props.root.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase() + '/'
  return managedStudioFiles.value.filter(({ path }) => {
    const normalized = path.replace(/\\/g, '/').toLowerCase()
    return normalized.startsWith(prefix) && !normalized.split('/').some((p) => p === '.' || p === '..')
  })
})
const rescan = ref(0)
const reading = ref(false)
const disk = ref<Record<string, string>>({})
function refresh() {
  rescan.value++
}
onMounted(() => window.addEventListener('focus', refresh))
onBeforeUnmount(() => window.removeEventListener('focus', refresh))

watch(
  [files, () => props.diskRevision, () => props.saving, rescan],
  async ([targets, , saving], _, onCleanup) => {
    let cancelled = false
    onCleanup(() => {
      cancelled = true
    })
    if (saving || !targets.length) {
      disk.value = {}
      reading.value = false
      return
    }
    reading.value = true
    const results = await Promise.all(
      targets.map(async ({ path, fingerprint }) => {
        try {
          const text = await backend.readOptional(path)
          if (text === null) return [path, 'Missing file']
          return [path, textFingerprint(text) === fingerprint ? '' : 'Changed on disk']
        } catch {
          return [path, 'Could not read file']
        }
      })
    )
    if (cancelled) return
    disk.value = Object.fromEntries(results)
    reading.value = false
  },
  { immediate: true }
)

// Watch open editors separately. Typing in Code must never trigger a filesystem scan.
const changes = computed(() =>
  files.value.flatMap(({ path, rel }) => {
    const tab = props.diskTab(path)
    const unsaved = tab && tab.content !== tab.savedContent
    const status = [disk.value[path], unsaved && 'Unsaved edits'].filter(Boolean).join(' · ')
    if (!status) return []
    return [{ path, rel, status, canOpen: Boolean(tab) || disk.value[path] === 'Changed on disk' }]
  })
)
defineExpose({ needsReview: computed(() => changes.value.length > 0) })
</script>

<template>
  <details v-if="!saving && changes.length" class="file-notice">
    <summary>
      <FileWarning :size="14" aria-hidden="true" />
      <span role="status"
        >Check {{ changes.length }} {{ changes.length === 1 ? 'file' : 'files' }} before saving.
        {{ interaction ? 'Studio tests the design only.' : 'The design may differ from the code.' }}
      </span>
    </summary>
    <div class="notice-body">
      <p>Review your code before replacing it. Open a Lua file in Code and press F5 to test the script.</p>
      <ul>
        <li v-for="file in changes" :key="file.path">
          <button v-if="file.canOpen" type="button" @click="$emit('open', file.path)">
            Open {{ file.rel }}
          </button>
          <span v-else>{{ file.rel }}</span>
          <span>{{ file.status }}</span>
        </li>
      </ul>
      <button type="button" :disabled="reading" @click="refresh">
        {{ reading ? 'Checking…' : 'Check again' }}
      </button>
    </div>
  </details>
</template>

<style scoped>
.file-notice {
  flex: 0 0 auto;
  max-height: 30%;
  overflow: auto;
  padding: 4px 14px;
  background: var(--warn-bg);
  border-bottom: 1px solid var(--warn-line);
  color: var(--text);
  font-size: 12px;
}
summary {
  cursor: pointer;
  line-height: 1.8;
}
summary svg {
  color: var(--warn);
  vertical-align: middle;
  margin: 0 4px;
}
p,
ul {
  margin: 4px 0;
}
ul {
  padding: 0;
  list-style: none;
}
.notice-body {
  margin: 0 0 4px 16px;
}
li {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  column-gap: 12px;
}
button {
  min-height: 24px;
  background: transparent;
  color: inherit;
  font: inherit;
  padding: 0;
  border: none;
  text-decoration: underline;
  text-underline-offset: 3px;
  cursor: pointer;
}
button:focus-visible,
summary:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: 1px;
}
</style>
