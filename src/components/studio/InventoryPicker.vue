<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { backend, friendlyError } from '@/composables/useBackend'
import { scanItems, type InventoryScan, type ItemOption } from '@/core/studio/itemIndex'
import { activeProduct, resourcePath } from '@/composables/useResourceProject'
const props = defineProps<{ root: string; diskRevision?: number }>()
const emit = defineEmits<{ jump: [target: { filePath: string; line: number }] }>()
const scan = ref<InventoryScan>()
const search = ref('')
const busy = ref(false)
const issue = ref('')
const useLabel = ref(true)
let request = 0
watch(
  () => [props.root, props.diskRevision, resourcePath.value],
  () => {
    ++request
    busy.value = false
    scan.value = undefined
    issue.value = ''
  }
)
const hits = computed(() => {
  const query = search.value.trim().toLowerCase()
  return (scan.value?.items ?? []).filter((v) => (v.label + ' ' + v.item).toLowerCase().includes(query))
})
async function refresh() {
  const id = ++request
  const root = props.root
  busy.value = true
  scan.value = undefined
  issue.value = ''
  try {
    const files = await backend.listWorkspaceFiles(root, 20000)
    if (id !== request) return
    const list = await scanItems(files, async (path) => {
      if (id !== request) throw Error()
      return backend.readInventorySource(root, path)
    })
    if (id === request) scan.value = list
  } catch (e) {
    if (id === request) issue.value = friendlyError(e)
  } finally {
    if (id === request) busy.value = false
  }
}
function choose(hit: ItemOption) {
  if (!activeProduct.value) return
  activeProduct.value.item = hit.item
  if (useLabel.value) activeProduct.value.label = hit.label.slice(0, 90)
  search.value = ''
}
</script>
<template>
  <details>
    <summary>Choose from server files</summary>
    <p>
      Find item IDs in items.lua and SQL inserts in the open folder. Check your installed inventory before going
      live.
    </p>
    <button type="button" :disabled="busy" @click="refresh">
      {{ busy ? 'Looking for items…' : scan ? 'Refresh item list' : 'Find items' }}
    </button>
    <p v-if="issue" role="alert">{{ issue }}</p>
    <template v-if="scan">
      <p role="status">
        {{ scan.items.length }} definitions in {{ scan.sources.length }} saved files.
        {{
          scan.partial
            ? 'Partial scan. ' + scan.skipped.length + ' files could not be read or were too large.'
            : ''
        }}
      </p>
      <template v-if="scan.items.length">
        <input v-model="search" type="search" placeholder="Name or ID" aria-label="Search inventory items" />
        <label class="check"><input v-model="useLabel" type="checkbox" />Use the item name on the menu</label>
        <ul aria-label="Inventory definitions">
          <li v-for="(hit, i) in hits.slice(0, 60)" :key="i">
            <button type="button" :aria-pressed="activeProduct?.item === hit.item" @click="choose(hit)">
              {{ hit.label }} · {{ hit.item }}
            </button>
            <button
              type="button"
              :title="hit.path"
              @click="emit('jump', { filePath: hit.path, line: hit.line })"
            >
              {{ hit.path.split(/[\\/]/).slice(-3).join('/') }} · {{ hit.line }}
            </button>
          </li>
        </ul>
        <p v-if="hits.length > 60">Showing the first 60. Type to narrow the list.</p>
        <p v-if="!hits.length">No matches. Enter the item ID manually below.</p>
      </template>
      <p v-else>Enter the item ID below. Dynamic definitions and live database rows are outside this scan.</p>
    </template>
  </details>
</template>
<style scoped>
details {
  margin: 8px 0 16px;
  line-height: 1.5;
}
summary {
  cursor: pointer;
  font-weight: 600;
}
ul {
  list-style: none;
  margin: 8px 0;
  padding: 0;
  max-height: 180px;
  overflow: auto;
}
li {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin: 6px 0;
}
li button {
  overflow-wrap: anywhere;
  white-space: normal;
  text-align: left;
}
li button + button {
  font: 11px var(--mono);
  background: transparent;
}
label {
  margin: 8px 0;
}
</style>
