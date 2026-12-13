<script setup lang="ts">
import { computed, ref } from 'vue'
import { flowNodes } from '@/components/flow/flowModel'
import { includeFlowSql } from '@/composables/useResourceProject'
import type { NuiWidget } from './nuiDesignerModel'

const props = defineProps<{ widget: NuiWidget; widgets: NuiWidget[]; resource: string }>()
const emit = defineEmits<{ patch: [value: Partial<NuiWidget>] }>()
const actions = computed(() => {
  const available = new Map<string, string>([['close', 'Close the menu']])
  for (const w of props.widgets) {
    const name = w.callbackName?.trim()
    if (w.type === 'button' && name && !available.has(name)) available.set(name, name + ' · button')
  }
  for (const node of flowNodes.value) {
    const name = String(node.config.callbackName ?? '').trim()
    if (node.kind === 'trigger_nui' && name) available.set(name, name + ' · Logic')
  }
  return [...available].map(([id, label]) => ({ id, label }))
})
const linked = computed(() =>
  flowNodes.value.some((n) => n.kind === 'trigger_nui' && n.config.callbackName === props.widget.callbackName)
)
const supplied = computed(() =>
  props.widgets.filter((w) => w.type === 'input' && w.dataBindKey).map((w) => w.dataBindKey)
)
const fields = computed(() => {
  try {
    const values = JSON.parse(props.widget.callbackPayload || '{}')
    if (!values || typeof values !== 'object' || Array.isArray(values)) return undefined
    return Object.entries(values)
  } catch {
    return undefined
  }
})
const key = ref('')
const kind = ref('text')
const fieldError = ref('')
function add() {
  const name = key.value.trim()
  if (!/^[a-zA-Z][a-zA-Z0-9_]*$/.test(name) || ['constructor', 'prototype'].includes(name)) {
    fieldError.value = 'Start with a letter and use letters, digits or underscores.'
    return
  }
  if (supplied.value.includes(name) || fields.value?.some(([k]) => name === k)) {
    fieldError.value = 'This field is already sent.'
    return
  }
  change(name, kind.value === 'number' ? 0 : kind.value === 'boolean' ? false : '')
  key.value = ''
}
function change(name: string, value?: unknown) {
  if (!fields.value) return
  const next = Object.fromEntries(fields.value)
  if (value === undefined) delete next[name]
  else next[name] = value
  fieldError.value = ''
  emit('patch', { callbackPayload: JSON.stringify(next) })
}
function number(name: string, input: HTMLInputElement) {
  if (!Number.isFinite(input.valueAsNumber)) {
    fieldError.value = 'Enter a number.'
    return
  }
  change(name, input.valueAsNumber)
}
</script>
<template>
  <label
    >Button action
    <select
      :value="widget.callbackName"
      @change="emit('patch', { callbackName: ($event.target as HTMLSelectElement).value })"
    >
      <option value="">New server event…</option>
      <option v-for="a in actions" :key="a.id" :value="a.id">{{ a.label }}</option>
    </select>
  </label>
  <label
    >Callback name<input
      :value="widget.callbackName"
      placeholder="selectItem"
      @input="emit('patch', { callbackName: ($event.target as HTMLInputElement).value.trim() })"
  /></label>
  <p v-if="widget.callbackName === 'close'">Releases focus and closes the interface.</p>
  <p v-else-if="linked">
    {{
      includeFlowSql
        ? 'Logic handles this callback. Follow its branches in Logic.'
        : 'Enable Logic before using this callback.'
    }}
  </p>
  <p v-else>
    Forwards to <code>{{ resource }}:{{ widget.callbackName || '…' }}</code
    >. Add a matching server handler to process it.
  </p>
  <p v-if="supplied.length">Includes text inputs · {{ supplied.join(', ') }}</p>
  <template v-if="fields">
    <div v-for="[name, value] in fields" :key="name" class="field">
      <label
        >{{ name }}
        <input
          v-if="typeof value === 'string'"
          :value="value"
          @input="change(name, ($event.target as HTMLInputElement).value)"
        />
        <input
          v-else-if="typeof value === 'number'"
          type="number"
          step="any"
          :value="value"
          @change="number(name, $event.target as HTMLInputElement)"
        />
        <input
          v-else-if="typeof value === 'boolean'"
          type="checkbox"
          :checked="value"
          @change="change(name, !value)"
        />
        <span v-else>Edit in JSON</span>
      </label>
      <button type="button" :aria-label="'Remove ' + name" @click="change(name)">Remove</button>
    </div>
    <label>New field<input v-model.trim="key" placeholder="itemId" @keydown.enter.prevent="add" /></label>
    <div class="field">
      <select v-model="kind" aria-label="Field type">
        <option value="text">Text</option>
        <option value="number">Number</option>
        <option value="boolean">Yes or no</option>
      </select>
      <button type="button" @click="add">Add field</button>
    </div>
    <p v-if="fieldError" role="alert">{{ fieldError }}</p>
  </template>
  <p v-else role="alert">Check the JSON below. This button needs a single object.</p>
  <details :open="!fields">
    <summary>Request JSON</summary>
    <textarea
      aria-label="Request JSON"
      rows="4"
      :value="widget.callbackPayload || ''"
      @input="emit('patch', { callbackPayload: ($event.target as HTMLTextAreaElement).value })"
    ></textarea>
  </details>
</template>
<style scoped>
p,
label,
details {
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
  margin: 6px 0;
}
label {
  display: block;
  min-width: 0;
  flex: 1;
}
.field {
  display: flex;
  gap: 5px;
  align-items: center;
}
input:not([type='checkbox']),
select,
textarea,
button {
  width: 100%;
  min-width: 0;
  background: var(--bg-0);
  color: var(--text-1);
  border: 1px solid var(--border);
  padding: 5px;
  border-radius: 4px;
  font: inherit;
}
button {
  width: auto;
  white-space: nowrap;
  cursor: pointer;
  font-size: 12px;
}
input[type='checkbox'] {
  margin-left: 8px;
}
</style>
