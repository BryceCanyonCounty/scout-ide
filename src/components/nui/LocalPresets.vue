<script setup lang="ts">
import { computed, ref, watch } from 'vue'
const props = defineProps<{
  kind: 'components' | 'messages'
  scope: string
  value: string
  disabled?: boolean
}>()
const emit = defineEmits<{ use: [raw: string] }>()
type Row = { name: string; value: string }
const key = computed(() => 'scout-menu:v1:' + props.kind + ':' + props.scope)
const name = ref('')
const warning = ref('')
const rows = ref<Row[]>([])
const remove = ref('')
watch(
  key,
  (k) => {
    warning.value = ''
    name.value = ''
    remove.value = ''
    try {
      const data = JSON.parse(localStorage.getItem(k) ?? '[]')
      rows.value = Array.isArray(data)
        ? data.filter((r) => typeof r?.name === 'string' && typeof r?.value === 'string')
        : []
    } catch {
      rows.value = []
      warning.value = 'Saved examples are unavailable.'
    }
  },
  { immediate: true }
)
function store(next: Row[]) {
  try {
    localStorage.setItem(key.value, JSON.stringify(next))
    rows.value = next
    warning.value = remove.value = name.value = ''
  } catch {
    warning.value = 'Your local storage is full or unavailable.'
  }
}
function save() {
  if (!name.value.trim() || props.disabled) return
  if (rows.value.some((r) => r.name === name.value.trim())) {
    warning.value = 'Choose a new name.'
    return
  }
  try {
    const data = JSON.parse(props.value)
    if (!data || typeof data !== 'object' || props.value.length > 50000) throw Error()
    store([...rows.value, { name: name.value.trim(), value: props.value }])
  } catch {
    warning.value = 'Use valid JSON smaller than 50,000 characters.'
  }
}
</script>
<template>
  <details class="presets">
    <summary>{{ kind === 'components' ? 'Reusable elements' : 'Saved messages' }} · {{ rows.length }}</summary>
    <p>
      {{
        kind === 'components'
          ? 'Reuse selected elements in your other menus.'
          : 'Save a sample for this script to send again.'
      }}
      Stored on this device. Leave out private data.
    </p>
    <input
      v-model="name"
      type="text"
      maxlength="54"
      :aria-label="kind === 'components' ? 'Component name' : 'Message name'"
      placeholder="Name"
      @keydown.enter.prevent="save"
    />
    <button type="button" :disabled="!name.trim() || disabled" @click="save">
      {{ kind === 'components' ? 'Save selection' : 'Save message' }}
    </button>
    <p v-if="warning" role="alert">{{ warning }}</p>
    <div v-for="r in rows" :key="r.name" class="row">
      <button type="button" @click="emit('use', r.value)">
        {{ kind === 'components' ? 'Insert' : 'Send' }} {{ r.name }}
      </button>
      <button v-if="remove !== r.name" type="button" :aria-label="'Remove ' + r.name" @click="remove = r.name">
        ×
      </button>
      <template v-else>
        <button type="button" @click="store(rows.filter((v) => v !== r))">Remove</button>
        <button type="button" @click="remove = ''">Keep</button>
      </template>
    </div>
  </details>
</template>
<style scoped>
.presets {
  font-size: 12px;
  line-height: 1.5;
  padding: 10px 0;
}
summary {
  cursor: pointer;
  font-weight: 600;
}
.row {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-wrap: wrap;
}
input,
button {
  margin: 4px 0;
  border: 1px solid var(--border);
  background: var(--bg-0);
  border-radius: 4px;
  color: var(--text-1);
  padding: 5px;
  font: inherit;
}
input {
  width: 100%;
  min-width: 0;
}
button {
  cursor: pointer;
  overflow-wrap: anywhere;
  white-space: normal;
  text-align: left;
}
button:disabled {
  opacity: 0.55;
}
</style>
